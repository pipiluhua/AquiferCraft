#![forbid(unsafe_code)]

use std::path::PathBuf;

pub struct FileFilter<'a> {
    pub label: &'a str,
    pub extensions: &'a [&'a str],
}

#[derive(Debug, Clone)]
pub struct OwnedFileFilter {
    pub label: String,
    pub extensions: Vec<String>,
}

impl OwnedFileFilter {
    pub fn new(label: impl Into<String>, extensions: &[&str]) -> Self {
        Self {
            label: label.into(),
            extensions: extensions.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pick_file_async(filter: OwnedFileFilter) -> std::sync::mpsc::Receiver<Option<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("aquifercraft-file-dialog".into())
        .spawn(move || {
            let ext_refs: Vec<&str> = filter.extensions.iter().map(|s| s.as_str()).collect();
            let res = pick_file(FileFilter {
                label: &filter.label,
                extensions: &ext_refs,
            });
            let _ = tx.send(res);
        });
    rx
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pick_files_async(filter: OwnedFileFilter) -> std::sync::mpsc::Receiver<Vec<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("aquifercraft-files-dialog".into())
        .spawn(move || {
            let ext_refs: Vec<&str> = filter.extensions.iter().map(|s| s.as_str()).collect();
            let res = pick_files(FileFilter {
                label: &filter.label,
                extensions: &ext_refs,
            });
            let _ = tx.send(res);
        });
    rx
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_file_async(
    filter: OwnedFileFilter,
    default_name: String,
) -> std::sync::mpsc::Receiver<Option<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("aquifercraft-file-dialog".into())
        .spawn(move || {
            let ext_refs: Vec<&str> = filter.extensions.iter().map(|s| s.as_str()).collect();
            let res = save_file(
                FileFilter {
                    label: &filter.label,
                    extensions: &ext_refs,
                },
                &default_name,
            );
            let _ = tx.send(res);
        });
    rx
}

#[cfg(feature = "rfd-dialogs")]
pub fn pick_file(filter: FileFilter<'_>) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(filter.label, filter.extensions)
        .pick_file()
}

#[cfg(feature = "rfd-dialogs")]
pub fn pick_files(filter: FileFilter<'_>) -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(filter.label, filter.extensions)
        .pick_files()
        .unwrap_or_default()
}

#[cfg(feature = "rfd-dialogs")]
pub fn save_file(filter: FileFilter<'_>, default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(filter.label, filter.extensions)
        .set_file_name(default_name)
        .save_file()
}

#[cfg(not(feature = "rfd-dialogs"))]
pub fn pick_file(filter: FileFilter<'_>) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let pat = filter
            .extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(";");
        let ps_filter = format!("{} ({pat})|{pat}|All Files (*.*)|*.*", filter.label);
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             Add-Type -AssemblyName System.Drawing; \
             $owner = New-Object System.Windows.Forms.Form; \
             $owner.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen; \
             $owner.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedToolWindow; \
             $owner.Size = New-Object System.Drawing.Size(1, 1); \
             $owner.Opacity = 0.0; \
             $owner.TopMost = $true; \
             $owner.ShowInTaskbar = $true; \
             $owner.Text = 'AquiferCraft'; \
             $owner.Show(); \
             $owner.Activate(); \
             $d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Filter = '{}'; \
             if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write($d.FileName) }}; \
             $owner.Close(); \
             $owner.Dispose()",
            ps_filter.replace('\'', "''")
        );
        #[cfg(target_os = "windows")]
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = filter;
        let out = std::process::Command::new("osascript")
            .args(["-e", "POSIX path of (choose file)"])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut cmd = std::process::Command::new("zenity");
        cmd.arg("--file-selection");
        let pat = filter
            .extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        if !pat.is_empty() {
            cmd.arg(format!("--file-filter={} | {pat}", filter.label));
        }
        let out = cmd.output().ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
}

#[cfg(not(feature = "rfd-dialogs"))]
pub fn pick_files(filter: FileFilter<'_>) -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let pat = filter
            .extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(";");
        let ps_filter = format!("{} ({pat})|{pat}|All Files (*.*)|*.*", filter.label);
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             Add-Type -AssemblyName System.Drawing; \
             $owner = New-Object System.Windows.Forms.Form; \
             $owner.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen; \
             $owner.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedToolWindow; \
             $owner.Size = New-Object System.Drawing.Size(1, 1); \
             $owner.Opacity = 0.0; \
             $owner.TopMost = $true; \
             $owner.ShowInTaskbar = $true; \
             $owner.Text = 'AquiferCraft'; \
             $owner.Show(); \
             $owner.Activate(); \
             $d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Multiselect = $true; \
             $d.Filter = '{}'; \
             if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write(($d.FileNames -join \"`n\")) }}; \
             $owner.Close(); \
             $owner.Dispose()",
            ps_filter.replace('\'', "''")
        );
        #[cfg(target_os = "windows")]
        use std::os::windows::process::CommandExt;
        let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
        else {
            return Vec::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        let _ = filter;
        let script = "set fs to choose file with multiple selections allowed\nset out to \"\"\nrepeat with f in fs\nset out to out & (POSIX path of f) & linefeed\nend repeat\nreturn out";
        let Ok(out) = std::process::Command::new("osascript")
            .args(["-e", script])
            .output()
        else {
            return Vec::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut cmd = std::process::Command::new("zenity");
        cmd.args(["--file-selection", "--multiple", "--separator=\n"]);
        let pat = filter
            .extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        if !pat.is_empty() {
            cmd.arg(format!("--file-filter={} | {pat}", filter.label));
        }
        let Ok(out) = cmd.output() else {
            return Vec::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }
}

#[cfg(not(feature = "rfd-dialogs"))]
pub fn save_file(filter: FileFilter<'_>, default_name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let pat = filter
            .extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(";");
        let default_ext = filter.extensions.first().copied().unwrap_or("");
        let ps_filter = format!("{} ({pat})|{pat}|All Files (*.*)|*.*", filter.label);
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Add-Type -AssemblyName System.Windows.Forms; \
             Add-Type -AssemblyName System.Drawing; \
             $owner = New-Object System.Windows.Forms.Form; \
             $owner.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen; \
             $owner.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedToolWindow; \
             $owner.Size = New-Object System.Drawing.Size(1, 1); \
             $owner.Opacity = 0.0; \
             $owner.TopMost = $true; \
             $owner.ShowInTaskbar = $true; \
             $owner.Text = 'AquiferCraft'; \
             $owner.Show(); \
             $owner.Activate(); \
             $d = New-Object System.Windows.Forms.SaveFileDialog; \
             $d.Filter = '{}'; \
             $d.FileName = '{}'; \
             $d.DefaultExt = '{}'; \
             $d.AddExtension = $true; \
             $d.OverwritePrompt = $true; \
             if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write($d.FileName) }}; \
             $owner.Close(); \
             $owner.Dispose()",
            ps_filter.replace('\'', "''"),
            default_name.replace('\'', "''"),
            default_ext.replace('\'', "''")
        );
        #[cfg(target_os = "windows")]
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = filter;
        let script = format!(
            "POSIX path of (choose file name default name \"{}\")",
            default_name.replace('"', "")
        );
        let out = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = filter;
        let out = std::process::Command::new("zenity")
            .args(["--file-selection", "--save", "--confirm-overwrite"])
            .arg(format!("--filename={default_name}"))
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
}
