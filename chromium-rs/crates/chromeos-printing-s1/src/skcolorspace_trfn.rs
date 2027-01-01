// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/skcolorspace_trfn.cc`, and the constants of
//! `skia/ext/skcolorspace_trfn.h` that do not name a Skia curve.
//!
//! The transfer functions are [`third_party_api::skia::TransferFunction`],
//! the `skcms_TransferFunction` of Skia.

use third_party_api::skia::TransferFunction;

/// Solves `y` = `alpha` * `x` for `alpha`. Returns `None` if there is no
/// solution, or the solution is 0.
fn get_linear_scale(x: f32, y: f32) -> Option<f32> {
    if x == 0.0 && y == 0.0 {
        return Some(0.0);
    }
    if x == 0.0 || y == 0.0 {
        return None;
    }
    Some(y / x)
}

/// Solves `y` = pow(`alpha`, 1/`g`) * `x` for `alpha`. Returns `None` if there
/// is no solution, or the solution is 0.
fn get_power_scale(x: f32, y: f32, g: f32) -> Option<f32> {
    if x == 0.0 && y == 0.0 {
        return Some(0.0);
    }
    if x == 0.0 || y == 0.0 {
        return None;
    }
    let alpha_to_ginv = y / x;
    Some(alpha_to_ginv.powf(g))
}

/// Returns a transfer function that is equal to `alpha` * `f`.
pub fn scale_transfer_function(f: &TransferFunction, alpha: f32) -> TransferFunction {
    let alpha_to_ginv = alpha.powf(1.0 / f.g);
    TransferFunction {
        g: f.g,
        a: alpha_to_ginv * f.a,
        b: alpha_to_ginv * f.b,
        c: alpha * f.c,
        d: f.d,
        e: alpha * f.e,
        f: alpha * f.f,
    }
}

/// Returns true if `y` = `alpha` * `x`, and stores alpha in `out_alpha` when
/// it is `Some`. Returns false if `x` is the zero function or `alpha` is zero.
pub fn is_scaled_transfer_function(
    x: &TransferFunction,
    y: &TransferFunction,
    out_alpha: Option<&mut f32>,
) -> bool {
    // The g and d parameters are unaffected by a scale. Require that they be
    // exactly the same.
    if x.g != y.g {
        return false;
    }
    if x.d != y.d {
        return false;
    }
    // Compute alpha for all variables. If alpha is 0 then the unscaled
    // parameter was 0 (and so alpha cannot be computed from it).
    let Some(c) = get_linear_scale(x.c, y.c) else {
        return false;
    };
    let Some(e) = get_linear_scale(x.e, y.e) else {
        return false;
    };
    let Some(f) = get_linear_scale(x.f, y.f) else {
        return false;
    };
    let Some(a) = get_power_scale(x.a, y.a, x.g) else {
        return false;
    };
    let Some(b) = get_power_scale(x.b, y.b, x.g) else {
        return false;
    };
    let alphas = [c, e, f, a, b];

    // Ensure all non-zero alphas are close to each other.
    const EPSILON: f32 = 1e-5;
    let mut alpha = 0.0f32;
    for &candidate in &alphas {
        if candidate == 0.0 {
            continue;
        }
        if alpha == 0.0 {
            alpha = candidate;
            continue;
        }
        // The power terms store a factor of alpha^(1/g). Raising their ratio
        // to g recovers alpha, but also amplifies small relative errors by
        // roughly g. The tolerance therefore scales with |alpha|, and EPSILON
        // is its minimum.
        if (alpha - candidate).abs() > EPSILON * 1.0f32.max(alpha.abs()) {
            return false;
        }
    }

    // Scaling by zero will just cause bugs, so reject it.
    if alpha == 0.0 {
        return false;
    }
    if let Some(out) = out_alpha {
        *out = alpha;
    }
    true
}

/// The constants of `SkNamedTransferFnExt` that do not need a Skia named
/// curve.
pub mod named_transfer_fn_ext {
    use third_party_api::skia::TransferFunction;

    /// Invalid primaries, initialized to zero.
    pub const INVALID: TransferFunction = TransferFunction {
        g: 0.0,
        a: 0.0,
        b: 0.0,
        c: 0.0,
        d: 0.0,
        e: 0.0,
        f: 0.0,
    };

    /// The interpretation of kRec709 that is produced by accelerated video
    /// decode on macOS. The C++ initializes the first two fields, g and a.
    pub const REC709_APPLE: TransferFunction = TransferFunction {
        g: 1.961,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 0.0,
        e: 0.0,
        f: 0.0,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A curve with all seven parameters different from zero. It stands in
    /// for a curve of the tests; the Skia named curves are not in the tree.
    fn curve() -> TransferFunction {
        TransferFunction {
            g: 2.4,
            a: 0.947_867_3,
            b: 0.052_132_7,
            c: 0.077_399_38,
            d: 0.040_45,
            e: 0.0,
            f: 0.0,
        }
    }

    #[test]
    fn scale_round_trips() {
        let x = curve();
        let alpha = 3.0f32;
        let y = scale_transfer_function(&x, alpha);
        let mut recovered = 0.0f32;
        assert!(is_scaled_transfer_function(&x, &y, Some(&mut recovered)));
        assert!((alpha - recovered).abs() < 0.001);
    }

    #[test]
    fn scale_really_scales_the_curve() {
        let x = curve();
        let alpha = 3.0f32;
        let y = scale_transfer_function(&x, alpha);
        // Offsets of the unscaled curve, without the pow and the linear part.
        let eval = |f: &TransferFunction, t: f32| -> f32 {
            if t < f.d {
                f.c * t + f.f
            } else {
                (f.a * t + f.b).powf(f.g) + f.e
            }
        };
        let mut t = 0.0f32;
        while t <= 1.0 {
            assert!((eval(&y, t) - alpha * eval(&x, t)).abs() < 0.001);
            t += 1.0 / 256.0;
        }
    }

    /// `EXPECT_FLOAT_EQ`: the two floats are at most 4 units in the last place
    /// apart, as in gtest.
    fn float_eq(a: f32, b: f32) -> bool {
        fn biased(bits: u32) -> u32 {
            const SIGN: u32 = 0x8000_0000;
            if bits & SIGN != 0 {
                (!bits).wrapping_add(1)
            } else {
                bits | SIGN
            }
        }
        biased(a.to_bits()).abs_diff(biased(b.to_bits())) <= 4
    }

    #[test]
    fn every_parameter_is_checked() {
        // The parameters that the C++ test changes: b (twice there), c, d, e,
        // f and g. The parameter a is changed too.
        let x = curve();
        let y = scale_transfer_function(&x, 3.0);
        let mut changed = [y; 7];
        changed[0].b *= 1.1;
        changed[1].c *= 1.1;
        changed[2].d += 0.04;
        changed[3].e += 0.1;
        changed[4].f += 0.04;
        changed[5].g += 1.0;
        changed[6].a *= 1.1;
        for z in &changed {
            assert!(!is_scaled_transfer_function(&x, z, None));
        }
    }

    #[test]
    fn high_hdr_headroom_scales_are_recovered() {
        let srgb = curve();
        for scale in [64.0f32, 92.0] {
            let scaled = scale_transfer_function(&srgb, scale);
            let mut recovered = 0.0f32;
            assert!(is_scaled_transfer_function(
                &srgb,
                &scaled,
                Some(&mut recovered)
            ));
            assert!(float_eq(scale, recovered), "{scale} {recovered}");
            let mut bent = scaled;
            bent.b *= 1.01;
            assert!(!is_scaled_transfer_function(&srgb, &bent, None));
        }
    }

    #[test]
    fn zero_scale_and_zero_function_are_rejected() {
        let zero = TransferFunction::default();
        assert!(!is_scaled_transfer_function(&zero, &zero, None));
        let x = curve();
        let scaled_by_zero = scale_transfer_function(&x, 0.0);
        assert!(!is_scaled_transfer_function(&x, &scaled_by_zero, None));
    }

    #[test]
    fn named_constants_have_their_values() {
        assert_eq!(named_transfer_fn_ext::INVALID, TransferFunction::default());
        assert_eq!(named_transfer_fn_ext::REC709_APPLE.g, 1.961);
        assert_eq!(named_transfer_fn_ext::REC709_APPLE.a, 1.0);
        assert_eq!(named_transfer_fn_ext::REC709_APPLE.b, 0.0);
    }
}
