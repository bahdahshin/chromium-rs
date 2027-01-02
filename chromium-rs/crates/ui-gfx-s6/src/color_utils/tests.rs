// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `ui/gfx/color_utils_unittest.cc`.
//!
//! The Skia colours `SK_ColorRED`, `SK_ColorYELLOW`, `SK_ColorMAGENTA` and
//! `SK_ColorLTGRAY` are defined in Skia's `SkColor.h`, which is not in the source
//! tree. The values here are those of that header.

use third_party_api::skia::{color_set_rgb, COLOR_BLACK};
use ui_gfx_s2::color_palette::{
    DISABLED_CONTROL_ALPHA, GOOGLE_BLUE_050, GOOGLE_BLUE_100, GOOGLE_BLUE_200, GOOGLE_BLUE_300,
    GOOGLE_BLUE_400, GOOGLE_BLUE_500, GOOGLE_BLUE_600, GOOGLE_BLUE_700, GOOGLE_BLUE_800,
    GOOGLE_BLUE_900, GOOGLE_GREEN_500, GOOGLE_GREY_900, GOOGLE_RED_050,
};

use super::*;

const SK_COLOR_RED: Color = color_set_argb(0xFF, 0xFF, 0x00, 0x00);
const SK_COLOR_YELLOW: Color = color_set_argb(0xFF, 0xFF, 0xFF, 0x00);
const SK_COLOR_MAGENTA: Color = color_set_argb(0xFF, 0xFF, 0x00, 0xFF);
const SK_COLOR_LTGRAY: Color = color_set_rgb(0xCC, 0xCC, 0xCC);

/// `EXPECT_FLOAT_EQ`: equal within four units in the last place.
fn assert_float_eq(actual: f32, expected: f32) {
    let tolerance = 4.0 * f32::EPSILON * expected.abs().max(f32::MIN_POSITIVE);
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual {actual}, expected {expected}"
    );
}

/// `EXPECT_DOUBLE_EQ`: equal within four units in the last place.
fn assert_double_eq(actual: f64, expected: f64) {
    let tolerance = 4.0 * f64::EPSILON * expected.abs().max(f64::MIN_POSITIVE);
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual {actual}, expected {expected}"
    );
}

/// The next float above `value`, for `value` in (0, 21), as `std::nextafter`
/// gives towards `kMaximumPossibleContrast`.
fn next_after_up(value: f32) -> f32 {
    f32::from_bits(value.to_bits() + 1)
}

#[test]
fn sk_color_to_hsl_red() {
    let hsl = sk_color_to_hsl(SK_COLOR_RED);
    assert_double_eq(hsl.h, 0.0);
    assert_double_eq(hsl.s, 1.0);
    assert_double_eq(hsl.l, 0.5);
}

#[test]
fn sk_color_to_hsl_grey() {
    let hsl = sk_color_to_hsl(color_set_argb(255, 128, 128, 128));
    assert_double_eq(hsl.h, 0.0);
    assert_double_eq(hsl.s, 0.0);
    // Accurate to two decimal places.
    assert_eq!((hsl.l * 100.0) as i32, (0.5 * 100.0) as i32);
}

#[test]
fn hsl_to_sk_color_with_alpha() {
    let red = color_set_argb(128, 255, 0, 0);
    let hsl = Hsl {
        h: 0.0,
        s: 1.0,
        l: 0.5,
    };
    let result = hsl_to_sk_color(hsl, 128);
    assert_eq!(color_get_a(red), color_get_a(result));
    assert_eq!(color_get_r(red), color_get_r(result));
    assert_eq!(color_get_g(red), color_get_g(result));
    assert_eq!(color_get_b(red), color_get_b(result));
}

#[test]
fn rgb_to_hsl_round_trip() {
    // Just spot check values near the edges.
    for (start, end) in [(0u16, 10u16), (240u16, 256u16)] {
        for r in start..end {
            for g in start..end {
                for b in start..end {
                    let rgb = color_set_argb(255, r as u8, g as u8, b as u8);
                    let hsl = sk_color_to_hsl(rgb);
                    let out = hsl_to_sk_color(hsl, 255);
                    assert_eq!(color_get_r(out), color_get_r(rgb));
                    assert_eq!(color_get_g(out), color_get_g(rgb));
                    assert_eq!(color_get_b(out), color_get_b(rgb));
                }
            }
        }
    }
}

#[test]
fn is_within_hsl_range() {
    let mut hsl = Hsl {
        h: 0.3,
        s: 0.4,
        l: 0.5,
    };
    let lower = Hsl {
        h: 0.2,
        s: 0.3,
        l: 0.4,
    };
    let upper = Hsl {
        h: 0.4,
        s: 0.5,
        l: 0.6,
    };
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));

    // Bounds are inclusive.
    hsl.h = 0.2;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.h = 0.4;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.s = 0.3;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.s = 0.5;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.l = 0.4;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.l = 0.6;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
}

#[test]
fn is_within_hsl_range_hue_wrap_around() {
    let mut hsl = Hsl {
        h: 0.3,
        s: 0.4,
        l: 0.5,
    };
    let lower = Hsl {
        h: 0.8,
        s: -1.0,
        l: -1.0,
    };
    let upper = Hsl {
        h: 1.2,
        s: -1.0,
        l: -1.0,
    };
    hsl.h = 0.1;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.h = 0.9;
    assert!(super::is_within_hsl_range(&hsl, &lower, &upper));
    hsl.h = 0.3;
    assert!(!super::is_within_hsl_range(&hsl, &lower, &upper));
}

#[test]
fn is_hsl_shift_meaningful() {
    let noop_all_neg_one = Hsl {
        h: -1.0,
        s: -1.0,
        l: -1.0,
    };
    let noop_s_point_five = Hsl {
        h: -1.0,
        s: 0.5,
        l: -1.0,
    };
    let noop_l_point_five = Hsl {
        h: -1.0,
        s: -1.0,
        l: 0.5,
    };
    let only_h = Hsl {
        h: 0.1,
        s: -1.0,
        l: -1.0,
    };
    let only_s = Hsl {
        h: -1.0,
        s: 0.1,
        l: -1.0,
    };
    let only_l = Hsl {
        h: -1.0,
        s: -1.0,
        l: 0.1,
    };
    let only_hs = Hsl {
        h: 0.1,
        s: 0.1,
        l: -1.0,
    };
    let only_hl = Hsl {
        h: 0.1,
        s: -1.0,
        l: 0.1,
    };
    let only_sl = Hsl {
        h: -1.0,
        s: 0.1,
        l: 0.1,
    };
    let all_set = Hsl {
        h: 0.1,
        s: 0.2,
        l: 0.3,
    };
    assert!(!super::is_hsl_shift_meaningful(&noop_all_neg_one));
    assert!(!super::is_hsl_shift_meaningful(&noop_s_point_five));
    assert!(!super::is_hsl_shift_meaningful(&noop_l_point_five));
    assert!(super::is_hsl_shift_meaningful(&only_h));
    assert!(super::is_hsl_shift_meaningful(&only_s));
    assert!(super::is_hsl_shift_meaningful(&only_l));
    assert!(super::is_hsl_shift_meaningful(&only_hs));
    assert!(super::is_hsl_shift_meaningful(&only_hl));
    assert!(super::is_hsl_shift_meaningful(&only_sl));
    assert!(super::is_hsl_shift_meaningful(&all_set));
}

#[test]
fn color_to_hsl_register_spill() {
    // In an opt build on Linux, this was causing a register spill when converting
    // from SkColor to HSL.
    let input = color_set_argb(255, 206, 154, 89);
    let hsl = Hsl {
        h: -1.0,
        s: -1.0,
        l: -1.0,
    };
    let result = hsl_shift(input, &hsl);

    // |result| is the same as |input|, since the shift means no colour change.
    assert_eq!(color_get_a(input), color_get_a(result));
    assert_eq!(color_get_r(input), color_get_r(result));
    assert_eq!(color_get_g(input), color_get_g(result));
    assert_eq!(color_get_b(input), color_get_b(result));
}

#[test]
fn alpha_blend_endpoints_and_transparency() {
    let fore = color_set_argb(255, 200, 200, 200);
    let mut back = color_set_argb(255, 100, 100, 100);
    assert!(super::alpha_blend_float(fore, back, 1.0) == fore);
    assert!(super::alpha_blend_float(fore, back, 0.0) == back);

    // One is fully transparent, result is partially transparent.
    back = color_set_a(back, 0);
    assert_eq!(136, color_get_a(super::alpha_blend(fore, back, 136)));

    // Both are fully transparent, result is fully transparent.
    let fore = color_set_a(fore, 0);
    assert_eq!(0, color_get_a(super::alpha_blend_float(fore, back, 1.0)));
}

#[test]
fn sk_color_to_rgba_string_test() {
    let color = color_set_argb(153, 100, 150, 200);
    assert_eq!(sk_color_to_rgba_string(color), "rgba(100,150,200,0.6)");
}

#[test]
fn sk_color_to_rgb_string_test() {
    let color = color_set_argb(200, 50, 100, 150);
    assert_eq!(sk_color_to_rgb_string(color), "50,100,150");
}

#[test]
fn is_dark_darkest_color_change() {
    assert!(!is_dark(SK_COLOR_LTGRAY));
    let old_darkest_color = set_darkest_color_for_testing(SK_COLOR_LTGRAY);
    assert!(is_dark(SK_COLOR_LTGRAY));
    set_darkest_color_for_testing(old_darkest_color);
}

#[test]
fn midpoint_luminance_matches() {
    let old_darkest_color = set_darkest_color_for_testing(COLOR_BLACK);
    let (darkest, midpoint, lightest) = get_luminances_for_testing();
    assert_float_eq(
        get_contrast_ratio_from_luminances(darkest, midpoint),
        get_contrast_ratio_from_luminances(midpoint, lightest),
    );

    set_darkest_color_for_testing(old_darkest_color);
    let (darkest, midpoint, lightest) = get_luminances_for_testing();
    assert_float_eq(
        get_contrast_ratio_from_luminances(darkest, midpoint),
        get_contrast_ratio_from_luminances(midpoint, lightest),
    );
}

#[test]
fn get_color_with_max_contrast_test() {
    let old_darkest_color = set_darkest_color_for_testing(COLOR_BLACK);
    assert_eq!(COLOR_WHITE, get_color_with_max_contrast(COLOR_BLACK));
    assert_eq!(
        COLOR_WHITE,
        get_color_with_max_contrast(color_set_rgb(0x75, 0x75, 0x75))
    );
    assert_eq!(COLOR_BLACK, get_color_with_max_contrast(COLOR_WHITE));
    assert_eq!(
        COLOR_BLACK,
        get_color_with_max_contrast(color_set_rgb(0x76, 0x76, 0x76))
    );

    set_darkest_color_for_testing(old_darkest_color);
    assert_eq!(old_darkest_color, get_color_with_max_contrast(COLOR_WHITE));
}

#[test]
fn get_endpoint_color_with_min_contrast_test() {
    let old_darkest_color = set_darkest_color_for_testing(COLOR_BLACK);
    assert_eq!(
        COLOR_BLACK,
        get_endpoint_color_with_min_contrast(COLOR_BLACK)
    );
    assert_eq!(
        COLOR_BLACK,
        get_endpoint_color_with_min_contrast(color_set_rgb(0x75, 0x75, 0x75))
    );
    assert_eq!(
        COLOR_WHITE,
        get_endpoint_color_with_min_contrast(COLOR_WHITE)
    );
    assert_eq!(
        COLOR_WHITE,
        get_endpoint_color_with_min_contrast(color_set_rgb(0x76, 0x76, 0x76))
    );

    set_darkest_color_for_testing(old_darkest_color);
    assert_eq!(
        old_darkest_color,
        get_endpoint_color_with_min_contrast(old_darkest_color)
    );
}

#[test]
fn blend_for_min_contrast_foreground_already_meets_minimum() {
    let result = blend_for_min_contrast(
        COLOR_BLACK,
        COLOR_WHITE,
        None,
        MINIMUM_READABLE_CONTRAST_RATIO,
    );
    assert_eq!(SK_ALPHA_TRANSPARENT, result.alpha);
    assert_eq!(COLOR_BLACK, result.color);
}

#[test]
fn blend_for_min_contrast_blend_darker() {
    let foreground = color_set_rgb(0xAA, 0xAA, 0xAA);
    let result = blend_for_min_contrast(
        foreground,
        COLOR_WHITE,
        None,
        MINIMUM_READABLE_CONTRAST_RATIO,
    );
    assert_ne!(SK_ALPHA_TRANSPARENT, result.alpha);
    assert_ne!(foreground, result.color);
    assert!(get_contrast_ratio(result.color, COLOR_WHITE) >= MINIMUM_READABLE_CONTRAST_RATIO);
}

#[test]
fn blend_for_min_contrast_blend_lighter() {
    let foreground = color_set_rgb(0x33, 0x33, 0x33);
    let result = blend_for_min_contrast(
        foreground,
        COLOR_BLACK,
        None,
        MINIMUM_READABLE_CONTRAST_RATIO,
    );
    assert_ne!(SK_ALPHA_TRANSPARENT, result.alpha);
    assert_ne!(foreground, result.color);
    assert!(get_contrast_ratio(result.color, COLOR_BLACK) >= MINIMUM_READABLE_CONTRAST_RATIO);
}

#[test]
fn blend_for_min_contrast_stops_at_darkest_color() {
    let darkest_color = color_set_rgb(0x44, 0x44, 0x44);
    let old_darkest_color = set_darkest_color_for_testing(darkest_color);
    assert_eq!(
        darkest_color,
        blend_for_min_contrast(
            color_set_rgb(0x55, 0x55, 0x55),
            color_set_rgb(0xAA, 0xAA, 0xAA),
            None,
            MINIMUM_READABLE_CONTRAST_RATIO,
        )
        .color
    );
    set_darkest_color_for_testing(old_darkest_color);
}

#[test]
fn blend_for_min_contrast_computes_expected_opacities() {
    let source = color_set_rgb(0xDE, 0xE1, 0xE6);
    let target = color_set_rgb(0xFF, 0xFF, 0xFF);
    let base = source;

    let mut alpha = blend_for_min_contrast(source, base, Some(target), 1.11).alpha;
    assert!((f32::from(alpha) / 255.0 - 0.4).abs() <= 0.03);

    alpha = blend_for_min_contrast(source, base, Some(target), 1.19).alpha;
    assert!((f32::from(alpha) / 255.0 - 0.65).abs() <= 0.03);

    alpha = blend_for_min_contrast(source, base, Some(target), 1.13728).alpha;
    assert!((f32::from(alpha) / 255.0 - 0.45).abs() <= 0.03);
}

#[test]
fn blend_toward_max_contrast_preserves_alpha() {
    let test_colors = [
        COLOR_BLACK,
        COLOR_WHITE,
        SK_COLOR_RED,
        SK_COLOR_YELLOW,
        SK_COLOR_MAGENTA,
        GOOGLE_GREEN_500,
        GOOGLE_RED_050,
        GOOGLE_BLUE_800,
    ];
    let test_alphas = [SK_ALPHA_TRANSPARENT, 0x0F, DISABLED_CONTROL_ALPHA, 0xDD];
    let blend_alpha = 0x7F;

    for color in test_colors {
        let opaque_result = blend_toward_max_contrast(color, blend_alpha);
        for alpha in test_alphas {
            let input = color_set_a(color, alpha);
            let result = blend_toward_max_contrast(input, blend_alpha);
            // Alpha was preserved.
            assert_eq!(color_get_a(result), alpha);
            // RGB channels unaffected by alpha of input.
            assert_eq!(color_set_a(result, SK_ALPHA_OPAQUE), opaque_result);
        }
    }
}

#[test]
fn blend_for_min_contrast_matches_naive_implementation() {
    const DEFAULT_FOREGROUND: Color = color_set_rgb(0xDE, 0xE1, 0xE6);
    const HIGH_CONTRAST_FOREGROUND: Color = COLOR_WHITE;
    const BACKGROUND: Color = DEFAULT_FOREGROUND;
    const CONTRAST_RATIO: f32 = 1.11;

    let result = blend_for_min_contrast(
        DEFAULT_FOREGROUND,
        BACKGROUND,
        Some(HIGH_CONTRAST_FOREGROUND),
        CONTRAST_RATIO,
    );

    // The naive implementation is a direct translation of the function description.
    let mut alpha = SK_ALPHA_TRANSPARENT;
    let mut color = DEFAULT_FOREGROUND;
    for i in 0..=SK_ALPHA_OPAQUE {
        alpha = i;
        color = alpha_blend(HIGH_CONTRAST_FOREGROUND, DEFAULT_FOREGROUND, alpha);
        if get_contrast_ratio(color, BACKGROUND) >= CONTRAST_RATIO {
            break;
        }
    }
    assert_eq!(alpha, result.alpha);
    assert_eq!(color, result.color);
}

#[test]
fn pick_google_color_test() {
    // If the input colour already has sufficient contrast, it should be accepted.
    assert_eq!(
        GOOGLE_BLUE_800,
        pick_google_color(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            1.1,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_600,
        pick_google_color(
            GOOGLE_BLUE_600,
            GOOGLE_BLUE_700,
            1.1,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If it does not, it should stay on the same side of the background if
    // possible.
    assert_eq!(
        GOOGLE_BLUE_900,
        pick_google_color(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            1.25,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_500,
        pick_google_color(
            GOOGLE_BLUE_600,
            GOOGLE_BLUE_700,
            1.25,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If even Blue 900 does not contrast enough, Grey 900 is a slightly darker
    // colour.
    assert_eq!(
        GOOGLE_GREY_900,
        pick_google_color(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            1.5,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If no dark colours have enough contrast, the result should be a lighter
    // colour instead.
    assert_eq!(
        GOOGLE_BLUE_200,
        pick_google_color(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            3.0,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If the requested contrast is too high for any colour to be sufficient, the
    // result should be the most-contrasting endpoint.
    assert_eq!(
        COLOR_WHITE,
        pick_google_color(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            MAXIMUM_POSSIBLE_CONTRAST,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // Matching the background exactly is reasonable, if the minimum contrast is
    // zero.
    assert_eq!(
        GOOGLE_BLUE_700,
        pick_google_color(GOOGLE_BLUE_800, GOOGLE_BLUE_700, 0.0, 1.2)
    );

    // Blue 600 is the only colour that fits in the requested contrast window, but
    // it is on the other side of the background from the input, so something
    // closer to the input is used instead.
    assert_eq!(
        GOOGLE_BLUE_800,
        pick_google_color(GOOGLE_BLUE_900, GOOGLE_BLUE_700, 1.18, 1.2)
    );

    // If only the search endpoint reaches the minimum contrast, it should still be
    // returned.
    let darker_than_blue900 = next_after_up(get_contrast_ratio(GOOGLE_BLUE_900, COLOR_WHITE));
    assert_eq!(
        GOOGLE_GREY_900,
        pick_google_color(
            GOOGLE_BLUE_050,
            COLOR_WHITE,
            darker_than_blue900,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // When reducing contrast, if the nearest candidate to the background would
    // violate `min_contrast`, the reverse search should still be able to return
    // the endpoint at the source colour.
    let above_blue100 = next_after_up(get_contrast_ratio(GOOGLE_BLUE_100, GOOGLE_BLUE_200));
    assert_eq!(
        GOOGLE_BLUE_050,
        pick_google_color(
            GOOGLE_BLUE_050,
            GOOGLE_BLUE_200,
            above_blue100,
            above_blue100
        )
    );
}

#[test]
fn pick_google_color_two_backgrounds_test() {
    // If the input colour already has sufficient contrast, it should be accepted.
    assert_eq!(
        GOOGLE_BLUE_800,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.1,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_600,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_600,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.1,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_300,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_300,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.1,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_100,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_100,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.1,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If it does not, it should stay on the same side of the background if
    // possible.
    assert_eq!(
        GOOGLE_BLUE_900,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.25,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_500,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_600,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.25,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_400,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_300,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.3,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_050,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_100,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.3,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If the blue endpoints do not contrast enough, the grey endpoints are
    // available.
    assert_eq!(
        GOOGLE_GREY_900,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.5,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        COLOR_WHITE,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_100,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_200,
            1.5,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If it is not possible to achieve sufficient contrast on the same side of the
    // background, then the result colour should cross to the other side.
    assert_eq!(
        GOOGLE_BLUE_500,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_100,
            GOOGLE_BLUE_200,
            GOOGLE_BLUE_900,
            1.7,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );
    assert_eq!(
        GOOGLE_BLUE_100,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_600,
            3.0,
            MAXIMUM_POSSIBLE_CONTRAST
        )
    );

    // If the requested contrast is too high for any colour to be sufficient, the
    // result should be the most-contrasting point.
    assert_eq!(
        COLOR_WHITE,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_600,
            MAXIMUM_POSSIBLE_CONTRAST,
            MAXIMUM_POSSIBLE_CONTRAST,
        )
    );
    assert_eq!(
        GOOGLE_GREY_900,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_100,
            GOOGLE_BLUE_200,
            GOOGLE_BLUE_300,
            MAXIMUM_POSSIBLE_CONTRAST,
            MAXIMUM_POSSIBLE_CONTRAST,
        )
    );
    assert_eq!(
        GOOGLE_BLUE_400,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_100,
            GOOGLE_BLUE_900,
            GOOGLE_BLUE_050,
            MAXIMUM_POSSIBLE_CONTRAST,
            MAXIMUM_POSSIBLE_CONTRAST,
        )
    );

    // Matching the background exactly is reasonable, if the minimum contrast is
    // zero.
    assert_eq!(
        GOOGLE_BLUE_700,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_800,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_600,
            0.0,
            1.2
        )
    );

    // Blue 600 is the only colour that fits in the requested contrast window, but
    // it is on the other side of the background from the input, so something
    // closer to the input is used instead.
    assert_eq!(
        GOOGLE_BLUE_800,
        pick_google_color_two_backgrounds(
            GOOGLE_BLUE_900,
            GOOGLE_BLUE_700,
            GOOGLE_BLUE_500,
            1.18,
            1.2
        )
    );
}

#[test]
fn get_contrast_ratio_and_luminance_are_consistent() {
    // The SkColor overload is the luminance overload applied to both colours.
    let a = color_set_rgb(0x12, 0x34, 0x56);
    let b = color_set_rgb(0xFE, 0xDC, 0xBA);
    assert_float_eq(
        get_contrast_ratio(a, b),
        get_contrast_ratio_from_luminances(get_relative_luminance(a), get_relative_luminance(b)),
    );
    let a4 = color4f_from_color(a);
    let b4 = color4f_from_color(b);
    assert_float_eq(get_contrast_ratio_4f(a4, b4), get_contrast_ratio(a, b));
}

#[test]
fn relative_luminance_of_black_and_white() {
    assert_eq!(get_relative_luminance(COLOR_BLACK), 0.0);
    assert!((get_relative_luminance(COLOR_WHITE) - 1.0).abs() <= 1e-6);
}

#[test]
fn luma_of_primaries() {
    // 0.299 * 255 = 76.245, 0.587 * 255 = 149.685, 0.114 * 255 = 29.07.
    assert_eq!(get_luma(color_set_rgb(255, 0, 0)), 76);
    assert_eq!(get_luma(color_set_rgb(0, 255, 0)), 150);
    assert_eq!(get_luma(color_set_rgb(0, 0, 255)), 29);
}

#[test]
fn invert_color_keeps_alpha() {
    let color = color_set_argb(100, 10, 20, 30);
    assert_eq!(invert_color(color), color_set_argb(100, 245, 235, 225));
}

#[test]
fn rgba_strings_of_float_colors() {
    let color = Color4f {
        r: 0.5,
        g: 0.25,
        b: 1.0,
        a: 0.0,
    };
    assert_eq!(
        sk_color4f_to_rgba_string(color),
        "rgba(0.500000, 0.250000, 1.000000, 0.000000"
    );
    assert_eq!(
        sk_color4f_to_rgb_string(color),
        "rgba(0.500000, 0.250000, 1.000000"
    );
}

#[test]
fn derive_default_icon_color_is_blended() {
    // The derived colour keeps the alpha of the text colour.
    let icon = derive_default_icon_color(color_set_argb(200, 0, 0, 0));
    assert_eq!(color_get_a(icon), 200);
    assert!(color_get_r(icon) > 0);
}

#[test]
fn pick_contrasting_color_picks_higher_contrast() {
    assert_eq!(
        pick_contrasting_color(COLOR_BLACK, COLOR_WHITE, color_set_rgb(0x20, 0x20, 0x20)),
        COLOR_WHITE
    );
    assert_eq!(
        pick_contrasting_color(COLOR_WHITE, COLOR_BLACK, color_set_rgb(0x20, 0x20, 0x20)),
        COLOR_WHITE
    );
}

#[test]
fn make_hsl_shift_valid_replaces_out_of_range_with_minus_one() {
    let mut hsl = Hsl {
        h: 1.5,
        s: 0.5,
        l: -0.2,
    };
    make_hsl_shift_valid(&mut hsl);
    assert_eq!(
        hsl,
        Hsl {
            h: -1.0,
            s: 0.5,
            l: -1.0,
        }
    );
    assert!(!super::is_hsl_shift_meaningful(&Hsl {
        h: -1.0,
        s: 0.5,
        l: -1.0,
    }));
}

#[test]
fn hsl_shift_saturation_zero_removes_colour() {
    let shifted = hsl_shift(
        color_set_rgb(200, 50, 50),
        &Hsl {
            h: -1.0,
            s: 0.0,
            l: -1.0,
        },
    );
    // A fully desaturated colour has equal channels.
    assert_eq!(color_get_r(shifted), color_get_g(shifted));
    assert_eq!(color_get_g(shifted), color_get_b(shifted));
}

#[test]
fn hsl_shift_lightness_zero_is_black() {
    let shifted = hsl_shift(
        color_set_rgb(200, 50, 50),
        &Hsl {
            h: -1.0,
            s: -1.0,
            l: 0.0,
        },
    );
    assert_eq!(shifted, color_set_argb(255, 0, 0, 0));
}

#[test]
fn alpha_blend_uses_the_float_alpha_in_endpoints() {
    let fore = color_set_argb(255, 10, 20, 30);
    let back = color_set_argb(255, 200, 210, 220);
    assert_eq!(alpha_blend(fore, back, 255), fore);
    assert_eq!(alpha_blend(fore, back, 0), back);
}

#[test]
fn get_resulting_paint_color_opaque_foreground_is_unchanged() {
    let fore = color_set_rgb(10, 20, 30);
    let back = color_set_rgb(200, 210, 220);
    assert_eq!(get_resulting_paint_color(fore, back), fore);
}

#[test]
fn set_darkest_color_updates_midpoint() {
    let old = set_darkest_color_for_testing(COLOR_BLACK);
    let (_, midpoint, _) = get_luminances_for_testing();
    assert!(midpoint > 0.0 && midpoint < 1.0);
    set_darkest_color_for_testing(old);
}
