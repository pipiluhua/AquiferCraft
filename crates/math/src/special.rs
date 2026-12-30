#![forbid(unsafe_code)]

use num_complex::Complex64;
use std::f64::consts::PI;

const EULER_GAMMA: f64 = 0.577_215_664_901_532_9;
const LN2: f64 = std::f64::consts::LN_2;

/// Compute the Theis well function W(u) = E_1(u) = \int_u^\infty (e^{-y}/y) dy for u > 0.
/// Uses power series for u <= 1.0 and Lentz continued fraction for u > 1.0.
pub fn well_function_theis(u: f64) -> f64 {
    if !u.is_finite() || u <= 0.0 {
        return f64::NAN;
    }
    if u > 700.0 {
        return 0.0;
    }
    if u <= 1.0 {
        // E1(u) = -gamma - ln(u) - sum_{k=1..inf} (-1)^k u^k / (k * k!)
        let mut sum = -EULER_GAMMA - u.ln();
        let mut term = 1.0;
        for k in 1..=80 {
            let kf = k as f64;
            term *= -u / kf;
            let delta = -term / kf;
            sum += delta;
            if delta.abs() <= sum.abs() * 1e-15 {
                break;
            }
        }
        sum.max(0.0)
    } else {
        // Modified Lentz continued fraction for E1(u) = e^{-u} / (u + 1 - 1/(u+3 - 4/(u+5 - ...)))
        let tiny = 1e-30;
        let mut b = u + 1.0;
        let mut c = 1.0 / tiny;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..=200 {
            let if64 = i as f64;
            let a = -if64 * if64;
            b += 2.0;
            d = a * d + b;
            if d.abs() < tiny {
                d = tiny;
            }
            c = b + a / c;
            if c.abs() < tiny {
                c = tiny;
            }
            d = 1.0 / d;
            let del = d * c;
            h *= del;
            if (del - 1.0).abs() <= 1e-15 {
                break;
            }
        }
        ((-u).exp() * h).max(0.0)
    }
}

/// Zero-order modified Bessel function of the first kind I0(x).
pub fn bessel_i0(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 3.75 {
        let y = (x / 3.75).powi(2);
        1.0 + y
            * (3.5156229
                + y * (3.0899424
                    + y * (1.2067492 + y * (0.2659732 + y * (0.0360768 + y * 0.0045813)))))
    } else {
        let y = 3.75 / ax;
        (ax.exp() / ax.sqrt())
            * (0.39894228
                + y * (0.01328592
                    + y * (0.00225319
                        + y * (-0.00157565
                            + y * (0.00916281
                                + y * (-0.02057706
                                    + y * (0.02635537
                                        + y * (-0.01647633 + y * 0.00392377))))))))
    }
}

/// First-order modified Bessel function of the first kind I1(x).
pub fn bessel_i1(x: f64) -> f64 {
    let ax = x.abs();
    let ans = if ax < 3.75 {
        let y = (x / 3.75).powi(2);
        ax * (0.5
            + y * (0.87890594
                + y * (0.51498869
                    + y * (0.15084934
                        + y * (0.02658733 + y * (0.00301532 + y * 0.00032411))))))
    } else {
        let y = 3.75 / ax;
        (ax.exp() / ax.sqrt())
            * (0.39894228
                + y * (-0.03988024
                    + y * (-0.00362018
                        + y * (0.00163801
                            + y * (-0.01031555
                                + y * (0.02282967
                                    + y * (-0.02895312
                                        + y * (0.01787654 - y * 0.00420059))))))))
    };
    if x < 0.0 { -ans } else { ans }
}

/// Zero-order modified Bessel function of the second kind K0(x) for x > 0.
pub fn bessel_k0(x: f64) -> f64 {
    if x <= 0.0 {
        return f64::INFINITY;
    }
    if x <= 2.0 {
        let y = (x * x) * 0.25;
        (-(x * 0.5).ln() * bessel_i0(x))
            + (-0.57721566
                + y * (0.42278420
                    + y * (0.23069756
                        + y * (0.03488590
                            + y * (0.00262698 + y * (0.00010750 + y * 0.0000074))))))
    } else if x > 700.0 {
        0.0
    } else {
        let y = 2.0 / x;
        ((-x).exp() / x.sqrt())
            * (1.25331414
                + y * (-0.07832358
                    + y * (0.02189568
                        + y * (-0.01062446
                            + y * (0.00587872 + y * (-0.00251540 + y * 0.00053208))))))
    }
}

/// First-order modified Bessel function of the second kind K1(x) for x > 0.
pub fn bessel_k1(x: f64) -> f64 {
    if x <= 0.0 {
        return f64::INFINITY;
    }
    if x <= 2.0 {
        let y = (x * x) * 0.25;
        ((x * 0.5).ln() * bessel_i1(x))
            + (1.0 / x)
                * (1.0
                    + y * (0.15443144
                        + y * (-0.67278579
                            + y * (-0.18156897
                                + y * (-0.01919402 + y * (-0.00110404 - y * 0.00004686))))))
    } else if x > 700.0 {
        0.0
    } else {
        let y = 2.0 / x;
        ((-x).exp() / x.sqrt())
            * (1.25331414
                + y * (0.23498619
                    + y * (-0.03655620
                        + y * (0.01504268
                            + y * (-0.00780353 + y * (0.00325614 - y * 0.00068245))))))
    }
}

/// Complex modified Bessel functions K0(z) and K1(z) for Re(z) > 0.
pub fn bessel_k0_k1_complex(z: Complex64) -> (Complex64, Complex64) {
    let r = z.norm();
    if r == 0.0 {
        return (Complex64::new(f64::INFINITY, 0.0), Complex64::new(f64::INFINITY, 0.0));
    }
    if r <= 7.5 {
        let x = 0.25 * z * z;
        let mut i0 = Complex64::new(1.0, 0.0);
        let mut term = Complex64::new(1.0, 0.0);
        for k in 1..=32 {
            let kf = k as f64;
            term *= x / (kf * kf);
            i0 += term;
            if term.norm() <= 1e-15 * i0.norm() {
                break;
            }
        }
        let mut k0 = -(0.5 * z).ln() * i0 - Complex64::new(EULER_GAMMA, 0.0) * i0;
        let mut coef = 0.0;
        let mut xpow = Complex64::new(1.0, 0.0);
        let mut denom = 1.0;
        for k in 1..=32 {
            let kf = k as f64;
            denom *= kf;
            coef += 1.0 / kf;
            xpow *= x;
            let delta = (coef / (denom * denom)) * xpow;
            k0 += delta;
            if delta.norm() <= 1e-15 * k0.norm().max(1e-30) {
                break;
            }
        }

        let y = 0.5 * z;
        let mut i1 = y;
        let mut xpow1 = Complex64::new(1.0, 0.0);
        let mut d1 = 1.0;
        let mut d2 = 1.0;
        for k in 1..=32 {
            let kf = k as f64;
            d1 *= kf;
            d2 *= kf + 1.0;
            xpow1 *= x;
            let delta = y * xpow1 / (d1 * d2);
            i1 += delta;
            if delta.norm() <= 1e-15 * i1.norm().max(1e-30) {
                break;
            }
        }
        let mut k1 = (Complex64::new(1.0, 0.0) / z)
            + (0.5 * z).ln() * i1
            + (-0.25 * z) * (-2.0 * EULER_GAMMA + 1.0);
        let mut n1 = -EULER_GAMMA;
        let mut n2 = -EULER_GAMMA + 1.0;
        let mut dn1 = 1.0;
        let mut dn2 = 1.0;
        let mut xp = Complex64::new(1.0, 0.0);
        for k in 1..=32 {
            let kf = k as f64;
            n1 += 1.0 / kf;
            n2 += 1.0 / (kf + 1.0);
            dn1 *= kf;
            dn2 *= kf + 1.0;
            xp *= x;
            let delta = (-0.25 * z) * (n1 + n2) * xp / (dn1 * dn2);
            k1 += delta;
            if delta.norm() <= 1e-15 * k1.norm().max(1e-30) {
                break;
            }
        }
        (k0, k1)
    } else {
        let base = (-z).exp() * (PI / 2.0).sqrt() / z.sqrt();
        let inv8z = Complex64::new(1.0, 0.0) / (8.0 * z);
        let mut s0 = Complex64::new(1.0, 0.0);
        let mut s1 = Complex64::new(1.0, 0.0);
        let mut t0 = Complex64::new(1.0, 0.0);
        let mut t1 = Complex64::new(1.0, 0.0);
        for i in 1..=20 {
            let k = (2 * i - 1) as f64;
            let if64 = i as f64;
            t0 *= (-(k * k) / if64) * inv8z;
            t1 *= ((4.0 - k * k) / if64) * inv8z;
            s0 += t0;
            s1 += t1;
            if t0.norm() <= 1e-15 && t1.norm() <= 1e-15 {
                break;
            }
        }
        (base * s0, base * s1)
    }
}

/// Stehfest (1970) Algorithm 368 Laplace inversion weights V_i for even N (typically 8..14).
pub fn stehfest_weights(n: usize) -> Vec<f64> {
    let n = if n.is_multiple_of(2) { n } else { n + 1 }.clamp(2, 20);
    let nh = n / 2;
    let mut fact = vec![1.0_f64; n + 1];
    for i in 2..=n {
        fact[i] = fact[i - 1] * (i as f64);
    }

    let mut v = vec![0.0_f64; n];
    for i in 1..=n {
        let k_start = i.div_ceil(2);
        let k_end = i.min(nh);
        let mut sum = 0.0;
        for k in k_start..=k_end {
            let kf = k as f64;
            let num = kf.powi(nh as i32) * fact[2 * k];
            let den = fact[nh - k] * fact[k] * fact[k - 1] * fact[i - k] * fact[2 * k - i];
            sum += num / den;
        }
        let sign = if (i + nh).is_multiple_of(2) { 1.0 } else { -1.0 };
        v[i - 1] = sign * sum;
    }
    v
}

/// Numerically invert Laplace-domain F(p) at time t > 0 using Stehfest weights.
pub fn stehfest_invert(t: f64, n: usize, mut f_laplace: impl FnMut(f64) -> f64) -> f64 {
    if !t.is_finite() || t <= 0.0 {
        return 0.0;
    }
    let weights = stehfest_weights(n);
    let mut sum = 0.0;
    for (idx, w) in weights.iter().enumerate() {
        let p = ((idx + 1) as f64) * LN2 / t;
        sum += w * f_laplace(p);
    }
    (sum * LN2 / t).max(0.0)
}

// 16-point Gauss-Legendre nodes & weights on [-1, 1]
const GL16_X: [f64; 8] = [
    0.09501250983763744,
    0.2816035507792589,
    0.45801677765722737,
    0.6178762444026438,
    0.755404408355003,
    0.8656312023878317,
    0.9445750230732326,
    0.9894009349916499,
];
const GL16_W: [f64; 8] = [
    0.1894506104550685,
    0.18260341504492358,
    0.16915651939500254,
    0.14959598881657674,
    0.12462897125553388,
    0.09515851168249279,
    0.06225352393864789,
    0.027152459411754095,
];

fn gauss_legendre_16(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let mid = 0.5 * (a + b);
    let half = 0.5 * (b - a);
    let mut sum = 0.0;
    for (&x, &w) in GL16_X.iter().zip(GL16_W.iter()) {
        let dx = half * x;
        sum += w * (f(mid - dx) + f(mid + dx));
    }
    half * sum
}

/// Hantush-Jacob (1955) leaky well function W(u, beta) = \int_u^\infty (1/y) exp(-y - beta^2/(4y)) dy,
/// where beta = r / B >= 0.
pub fn hantush_well_function(u: f64, beta: f64) -> f64 {
    if !u.is_finite() || u <= 0.0 || !beta.is_finite() || beta < 0.0 {
        return f64::NAN;
    }
    if beta == 0.0 {
        return well_function_theis(u);
    }
    let b2_4 = 0.25 * beta * beta;
    if beta > 600.0 {
        return 0.0;
    }
    // For tiny u, W(u, beta) -> 2 * K0(beta). Specifically if b2_4 / u > 700, integrand below u is tiny,
    // wait: steady state is 2*K0(beta) when u is much smaller than beta^2/4.
    let steady = 2.0 * bessel_k0(beta);
    if u < 1e-12 && b2_4 / u > 45.0 {
        return steady;
    }
    if u > 700.0 {
        return 0.0;
    }

    // Substitute y = exp(z) => dy/y = dz, integral from z_min = ln(u) to z_max.
    // Integrand exp(-exp(z) - b2_4 * exp(-z)) peaks at z* = 0.5 * ln(b2_4) = ln(beta/2) and decays super-exponentially.
    let z_min = u.ln();
    let z_peak = (0.5 * beta).ln().max(z_min);
    // Upper bound must cover exp(-exp(z)) < 1e-17 even when z_peak < 0 (small beta -> Theis limit)
    let z_upper = (z_peak + 4.5).max(z_min + 4.0).max(3.7).min(7.0);
    if z_upper <= z_min {
        return 0.0;
    }

    let integrand = |z: f64| -> f64 {
        let ez = z.exp();
        let arg = ez + b2_4 / ez;
        if arg > 740.0 { 0.0 } else { (-arg).exp() }
    };

    // Bounded panel width <= 0.8 gives machine precision across wide log ranges
    let mut bounds = vec![z_min];
    let n_panels = (((z_upper - z_min) / 0.8).ceil() as usize).clamp(8, 48);
    let step = (z_upper - z_min) / (n_panels as f64);
    for i in 1..n_panels {
        bounds.push(z_min + (i as f64) * step);
    }
    bounds.push(z_upper);

    let mut total = 0.0;
    for w in bounds.windows(2) {
        total += gauss_legendre_16(w[0], w[1], integrand);
    }
    total.min(steady)
}

/// Jacob & Lohman (1952) flowing well function G(alpha) for constant drawdown.
/// Laplace transform in alpha = T*t / (S * r_w^2): G_bar(p) = K1(sqrt(p)) / (sqrt(p) * K0(sqrt(p))).
pub fn jacob_lohman_g(alpha: f64) -> f64 {
    if !alpha.is_finite() || alpha <= 0.0 {
        return f64::NAN;
    }
    stehfest_invert(alpha, 12, |p| {
        let sq = p.sqrt();
        if sq > 650.0 {
            1.0 / sq
        } else {
            let k0 = bessel_k0(sq);
            let k1 = bessel_k1(sq);
            if k0 <= 0.0 { 0.0 } else { k1 / (sq * k0) }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theis_well_function_matches_handbook_values() {
        // Exact E1(u) values
        assert!((well_function_theis(1.0) - 0.2193839343955203).abs() < 1e-12);
        assert!((well_function_theis(0.1) - 1.8229239584193906).abs() < 1e-12);
        assert!((well_function_theis(0.01) - 4.0379295765381134).abs() < 1e-12);
        assert!((well_function_theis(0.0001) - 8.633224704574651).abs() < 1e-12);
        assert!((well_function_theis(2.0) - 0.04890051070806112).abs() < 1e-12);
    }

    #[test]
    fn hantush_well_function_matches_theis_and_steady_limits() {
        // At r/B = 0, equals W(u)
        assert!((hantush_well_function(0.05, 0.0) - well_function_theis(0.05)).abs() < 1e-12);
        // Verified Walton / Hantush value: W(0.01, 0.2) = 3.28749...
        let w = hantush_well_function(0.01, 0.2);
        assert!((w - 3.28749085).abs() < 1e-4, "got {w}");
        // Steady state u -> 0, r/B = 0.5 => 2 * K0(0.5) = 2 * 0.924419 = 1.848838
        let wss = hantush_well_function(1e-14, 0.5);
        assert!((wss - 2.0 * bessel_k0(0.5)).abs() < 1e-6, "got {wss}");
        // Very small nonzero beta -> recovers W(u) cleanly without upper-tail truncation
        let w_tiny_b = hantush_well_function(0.00434, 2.5e-8);
        let w_theis = well_function_theis(0.00434);
        assert!((w_tiny_b - w_theis).abs() < 1e-9, "tiny beta={w_tiny_b}, theis={w_theis}");
    }

    #[test]
    fn jacob_lohman_g_behaves_physically() {
        // At large alpha=1e4, G(alpha) ~ 2 / ln(2.25 * alpha) = 2 / ln(22500) ~ 0.19958
        let g = jacob_lohman_g(1e4);
        let approx = 2.0 / (2.25 * 1e4_f64).ln();
        assert!((g - approx).abs() < 0.01, "g={g} approx={approx}");
    }
}
