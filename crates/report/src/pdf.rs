#![forbid(unsafe_code)]

use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::OnceLock;

#[derive(Clone)]
struct CmapSeg4 {
    start: u16,
    end: u16,
    delta: i16,
    range_offset: usize,
    ro_pos: usize,
}

#[derive(Clone)]
struct CmapGroup12 {
    start: u32,
    end: u32,
    start_gid: u32,
}

struct TtfFont {
    raw: Vec<u8>,
    tables: BTreeMap<[u8; 4], (usize, usize)>,
    units_per_em: u16,
    bbox: [i16; 4],
    ascent: i16,
    descent: i16,
    num_glyphs: usize,
    advance_widths: Vec<u16>,
    loca_offsets: Vec<usize>,
    cmap12: Vec<CmapGroup12>,
    cmap4_sub_off: usize,
    cmap4_segs: Vec<CmapSeg4>,
}

impl TtfFont {
    fn from_bytes(raw: Vec<u8>) -> Option<Self> {
        if raw.len() < 16 {
            return None;
        }
        let dir_off = if raw.starts_with(b"ttcf") {
            let num_fonts = read_u32_be(&raw, 8)? as usize;
            if num_fonts == 0 {
                return None;
            }
            read_u32_be(&raw, 12)? as usize
        } else {
            0
        };
        let sf_ver = read_u32_be(&raw, dir_off)?;
        // Must be TrueType outlines (0x00010000 or 'true') for PDF /CIDFontType2 + /FontFile2
        if sf_ver != 0x0001_0000 && sf_ver != 0x7472_7565 {
            return None;
        }
        let num_tables = read_u16_be(&raw, dir_off + 4)? as usize;
        if dir_off + 12 + num_tables * 16 > raw.len() {
            return None;
        }
        let mut tables = BTreeMap::new();
        for i in 0..num_tables {
            let rec = dir_off + 12 + i * 16;
            let tag = [raw[rec], raw[rec + 1], raw[rec + 2], raw[rec + 3]];
            let off = read_u32_be(&raw, rec + 8)? as usize;
            let len = read_u32_be(&raw, rec + 12)? as usize;
            if off.checked_add(len)? <= raw.len() {
                tables.insert(tag, (off, len));
            }
        }

        let &(head_off, head_len) = tables.get(b"head")?;
        let &(hhea_off, hhea_len) = tables.get(b"hhea")?;
        let &(maxp_off, maxp_len) = tables.get(b"maxp")?;
        let &(hmtx_off, hmtx_len) = tables.get(b"hmtx")?;
        let &(loca_off, loca_len) = tables.get(b"loca")?;
        let &(_glyf_off, glyf_len) = tables.get(b"glyf")?;
        let &(cmap_off, cmap_len) = tables.get(b"cmap")?;
        if head_len < 54 || hhea_len < 36 || maxp_len < 6 || cmap_len < 4 {
            return None;
        }

        let units_per_em = read_u16_be(&raw, head_off + 18)?.max(1);
        let bbox = [
            read_i16_be(&raw, head_off + 36)?,
            read_i16_be(&raw, head_off + 38)?,
            read_i16_be(&raw, head_off + 40)?,
            read_i16_be(&raw, head_off + 42)?,
        ];
        let loc_fmt = read_i16_be(&raw, head_off + 50)?;
        let ascent = read_i16_be(&raw, hhea_off + 4)?;
        let descent = read_i16_be(&raw, hhea_off + 6)?;
        let num_h_metrics = (read_u16_be(&raw, hhea_off + 34)? as usize).max(1);
        let num_glyphs = read_u16_be(&raw, maxp_off + 4)? as usize;
        if num_glyphs == 0 || hmtx_len < num_h_metrics * 4 {
            return None;
        }

        let mut advance_widths = Vec::with_capacity(num_glyphs);
        let last_aw = read_u16_be(&raw, hmtx_off + (num_h_metrics - 1) * 4).unwrap_or(units_per_em);
        for g in 0..num_glyphs {
            let aw = if g < num_h_metrics {
                read_u16_be(&raw, hmtx_off + g * 4).unwrap_or(last_aw)
            } else {
                last_aw
            };
            advance_widths.push(aw);
        }

        let mut loca_offsets = Vec::with_capacity(num_glyphs + 1);
        if loc_fmt == 0 {
            if loca_len < (num_glyphs + 1) * 2 {
                return None;
            }
            for g in 0..=num_glyphs {
                let o = (read_u16_be(&raw, loca_off + g * 2)? as usize) * 2;
                loca_offsets.push(o.min(glyf_len));
            }
        } else {
            if loca_len < (num_glyphs + 1) * 4 {
                return None;
            }
            for g in 0..=num_glyphs {
                let o = read_u32_be(&raw, loca_off + g * 4)? as usize;
                loca_offsets.push(o.min(glyf_len));
            }
        }

        // Parse Unicode cmap (Format 12 & Format 4)
        let num_cmap_tables = read_u16_be(&raw, cmap_off + 2)? as usize;
        let mut cmap12 = Vec::new();
        let mut cmap4_sub_off = 0usize;
        let mut cmap4_segs = Vec::new();
        for i in 0..num_cmap_tables {
            let rec = cmap_off + 4 + i * 8;
            if rec + 8 > cmap_off + cmap_len {
                break;
            }
            let pid = read_u16_be(&raw, rec).unwrap_or(0);
            let eid = read_u16_be(&raw, rec + 2).unwrap_or(0);
            let rel_off = read_u32_be(&raw, rec + 4).unwrap_or(0) as usize;
            let sub_off = cmap_off + rel_off;
            if sub_off + 6 > cmap_off + cmap_len {
                continue;
            }
            let is_unicode = pid == 0 || (pid == 3 && (eid == 1 || eid == 10));
            if !is_unicode {
                continue;
            }
            let fmt = read_u16_be(&raw, sub_off).unwrap_or(0);
            if fmt == 12 && cmap12.is_empty() && sub_off + 16 <= cmap_off + cmap_len {
                let n_groups = read_u32_be(&raw, sub_off + 12).unwrap_or(0) as usize;
                let max_g = (cmap_off + cmap_len - (sub_off + 16)) / 12;
                for gi in 0..n_groups.min(max_g) {
                    let go = sub_off + 16 + gi * 12;
                    if let (Some(s), Some(e), Some(sg)) = (
                        read_u32_be(&raw, go),
                        read_u32_be(&raw, go + 4),
                        read_u32_be(&raw, go + 8),
                    ) {
                        cmap12.push(CmapGroup12 {
                            start: s,
                            end: e,
                            start_gid: sg,
                        });
                    }
                }
            } else if fmt == 4 && cmap4_segs.is_empty() && sub_off + 16 <= cmap_off + cmap_len {
                let seg_x2 = read_u16_be(&raw, sub_off + 6).unwrap_or(0) as usize;
                let seg_count = seg_x2 / 2;
                let need = 16 + seg_count * 8;
                if seg_count > 0 && sub_off + need <= cmap_off + cmap_len {
                    let end_base = sub_off + 14;
                    let start_base = sub_off + 16 + seg_count * 2;
                    let delta_base = sub_off + 16 + seg_count * 4;
                    let ro_base = sub_off + 16 + seg_count * 6;
                    let mut segs = Vec::with_capacity(seg_count);
                    for si in 0..seg_count {
                        let end = read_u16_be(&raw, end_base + si * 2).unwrap_or(0xFFFF);
                        let start = read_u16_be(&raw, start_base + si * 2).unwrap_or(0xFFFF);
                        let delta = read_i16_be(&raw, delta_base + si * 2).unwrap_or(0);
                        let ro_pos = ro_base + si * 2;
                        let range_offset = read_u16_be(&raw, ro_pos).unwrap_or(0) as usize;
                        segs.push(CmapSeg4 {
                            start,
                            end,
                            delta,
                            range_offset,
                            ro_pos,
                        });
                    }
                    cmap4_sub_off = sub_off;
                    cmap4_segs = segs;
                }
            }
        }
        if cmap12.is_empty() && cmap4_segs.is_empty() {
            return None;
        }

        Some(Self {
            raw,
            tables,
            units_per_em,
            bbox,
            ascent,
            descent,
            num_glyphs,
            advance_widths,
            loca_offsets,
            cmap12,
            cmap4_sub_off,
            cmap4_segs,
        })
    }

    fn glyph_id(&self, ch: char) -> u16 {
        let code = ch as u32;
        if !self.cmap12.is_empty() {
            if let Ok(idx) = self.cmap12.binary_search_by(|g| {
                if code < g.start {
                    std::cmp::Ordering::Greater
                } else if code > g.end {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            }) {
                let g = &self.cmap12[idx];
                let gid = g.start_gid.saturating_add(code - g.start);
                if (gid as usize) < self.num_glyphs {
                    return gid as u16;
                }
            }
        }
        if code <= 0xFFFE && self.cmap4_sub_off > 0 {
            let c16 = code as u16;
            if let Ok(idx) = self.cmap4_segs.binary_search_by(|s| {
                if c16 < s.start {
                    std::cmp::Ordering::Greater
                } else if c16 > s.end {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            }) {
                let seg = &self.cmap4_segs[idx];
                if seg.range_offset == 0 {
                    let gid = ((c16 as i32 + seg.delta as i32) & 0xFFFF) as u16;
                    if (gid as usize) < self.num_glyphs {
                        return gid;
                    }
                } else {
                    let addr = seg.ro_pos + seg.range_offset + ((c16 - seg.start) as usize) * 2;
                    if let Some(raw_gid) = read_u16_be(&self.raw, addr) {
                        if raw_gid == 0 {
                            return 0;
                        }
                        let gid = ((raw_gid as i32 + seg.delta as i32) & 0xFFFF) as u16;
                        if (gid as usize) < self.num_glyphs {
                            return gid;
                        }
                    }
                }
            }
        }
        0
    }

    fn scale_1000(&self, val: i32) -> i32 {
        ((val as f64) * 1000.0 / (self.units_per_em as f64)).round() as i32
    }

    fn glyph_width_1000(&self, gid: u16) -> i32 {
        let aw = self
            .advance_widths
            .get(gid as usize)
            .copied()
            .unwrap_or(self.units_per_em);
        self.scale_1000(aw as i32)
    }

    fn measure_text_pt(&self, text: &str, size_pt: f64) -> f64 {
        let mut total_1000 = 0i64;
        for ch in expand_with_fallback(text, Some(self)).chars() {
            let gid = self.glyph_id(ch);
            total_1000 += self.glyph_width_1000(gid) as i64;
        }
        (total_1000 as f64 / 1000.0) * size_pt
    }

    /// Subsets `glyf` outlines to ONLY `used_gids` (+ transitive composite components),
    /// keeping original Glyph IDs intact so `/CIDToGIDMap /Identity` works with zero remapping
    /// while shrinking multi-megabyte CJK fonts down to ~50-90 KB after Flate compression.
    fn build_subset_ttf(&self, used_gids: &BTreeSet<u16>) -> (Vec<u8>, BTreeSet<u16>) {
        let &(glyf_off, _) = self
            .tables
            .get(b"glyf")
            .expect("validated glyf table at load");
        let mut all_gids = used_gids.clone();
        all_gids.insert(0);
        let mut queue: VecDeque<u16> = all_gids.iter().copied().collect();

        while let Some(gid) = queue.pop_front() {
            let gi = gid as usize;
            if gi >= self.num_glyphs {
                continue;
            }
            let s0 = self.loca_offsets[gi];
            let s1 = self.loca_offsets[gi + 1];
            if s1 <= s0 || s1 - s0 < 10 {
                continue;
            }
            let slice = &self.raw[glyf_off + s0..glyf_off + s1];
            let n_contours = i16::from_be_bytes([slice[0], slice[1]]);
            if n_contours < 0 {
                // Composite glyph: walk component records
                let mut pos = 10usize;
                while pos + 4 <= slice.len() {
                    let flags = u16::from_be_bytes([slice[pos], slice[pos + 1]]);
                    let comp_gid = u16::from_be_bytes([slice[pos + 2], slice[pos + 3]]);
                    if (comp_gid as usize) < self.num_glyphs && all_gids.insert(comp_gid) {
                        queue.push_back(comp_gid);
                    }
                    pos += 4;
                    pos += if (flags & 0x0001) != 0 { 4 } else { 2 };
                    if (flags & 0x0008) != 0 {
                        pos += 2;
                    } else if (flags & 0x0040) != 0 {
                        pos += 4;
                    } else if (flags & 0x0080) != 0 {
                        pos += 8;
                    }
                    if (flags & 0x0020) == 0 {
                        break;
                    }
                }
            }
        }

        let mut new_glyf = Vec::with_capacity(all_gids.len() * 96);
        let mut new_loca = Vec::with_capacity((self.num_glyphs + 1) * 4);
        for gi in 0..self.num_glyphs {
            new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
            if all_gids.contains(&(gi as u16)) {
                let s0 = self.loca_offsets[gi];
                let s1 = self.loca_offsets[gi + 1];
                if s1 > s0 {
                    new_glyf.extend_from_slice(&self.raw[glyf_off + s0..glyf_off + s1]);
                    while new_glyf.len() % 4 != 0 {
                        new_glyf.push(0);
                    }
                }
            }
        }
        if new_glyf.is_empty() {
            new_glyf.extend_from_slice(&[0u8; 4]);
        }
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());

        let mut head = self.copy_table(b"head").unwrap_or_default();
        if head.len() >= 54 {
            head[8..12].copy_from_slice(&[0, 0, 0, 0]);
            head[50..52].copy_from_slice(&1i16.to_be_bytes());
        }

        // Compact Format 3.0 `post` table (drops bulky PostScript glyph name strings)
        let mut post = vec![0u8; 32];
        if let Some(orig_post) = self.copy_table(b"post") {
            let n = orig_post.len().min(32);
            post[..n].copy_from_slice(&orig_post[..n]);
        }
        post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());

        let mut out_tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
        out_tables.insert(*b"head", head);
        if let Some(t) = self.copy_table(b"hhea") {
            out_tables.insert(*b"hhea", t);
        }
        if let Some(t) = self.copy_table(b"maxp") {
            out_tables.insert(*b"maxp", t);
        }
        if let Some(t) = self.copy_table(b"OS/2") {
            out_tables.insert(*b"OS/2", t);
        }
        if let Some(t) = self.copy_table(b"cvt ") {
            out_tables.insert(*b"cvt ", t);
        }
        if let Some(t) = self.copy_table(b"fpgm") {
            out_tables.insert(*b"fpgm", t);
        }
        if let Some(t) = self.copy_table(b"prep") {
            out_tables.insert(*b"prep", t);
        }
        if let Some(t) = self.copy_table(b"hmtx") {
            out_tables.insert(*b"hmtx", t);
        }
        if let Some(t) = self.copy_table(b"name") {
            out_tables.insert(*b"name", t);
        }
        out_tables.insert(*b"loca", new_loca);
        out_tables.insert(*b"glyf", new_glyf);
        out_tables.insert(*b"post", post);

        let num_tables = out_tables.len() as u16;
        let entry_selector = num_tables.ilog2() as u16;
        let search_range = (1u16 << entry_selector) * 16;
        let range_shift = num_tables * 16 - search_range;

        let dir_size = 12 + (num_tables as usize) * 16;
        let mut sfnt = Vec::with_capacity(dir_size + 128 * 1024);
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&num_tables.to_be_bytes());
        sfnt.extend_from_slice(&search_range.to_be_bytes());
        sfnt.extend_from_slice(&entry_selector.to_be_bytes());
        sfnt.extend_from_slice(&range_shift.to_be_bytes());

        let mut body = Vec::new();
        let mut head_body_offset = None;
        for (tag, data) in &out_tables {
            let offset = dir_size + body.len();
            if tag == b"head" {
                head_body_offset = Some(offset);
            }
            let csum = ttf_checksum(data);
            sfnt.extend_from_slice(tag);
            sfnt.extend_from_slice(&csum.to_be_bytes());
            sfnt.extend_from_slice(&(offset as u32).to_be_bytes());
            sfnt.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            while body.len() % 4 != 0 {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);
        if let Some(ho) = head_body_offset
            && ho + 12 <= sfnt.len()
        {
            let adj = 0xB1B0_AFBAu32.wrapping_sub(ttf_checksum(&sfnt));
            sfnt[ho + 8..ho + 12].copy_from_slice(&adj.to_be_bytes());
        }
        (sfnt, all_gids)
    }

    fn copy_table(&self, tag: &[u8; 4]) -> Option<Vec<u8>> {
        let &(off, len) = self.tables.get(tag)?;
        Some(self.raw[off..off + len].to_vec())
    }
}

struct FontBank {
    regular: TtfFont,
    bold: Option<TtfFont>,
}

fn global_font_bank() -> Option<&'static FontBank> {
    static BANK: OnceLock<Option<FontBank>> = OnceLock::new();
    BANK.get_or_init(|| {
        let reg_candidates = [
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\Deng.ttf",
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\simsun.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/Supplemental/Songti.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/Library/Fonts/Arial Unicode.ttf",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/truetype/arphic/uming.ttc",
        ];
        let bold_candidates = [
            r"C:\Windows\Fonts\msyhbd.ttc",
            r"C:\Windows\Fonts\Dengb.ttf",
            r"C:\Windows\Fonts\simhei.ttf",
        ];
        let mut regular = None;
        for p in reg_candidates {
            if let Ok(bytes) = std::fs::read(p)
                && let Some(parsed) = TtfFont::from_bytes(bytes)
            {
                regular = Some(parsed);
                break;
            }
        }
        let regular = regular?;
        let mut bold = None;
        for p in bold_candidates {
            if let Ok(bytes) = std::fs::read(p)
                && let Some(parsed) = TtfFont::from_bytes(bytes)
            {
                bold = Some(parsed);
                break;
            }
        }
        Some(FontBank { regular, bold })
    })
    .as_ref()
}

fn read_u16_be(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

fn read_i16_be(b: &[u8], off: usize) -> Option<i16> {
    let s = b.get(off..off + 2)?;
    Some(i16::from_be_bytes([s[0], s[1]]))
}

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn ttf_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut chunks = data.chunks_exact(4);
    for c in &mut chunks {
        sum = sum.wrapping_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]]));
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut tail = [0u8; 4];
        tail[..rem.len()].copy_from_slice(rem);
        sum = sum.wrapping_add(u32::from_be_bytes(tail));
    }
    sum
}

fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_else(|_| data.to_vec())
}

fn expand_with_fallback(text: &str, font: Option<&TtfFont>) -> String {
    let Some(f) = font else {
        return pdf_escape_raw_ascii(text);
    };
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            out.push(' ');
            continue;
        }
        if f.glyph_id(ch) != 0 {
            out.push(ch);
            continue;
        }
        // Graceful per-symbol fallback if the active TTF lacks a technical/dingbat glyph
        let alt = match ch {
            '✓' | '✔' => {
                if f.glyph_id('√') != 0 {
                    "√"
                } else {
                    "[OK]"
                }
            }
            '⚠' => "[!]",
            '₀' => "0",
            '₁' => "1",
            '₂' => "2",
            '₃' => "3",
            '₄' => "4",
            '₅' => "5",
            '₆' => "6",
            '₇' => "7",
            '₈' => "8",
            '₉' => "9",
            '⁰' => "^0",
            '¹' => "^1",
            '²' => "^2",
            '³' => "^3",
            '⁴' => "^4",
            '⁻' | '–' | '—' | '−' => "-",
            '·' | '•' => " | ",
            '≥' => ">=",
            '≤' => "<=",
            '±' => "+/-",
            '→' => "->",
            'Δ' => "d",
            'µ' | 'μ' => "u",
            _ => "?",
        };
        out.push_str(alt);
    }
    out
}

/// Pure-Rust PDF 1.4 vector & embedded Unicode TrueType (CJK + Latin) writer (A4 portrait: 595 x 842 pt).
/// Zero external browser or CLI dependencies.
pub struct PdfDocument {
    pages: Vec<String>,
    used_reg: BTreeMap<u16, char>,
    used_bold: BTreeMap<u16, char>,
    logo_rgb: Option<(u32, u32, Vec<u8>)>,
}

impl Default for PdfDocument {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfDocument {
    pub fn new() -> Self {
        Self {
            pages: Vec::new(),
            used_reg: BTreeMap::new(),
            used_bold: BTreeMap::new(),
            logo_rgb: None,
        }
    }

    /// Decode PNG bytes, composite alpha onto white, cap dimensions to 384px,
    /// and register as `/ImLogo` XObject for PDF 1.4 output.
    pub fn set_logo_png_bytes(&mut self, png_bytes: &[u8]) -> Option<(u32, u32)> {
        let img = image::load_from_memory(png_bytes).ok()?;
        let resized = if img.width() > 384 || img.height() > 384 {
            img.resize(384, 384, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for px in rgba.pixels() {
            let a = px[3] as u32;
            let inv = 255 - a;
            let r = ((px[0] as u32 * a + 255 * inv) / 255) as u8;
            let g = ((px[1] as u32 * a + 255 * inv) / 255) as u8;
            let b = ((px[2] as u32 * a + 255 * inv) / 255) as u8;
            rgb.push(r);
            rgb.push(g);
            rgb.push(b);
        }
        self.logo_rgb = Some((w, h, rgb));
        Some((w, h))
    }

    pub fn has_cjk_font() -> bool {
        global_font_bank().is_some()
    }

    pub fn add_canvas(&mut self, canvas: PdfCanvas) {
        for (gid, ch) in canvas.used_reg {
            self.used_reg.entry(gid).or_insert(ch);
        }
        for (gid, ch) in canvas.used_bold {
            self.used_bold.entry(gid).or_insert(ch);
        }
        self.pages.push(canvas.stream);
    }

    pub fn add_page(&mut self, page_stream: String) {
        self.pages.push(page_stream);
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(96 * 1024);
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

        let mut offsets: Vec<usize> = Vec::new();
        let push_dict_obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &str| {
            offsets.push(out.len());
            let _ = writeln!(ByteWriter(out), "{id} 0 obj");
            out.extend_from_slice(body.as_bytes());
            if !body.ends_with('\n') {
                out.push(b'\n');
            }
            out.extend_from_slice(b"endobj\n");
        };
        let push_stream_obj = |out: &mut Vec<u8>,
                               offsets: &mut Vec<usize>,
                               id: usize,
                               extra_dict: &str,
                               stream_bytes: &[u8]| {
            offsets.push(out.len());
            if extra_dict.is_empty() {
                let _ = writeln!(
                    ByteWriter(out),
                    "{id} 0 obj\n<< /Length {} >>\nstream",
                    stream_bytes.len()
                );
            } else {
                let _ = writeln!(
                    ByteWriter(out),
                    "{id} 0 obj\n<< {extra_dict} /Length {} >>\nstream",
                    stream_bytes.len()
                );
            }
            out.extend_from_slice(stream_bytes);
            out.extend_from_slice(b"\nendstream\nendobj\n");
        };

        // Fixed IDs:
        // 1: Catalog, 2: Pages, 3: Helvetica (/F1), 4: Helvetica-Bold (/F2)
        // Optional embedded Unicode TrueType fonts:
        // Regular (/F3): 5..=9 (Type0, CIDFontType2, FontDescriptor, FontFile2, ToUnicode)
        // Bold    (/F4): 10..=14 (if used & distinct, else /F4 aliases /F3)
        let bank = global_font_bank();
        let embed_reg = bank.is_some() && (!self.used_reg.is_empty() || !self.used_bold.is_empty());
        let embed_bold = embed_reg
            && bank.and_then(|b| b.bold.as_ref()).is_some()
            && !self.used_bold.is_empty();

        let mut next_id = 5usize;
        let f3_id = if embed_reg {
            let id = next_id;
            next_id += 5;
            Some(id)
        } else {
            None
        };
        let f4_id = if embed_bold {
            let id = next_id;
            next_id += 5;
            Some(id)
        } else {
            f3_id
        };
        let logo_id = if self.logo_rgb.is_some() {
            let id = next_id;
            next_id += 1;
            Some(id)
        } else {
            None
        };

        let fallback_pages = [String::from("BT /F1 12 Tf 48 780 Td (Empty Report) Tj ET\n")];
        let page_slice = if self.pages.is_empty() {
            &fallback_pages[..]
        } else {
            &self.pages[..]
        };
        let page_count = page_slice.len();
        let first_page_obj = next_id;

        let mut kids = String::new();
        for i in 0..page_count {
            let page_obj = first_page_obj + i * 2;
            let _ = write!(kids, "{page_obj} 0 R ");
        }

        push_dict_obj(&mut out, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>");
        push_dict_obj(
            &mut out,
            &mut offsets,
            2,
            &format!("<< /Type /Pages /Kids [ {kids}] /Count {page_count} >>"),
        );
        push_dict_obj(
            &mut out,
            &mut offsets,
            3,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        );
        push_dict_obj(
            &mut out,
            &mut offsets,
            4,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
        );

        if let (Some(base_id), Some(fb)) = (f3_id, bank) {
            let mut merged = self.used_reg.clone();
            if !embed_bold {
                for (&g, &ch) in &self.used_bold {
                    merged.entry(g).or_insert(ch);
                }
            }
            emit_embedded_type0_font(
                &mut out,
                &mut offsets,
                base_id,
                "AQCRFT+AquiferSans",
                &fb.regular,
                &merged,
                &push_dict_obj,
                &push_stream_obj,
            );
        }
        if embed_bold
            && let (Some(base_id), Some(fb)) = (f4_id, bank)
            && let Some(ref bold_ttf) = fb.bold
        {
            emit_embedded_type0_font(
                &mut out,
                &mut offsets,
                base_id,
                "AQCRFB+AquiferSansBold",
                bold_ttf,
                &self.used_bold,
                &push_dict_obj,
                &push_stream_obj,
            );
        }

        if let (Some(lid), Some((lw, lh, rgb))) = (logo_id, &self.logo_rgb) {
            let compressed = zlib_compress(rgb);
            let dict = format!(
                "/Type /XObject /Subtype /Image /Width {lw} /Height {lh} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode"
            );
            push_stream_obj(&mut out, &mut offsets, lid, &dict, &compressed);
        }

        let mut font_res = String::from("/F1 3 0 R /F2 4 0 R");
        if let Some(id3) = f3_id {
            let _ = write!(font_res, " /F3 {id3} 0 R");
        }
        if let Some(id4) = f4_id {
            let _ = write!(font_res, " /F4 {id4} 0 R");
        }
        let xobj_res = if let Some(lid) = logo_id {
            format!(" /XObject << /ImLogo {lid} 0 R >>")
        } else {
            String::new()
        };

        for (i, stream) in page_slice.iter().enumerate() {
            let page_obj = first_page_obj + i * 2;
            let content_obj = page_obj + 1;
            push_dict_obj(
                &mut out,
                &mut offsets,
                page_obj,
                &format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << {font_res} >>{xobj_res} >> /Contents {content_obj} 0 R >>"
                ),
            );
            push_stream_obj(&mut out, &mut offsets, content_obj, "", stream.as_bytes());
        }

        let xref_pos = out.len();
        let total_objs = offsets.len() + 1;
        let _ = writeln!(ByteWriter(&mut out), "xref\n0 {total_objs}");
        out.extend_from_slice(b"0000000000 65535 f \n");
        for off in &offsets {
            let line = format!("{off:010} 00000 n \n");
            out.extend_from_slice(line.as_bytes());
        }
        let trailer = format!(
            "trailer\n<< /Size {total_objs} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
        );
        out.extend_from_slice(trailer.as_bytes());
        out
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_embedded_type0_font<FD, FS>(
    out: &mut Vec<u8>,
    offsets: &mut Vec<usize>,
    base_id: usize,
    ps_name: &str,
    font: &TtfFont,
    used_map: &BTreeMap<u16, char>,
    push_dict: &FD,
    push_stream: &FS,
) where
    FD: Fn(&mut Vec<u8>, &mut Vec<usize>, usize, &str),
    FS: Fn(&mut Vec<u8>, &mut Vec<usize>, usize, &str, &[u8]),
{
    let type0_id = base_id;
    let cid_id = base_id + 1;
    let desc_id = base_id + 2;
    let file_id = base_id + 3;
    let cmap_id = base_id + 4;

    let used_set: BTreeSet<u16> = used_map.keys().copied().collect();
    let (subset_ttf, all_gids) = font.build_subset_ttf(&used_set);
    let compressed_ttf = zlib_compress(&subset_ttf);

    // /W glyph width entries (scaled to 1000 units/em)
    let mut w_arr = String::with_capacity(all_gids.len() * 14);
    for &gid in &all_gids {
        let w = font.glyph_width_1000(gid);
        let _ = write!(w_arr, "{gid} [{w}] ");
    }

    let bbox = [
        font.scale_1000(font.bbox[0] as i32),
        font.scale_1000(font.bbox[1] as i32),
        font.scale_1000(font.bbox[2] as i32),
        font.scale_1000(font.bbox[3] as i32),
    ];
    let asc = font.scale_1000(font.ascent as i32);
    let desc = font.scale_1000(font.descent as i32);
    let cap_h = (asc * 7 / 10).max(500);

    let to_unicode = build_tounicode_cmap(used_map);
    let compressed_cmap = zlib_compress(to_unicode.as_bytes());

    push_dict(
        out,
        offsets,
        type0_id,
        &format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{ps_name} /Encoding /Identity-H /DescendantFonts [{cid_id} 0 R] /ToUnicode {cmap_id} 0 R >>"
        ),
    );
    push_dict(
        out,
        offsets,
        cid_id,
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{ps_name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {desc_id} 0 R /DW 1000 /W [{w_arr}] /CIDToGIDMap /Identity >>"
        ),
    );
    push_dict(
        out,
        offsets,
        desc_id,
        &format!(
            "<< /Type /FontDescriptor /FontName /{ps_name} /Flags 4 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {asc} /Descent {desc} /CapHeight {cap_h} /StemV 80 /FontFile2 {file_id} 0 R >>",
            bbox[0], bbox[1], bbox[2], bbox[3]
        ),
    );
    push_stream(
        out,
        offsets,
        file_id,
        &format!("/Length1 {} /Filter /FlateDecode", subset_ttf.len()),
        &compressed_ttf,
    );
    push_stream(
        out,
        offsets,
        cmap_id,
        "/Filter /FlateDecode",
        &compressed_cmap,
    );
}

fn build_tounicode_cmap(used_map: &BTreeMap<u16, char>) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n\
         12 dict begin\n\
         begincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n\
         /CMapType 2 def\n\
         1 begincodespacerange\n\
         <0000> <FFFF>\n\
         endcodespacerange\n",
    );
    let entries: Vec<(u16, char)> = used_map
        .iter()
        .filter(|&(&gid, _)| gid != 0)
        .map(|(&g, &c)| (g, c))
        .collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", chunk.len());
        for &(gid, ch) in chunk {
            let mut u16_buf = [0u16; 2];
            let enc = ch.encode_utf16(&mut u16_buf);
            if enc.len() == 1 {
                let _ = writeln!(s, "<{gid:04X}> <{:04X}>", enc[0]);
            } else {
                let _ = writeln!(s, "<{gid:04X}> <{:04X}{:04X}>", enc[0], enc[1]);
            }
        }
        s.push_str("endbfchar\n");
    }
    s.push_str(
        "endcmap\n\
         CMapName currentdict /CMap defineresource pop\n\
         end\n\
         end\n",
    );
    s
}

struct ByteWriter<'a>(&'a mut Vec<u8>);
impl std::fmt::Write for ByteWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

fn pdf_escape_raw_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '²' => out.push_str("^2"),
            '³' => out.push_str("^3"),
            '⁰' | '₀' => out.push('0'),
            '₁' => out.push('1'),
            '₂' => out.push('2'),
            '₃' => out.push('3'),
            '₇' => out.push('7'),
            '–' | '—' | '−' => out.push('-'),
            '·' | '•' => out.push('|'),
            '≥' => out.push_str(">="),
            '≤' => out.push_str("<="),
            '±' => out.push_str("+/-"),
            '→' => out.push_str("->"),
            '°' => out.push_str(" deg"),
            'Δ' => out.push('d'),
            'µ' | 'μ' => out.push('u'),
            'σ' => out.push_str("sigma"),
            'γ' => out.push_str("gamma"),
            'ω' => out.push_str("omega"),
            '✓' | '✔' => out.push_str("[OK]"),
            '⚠' => out.push_str("[!]"),
            '\r' | '\n' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

pub fn pdf_escape(text: &str) -> String {
    let ascii = pdf_escape_raw_ascii(text);
    let mut out = String::with_capacity(ascii.len() + 8);
    for ch in ascii.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out
}

pub struct PdfCanvas {
    pub stream: String,
    used_reg: BTreeMap<u16, char>,
    used_bold: BTreeMap<u16, char>,
}

impl Default for PdfCanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfCanvas {
    pub fn new() -> Self {
        Self {
            stream: String::with_capacity(8192),
            used_reg: BTreeMap::new(),
            used_bold: BTreeMap::new(),
        }
    }

    pub fn set_stroke_rgb(&mut self, r: f64, g: f64, b: f64) {
        let _ = writeln!(self.stream, "{r:.3} {g:.3} {b:.3} RG");
    }

    pub fn set_fill_rgb(&mut self, r: f64, g: f64, b: f64) {
        let _ = writeln!(self.stream, "{r:.3} {g:.3} {b:.3} rg");
    }

    pub fn set_line_width(&mut self, w: f64) {
        let _ = writeln!(self.stream, "{w:.2} w");
    }

    pub fn set_dash(&mut self, on_pt: f64, off_pt: f64) {
        let _ = writeln!(self.stream, "[{on_pt:.1} {off_pt:.1}] 0 d");
    }

    pub fn clear_dash(&mut self) {
        let _ = writeln!(self.stream, "[] 0 d");
    }

    pub fn rect_fill(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let _ = writeln!(self.stream, "{x:.2} {y:.2} {w:.2} {h:.2} re f");
    }

    pub fn rect_stroke(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let _ = writeln!(self.stream, "{x:.2} {y:.2} {w:.2} {h:.2} re S");
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        let _ = writeln!(self.stream, "{x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S");
    }

    pub fn polyline(&mut self, pts: &[(f64, f64)]) {
        if pts.len() < 2 {
            return;
        }
        let _ = writeln!(self.stream, "{:.2} {:.2} m", pts[0].0, pts[0].1);
        for &(x, y) in &pts[1..] {
            let _ = writeln!(self.stream, "{x:.2} {y:.2} l");
        }
        let _ = writeln!(self.stream, "S");
    }

    /// True 4-segment cubic Bezier circle path (`op` = `"f"` fill or `"S"` stroke or `"B"` both).
    fn circle_path(&mut self, cx: f64, cy: f64, r: f64, op: &str) {
        let k = 0.552_284_75 * r;
        let _ = writeln!(self.stream, "{:.2} {:.2} m", cx + r, cy);
        let _ = writeln!(
            self.stream,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            cx + r,
            cy + k,
            cx + k,
            cy + r,
            cx,
            cy + r
        );
        let _ = writeln!(
            self.stream,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            cx - k,
            cy + r,
            cx - r,
            cy + k,
            cx - r,
            cy
        );
        let _ = writeln!(
            self.stream,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            cx - r,
            cy - k,
            cx - k,
            cy - r,
            cx,
            cy - r
        );
        let _ = writeln!(
            self.stream,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {op}",
            cx + k,
            cy - r,
            cx + r,
            cy - k,
            cx + r,
            cy
        );
    }

    pub fn circle_fill(&mut self, cx: f64, cy: f64, r: f64) {
        self.circle_path(cx, cy, r, "f");
    }

    pub fn circle_hollow(&mut self, cx: f64, cy: f64, r: f64) {
        self.circle_path(cx, cy, r, "B");
    }

    pub fn draw_logo_image(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let _ = writeln!(self.stream, "q {w:.2} 0 0 {h:.2} {x:.2} {y:.2} cm /ImLogo Do Q");
    }

    pub fn measure_text(&self, size: f64, bold: bool, text: &str) -> f64 {
        if let Some(fb) = global_font_bank() {
            let f = if bold {
                fb.bold.as_ref().unwrap_or(&fb.regular)
            } else {
                &fb.regular
            };
            f.measure_text_pt(text, size)
        } else {
            let esc = pdf_escape_raw_ascii(text);
            (esc.len() as f64) * size * 0.52
        }
    }

    pub fn comment(&mut self, note: &str) {
        let clean = pdf_escape_raw_ascii(note);
        let _ = writeln!(self.stream, "% {clean}");
    }

    pub fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(fb) = global_font_bank() {
            let (font, font_tag, use_bold_map) = if bold {
                if let Some(ref b) = fb.bold {
                    (b, "F4", true)
                } else {
                    (&fb.regular, "F3", false)
                }
            } else {
                (&fb.regular, "F3", false)
            };
            let expanded = expand_with_fallback(text, Some(font));
            let mut hex = String::with_capacity(expanded.len() * 4);
            for ch in expanded.chars() {
                let gid = font.glyph_id(ch);
                if use_bold_map {
                    self.used_bold.entry(gid).or_insert(ch);
                } else {
                    self.used_reg.entry(gid).or_insert(ch);
                }
                let _ = write!(hex, "{gid:04X}");
            }
            let ascii_hint = pdf_escape_raw_ascii(text);
            let _ = writeln!(
                self.stream,
                "% {ascii_hint}\nBT /{font_tag} {size:.1} Tf {x:.2} {y:.2} Td <{hex}> Tj ET"
            );
        } else {
            let font = if bold { "F2" } else { "F1" };
            let esc = pdf_escape(text);
            let _ = writeln!(
                self.stream,
                "BT /{font} {size:.1} Tf {x:.2} {y:.2} Td ({esc}) Tj ET"
            );
        }
    }

    pub fn text_right(&mut self, right_x: f64, y: f64, size: f64, bold: bool, text: &str) {
        let w = self.measure_text(size, bold, text);
        self.text((right_x - w).max(0.0), y, size, bold, text);
    }

    pub fn text_clipped(
        &mut self,
        x: f64,
        y: f64,
        max_w_pt: f64,
        size: f64,
        bold: bool,
        text: &str,
    ) {
        if self.measure_text(size, bold, text) <= max_w_pt {
            self.text(x, y, size, bold, text);
            return;
        }
        let mut acc = String::new();
        for ch in text.chars() {
            let mut probe = acc.clone();
            probe.push(ch);
            probe.push('…');
            if self.measure_text(size, bold, &probe) > max_w_pt {
                acc.push('…');
                break;
            }
            acc.push(ch);
        }
        self.text(x, y, size, bold, &acc);
    }
}
