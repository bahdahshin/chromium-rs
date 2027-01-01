// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/color_utils.h` and `color_utils.cc`: contrast, luminance, HSL and
//! alpha helpers, and the choice of Google palette colours.
//!
//! The darkest colour and the luminance midpoint are global state in the C++.
//! They are thread-local here, so each thread has its own values, and tests on
//! different threads do not see each other's changes.

use std::cell::Cell;

use third_party_api::skia::{
    color_get_a, color_get_b, color_get_g, color_get_r, color_set_a, color_set_argb, Color,
    Color4f, COLOR_TRANSPARENT, COLOR_WHITE,
};
use ui_gfx_s2::color_palette::{
    GOOGLE_BLUE_050, GOOGLE_BLUE_100, GOOGLE_BLUE_200, GOOGLE_BLUE_300, GOOGLE_BLUE_400,
    GOOGLE_BLUE_500, GOOGLE_BLUE_600, GOOGLE_BLUE_700, GOOGLE_BLUE_800, GOOGLE_BLUE_900,
    GOOGLE_CYAN_050, GOOGLE_CYAN_100, GOOGLE_CYAN_200, GOOGLE_CYAN_300, GOOGLE_CYAN_400,
    GOOGLE_CYAN_500, GOOGLE_CYAN_600, GOOGLE_CYAN_700, GOOGLE_CYAN_800, GOOGLE_CYAN_900,
    GOOGLE_GREEN_050, GOOGLE_GREEN_100, GOOGLE_GREEN_200, GOOGLE_GREEN_300, GOOGLE_GREEN_400,
    GOOGLE_GREEN_500, GOOGLE_GREEN_600, GOOGLE_GREEN_700, GOOGLE_GREEN_800, GOOGLE_GREEN_900,
    GOOGLE_GREY_050, GOOGLE_GREY_100, GOOGLE_GREY_200, GOOGLE_GREY_300, GOOGLE_GREY_400,
    GOOGLE_GREY_500, GOOGLE_GREY_600, GOOGLE_GREY_700, GOOGLE_GREY_800, GOOGLE_GREY_900,
    GOOGLE_MAGENTA_050, GOOGLE_MAGENTA_100, GOOGLE_MAGENTA_200, GOOGLE_MAGENTA_300,
    GOOGLE_MAGENTA_400, GOOGLE_MAGENTA_500, GOOGLE_MAGENTA_600, GOOGLE_MAGENTA_700,
    GOOGLE_MAGENTA_800, GOOGLE_MAGENTA_900, GOOGLE_ORANGE_050, GOOGLE_ORANGE_100,
    GOOGLE_ORANGE_200, GOOGLE_ORANGE_300, GOOGLE_ORANGE_400, GOOGLE_ORANGE_500, GOOGLE_ORANGE_600,
    GOOGLE_ORANGE_700, GOOGLE_ORANGE_800, GOOGLE_ORANGE_900, GOOGLE_PINK_050, GOOGLE_PINK_100,
    GOOGLE_PINK_200, GOOGLE_PINK_300, GOOGLE_PINK_400, GOOGLE_PINK_500, GOOGLE_PINK_600,
    GOOGLE_PINK_700, GOOGLE_PINK_800, GOOGLE_PINK_900, GOOGLE_PURPLE_050, GOOGLE_PURPLE_100,
    GOOGLE_PURPLE_200, GOOGLE_PURPLE_300, GOOGLE_PURPLE_400, GOOGLE_PURPLE_500, GOOGLE_PURPLE_600,
    GOOGLE_PURPLE_700, GOOGLE_PURPLE_800, GOOGLE_PURPLE_900, GOOGLE_RED_050, GOOGLE_RED_100,
    GOOGLE_RED_200, GOOGLE_RED_300, GOOGLE_RED_400, GOOGLE_RED_500, GOOGLE_RED_600, GOOGLE_RED_700,
    GOOGLE_RED_800, GOOGLE_RED_900, GOOGLE_YELLOW_050, GOOGLE_YELLOW_100, GOOGLE_YELLOW_200,
    GOOGLE_YELLOW_300, GOOGLE_YELLOW_400, GOOGLE_YELLOW_500, GOOGLE_YELLOW_600, GOOGLE_YELLOW_700,
    GOOGLE_YELLOW_800, GOOGLE_YELLOW_900,
};

/// `SK_AlphaTRANSPARENT` and `SK_AlphaOPAQUE`. These are Skia's `SkColor.h`
/// values, which are not in the source tree.
const SK_ALPHA_TRANSPARENT: u8 = 0;
const SK_ALPHA_OPAQUE: u8 = 255;

/// The maximum contrast that can be achieved (i.e. white against black).
pub const MAXIMUM_POSSIBLE_CONTRAST: f32 = 21.0;

/// The minimum contrast between text and background that is still readable.
/// This value is taken from w3c accessibility guidelines.
pub const MINIMUM_READABLE_CONTRAST_RATIO: f32 = 4.5;

/// The minimum contrast between button glyphs, focus indicators, large text, or
/// other "have to see it but perhaps don't have to read fine detail" cases and
/// background.
pub const MINIMUM_VISIBLE_CONTRAST_RATIO: f32 = 3.0;

/// The luminance of white.
const WHITE_LUMINANCE: f32 = 1.0;

/// The default luminance midpoint. It is the value where white and the darkest
/// colour (`GOOGLE_GREY_900`) contrast equally.
const DEFAULT_LUMINANCE_MIDPOINT: f32 = 0.211_692_04;

/// `color_utils::HSL`: an HSL colour, with each component in [0, 1] except where
/// a shift uses -1 for "no change".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

/// `color_utils::BlendResult`: the blend alpha and the resulting colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlendResult {
    pub alpha: u8,
    pub color: Color,
}

thread_local! {
    /// `g_darkest_color`: the darkest reference colour.
    static DARKEST_COLOR: Cell<Color> = const { Cell::new(GOOGLE_GREY_900) };
    /// `g_luminance_midpoint`: the luminance where white and the darkest colour
    /// contrast equally.
    static LUMINANCE_MIDPOINT: Cell<f32> = const { Cell::new(DEFAULT_LUMINANCE_MIDPOINT) };
}

/// `base::ClampRound<uint8_t>` of a float: rounds half away from zero, and
/// saturates. NaN becomes 0.
fn clamp_round_u8(value: f32) -> u8 {
    value.round() as u8
}

/// `base::ClampRound<int>` of a float.
fn clamp_round_i32(value: f32) -> i32 {
    value.round() as i32
}

/// `SkColor4f::FromColor`: each channel is scaled by `1/255`.
fn color4f_from_color(color: Color) -> Color4f {
    let scale = 1.0f32 / 255.0f32;
    Color4f {
        r: color_get_r(color) as f32 * scale,
        g: color_get_g(color) as f32 * scale,
        b: color_get_b(color) as f32 * scale,
        a: color_get_a(color) as f32 * scale,
    }
}

/// `std::partition_point` over the indices `0..len`: the first index where
/// `pred` is false, for a predicate that is true on a prefix. This is the
/// binary search behind `std::ranges::lower_bound` and `upper_bound`.
fn partition_point_by(len: usize, mut pred: impl FnMut(usize) -> bool) -> usize {
    let mut low = 0;
    let mut high = len;
    while low < high {
        let mid = low + (high - low) / 2;
        if pred(mid) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    low
}

/// `calcHue`: one channel of `SkColor` from the HSL helpers.
fn calc_hue(temp1: f32, temp2: f32, hue: f32) -> i32 {
    let mut hue = hue;
    if hue < 0.0 {
        hue += 1.0;
    } else if hue > 1.0 {
        hue -= 1.0;
    }

    let mut result = temp1;
    if hue * 6.0 < 1.0 {
        result = temp1 + (temp2 - temp1) * hue * 6.0;
    } else if hue * 2.0 < 1.0 {
        result = temp2;
    } else if hue * 3.0 < 2.0 {
        result = temp1 + (temp2 - temp1) * (2.0 / 3.0 - hue) * 6.0;
    }

    clamp_round_i32(result * 255.0)
}

/// `Linearize`: sRGB component to linear light. Assumes sRGB.
fn linearize(component: f32) -> f32 {
    // The W3C link in the header uses 0.03928 here. See
    // https://en.wikipedia.org/wiki/SRGB#Theory_of_the_transformation for
    // discussion of why we use this value rather than that one.
    if component <= 0.04045 {
        component / 12.92
    } else {
        ((component + 0.055) / 1.055).powf(2.4)
    }
}

/// The number of colours in each palette: white, eleven shades, and grey 900 as
/// the last entry for the palettes that end at grey 900.
const NUM_GOOGLE_COLORS: usize = 12;
const _: () = assert!(NUM_GOOGLE_COLORS > 0);

const GREY: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_GREY_050,
    GOOGLE_GREY_100,
    GOOGLE_GREY_200,
    GOOGLE_GREY_300,
    GOOGLE_GREY_400,
    GOOGLE_GREY_500,
    GOOGLE_GREY_600,
    GOOGLE_GREY_700,
    GOOGLE_GREY_800,
    GOOGLE_GREY_900,
    GOOGLE_GREY_900,
];

const RED: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_RED_050,
    GOOGLE_RED_100,
    GOOGLE_RED_200,
    GOOGLE_RED_300,
    GOOGLE_RED_400,
    GOOGLE_RED_500,
    GOOGLE_RED_600,
    GOOGLE_RED_700,
    GOOGLE_RED_800,
    GOOGLE_RED_900,
    GOOGLE_GREY_900,
];

const ORANGE: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_ORANGE_050,
    GOOGLE_ORANGE_100,
    GOOGLE_ORANGE_200,
    GOOGLE_ORANGE_300,
    GOOGLE_ORANGE_400,
    GOOGLE_ORANGE_500,
    GOOGLE_ORANGE_600,
    GOOGLE_ORANGE_700,
    GOOGLE_ORANGE_800,
    GOOGLE_ORANGE_900,
    GOOGLE_GREY_900,
];

const YELLOW: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_YELLOW_050,
    GOOGLE_YELLOW_100,
    GOOGLE_YELLOW_200,
    GOOGLE_YELLOW_300,
    GOOGLE_YELLOW_400,
    GOOGLE_YELLOW_500,
    GOOGLE_YELLOW_600,
    GOOGLE_YELLOW_700,
    GOOGLE_YELLOW_800,
    GOOGLE_YELLOW_900,
    GOOGLE_GREY_900,
];

const GREEN: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_GREEN_050,
    GOOGLE_GREEN_100,
    GOOGLE_GREEN_200,
    GOOGLE_GREEN_300,
    GOOGLE_GREEN_400,
    GOOGLE_GREEN_500,
    GOOGLE_GREEN_600,
    GOOGLE_GREEN_700,
    GOOGLE_GREEN_800,
    GOOGLE_GREEN_900,
    GOOGLE_GREY_900,
];

const CYAN: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_CYAN_050,
    GOOGLE_CYAN_100,
    GOOGLE_CYAN_200,
    GOOGLE_CYAN_300,
    GOOGLE_CYAN_400,
    GOOGLE_CYAN_500,
    GOOGLE_CYAN_600,
    GOOGLE_CYAN_700,
    GOOGLE_CYAN_800,
    GOOGLE_CYAN_900,
    GOOGLE_GREY_900,
];

const BLUE: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_BLUE_050,
    GOOGLE_BLUE_100,
    GOOGLE_BLUE_200,
    GOOGLE_BLUE_300,
    GOOGLE_BLUE_400,
    GOOGLE_BLUE_500,
    GOOGLE_BLUE_600,
    GOOGLE_BLUE_700,
    GOOGLE_BLUE_800,
    GOOGLE_BLUE_900,
    GOOGLE_GREY_900,
];

const PURPLE: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_PURPLE_050,
    GOOGLE_PURPLE_100,
    GOOGLE_PURPLE_200,
    GOOGLE_PURPLE_300,
    GOOGLE_PURPLE_400,
    GOOGLE_PURPLE_500,
    GOOGLE_PURPLE_600,
    GOOGLE_PURPLE_700,
    GOOGLE_PURPLE_800,
    GOOGLE_PURPLE_900,
    GOOGLE_GREY_900,
];

const MAGENTA: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_MAGENTA_050,
    GOOGLE_MAGENTA_100,
    GOOGLE_MAGENTA_200,
    GOOGLE_MAGENTA_300,
    GOOGLE_MAGENTA_400,
    GOOGLE_MAGENTA_500,
    GOOGLE_MAGENTA_600,
    GOOGLE_MAGENTA_700,
    GOOGLE_MAGENTA_800,
    GOOGLE_MAGENTA_900,
    GOOGLE_GREY_900,
];

const PINK: [Color; NUM_GOOGLE_COLORS] = [
    COLOR_WHITE,
    GOOGLE_PINK_050,
    GOOGLE_PINK_100,
    GOOGLE_PINK_200,
    GOOGLE_PINK_300,
    GOOGLE_PINK_400,
    GOOGLE_PINK_500,
    GOOGLE_PINK_600,
    GOOGLE_PINK_700,
    GOOGLE_PINK_800,
    GOOGLE_PINK_900,
    GOOGLE_GREY_900,
];

/// `GetRelativeLuminance4f`: the weighted sum of the linearized RGB components,
/// normalized to 0..1, per BT.709. See <http://www.w3.org/TR/WCAG20/#relativeluminancedef>.
pub fn get_relative_luminance_4f(color: Color4f) -> f32 {
    (0.2126 * linearize(color.r)) + (0.7152 * linearize(color.g)) + (0.0722 * linearize(color.b))
}

/// `GetRelativeLuminance`.
pub fn get_relative_luminance(color: Color) -> f32 {
    get_relative_luminance_4f(color4f_from_color(color))
}

/// `GetContrastRatio(float luminance_a, float luminance_b)`: the contrast ratio
/// of two relative luminances.
pub fn get_contrast_ratio_from_luminances(luminance_a: f32, luminance_b: f32) -> f32 {
    debug_assert!(luminance_a >= 0.0);
    debug_assert!(luminance_b >= 0.0);
    let luminance_a = luminance_a + 0.05;
    let luminance_b = luminance_b + 0.05;
    if luminance_a > luminance_b {
        luminance_a / luminance_b
    } else {
        luminance_b / luminance_a
    }
}

/// `GetContrastRatio(SkColor4f, SkColor4f)`.
pub fn get_contrast_ratio_4f(color_a: Color4f, color_b: Color4f) -> f32 {
    get_contrast_ratio_from_luminances(
        get_relative_luminance_4f(color_a),
        get_relative_luminance_4f(color_b),
    )
}

/// `GetContrastRatio(SkColor, SkColor)`.
pub fn get_contrast_ratio(color_a: Color, color_b: Color) -> f32 {
    get_contrast_ratio_from_luminances(
        get_relative_luminance(color_a),
        get_relative_luminance(color_b),
    )
}

/// `GetLuma`: the weighted sum of the gamma-compressed R'G'B' components, per
/// BT.601, a.k.a. the Y' in Y'UV. See <https://en.wikipedia.org/wiki/Luma_(video)>.
pub fn get_luma(color: Color) -> u8 {
    clamp_round_u8(
        0.299 * color_get_r(color) as f32
            + 0.587 * color_get_g(color) as f32
            + 0.114 * color_get_b(color) as f32,
    )
}

/// `SkColorToHSL`: converts an sRGB colour to HSL.
pub fn sk_color_to_hsl(c: Color) -> Hsl {
    let r_byte = color_get_r(c);
    let g_byte = color_get_g(c);
    let b_byte = color_get_b(c);
    let r = r_byte as f32 / 255.0;
    let g = g_byte as f32 / 255.0;
    let b = b_byte as f32 / 255.0;
    let vmin = r.min(g).min(b);
    let vmax = r.max(g).max(b);
    let delta = vmax - vmin;
    let l = (vmin + vmax) / 2.0;
    let mut hsl = Hsl {
        h: 0.0,
        s: 0.0,
        l: f64::from(l),
    };
    if r_byte == g_byte && r_byte == b_byte {
        hsl.h = 0.0;
        hsl.s = 0.0;
    } else {
        let dr = (((vmax - r) / 6.0) + (delta / 2.0)) / delta;
        let dg = (((vmax - g) / 6.0) + (delta / 2.0)) / delta;
        let db = (((vmax - b) / 6.0) + (delta / 2.0)) / delta;

        // The C++ compares with the maximum value, since comparing vmax with r, g
        // or b can overflow registers.
        let mut h = if r >= g && r >= b {
            f64::from(db - dg)
        } else if g >= r && g >= b {
            f64::from((1.0f32 / 3.0f32) + dr - db)
        } else {
            // b >= r && b >= g
            f64::from((2.0f32 / 3.0f32) + dg - dr)
        };

        if h < 0.0 {
            h += 1.0;
        } else if h > 1.0 {
            h -= 1.0;
        }
        hsl.h = h;

        let denominator = if l < 0.5 {
            vmax + vmin
        } else {
            2.0 - vmax - vmin
        };
        hsl.s = f64::from(delta / denominator);
    }
    hsl
}

/// `HSLToSkColor`: converts HSL to an sRGB colour with the given alpha.
pub fn hsl_to_sk_color(hsl: Hsl, alpha: u8) -> Color {
    let hue = hsl.h as f32;
    let saturation = hsl.s as f32;
    let lightness = hsl.l as f32;

    // If there's no colour, the hue does not matter and the result depends only
    // on the brightness.
    if saturation == 0.0 {
        let light = clamp_round_u8(lightness * 255.0);
        return color_set_argb(alpha, light, light, light);
    }

    let temp2 = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - (lightness * saturation)
    };
    let temp1 = 2.0 * lightness - temp2;
    color_set_argb(
        alpha,
        calc_hue(temp1, temp2, hue + 1.0f32 / 3.0f32) as u8,
        calc_hue(temp1, temp2, hue) as u8,
        calc_hue(temp1, temp2, hue - 1.0f32 / 3.0f32) as u8,
    )
}

/// `IsWithinHSLRange`: whether `hsl` falls within the bounds for each component.
/// All components of `hsl` are in [0, 1]. A negative component of either bound is
/// ignored.
///
/// For hue, the lower bound is in [0, 1] and the upper bound is in
/// [lower bound, lower bound + 1]. For saturation and lightness, the bounds are in
/// [0, 1] with the lower bound less than or equal to the upper bound.
pub fn is_within_hsl_range(hsl: &Hsl, lower_bound: &Hsl, upper_bound: &Hsl) -> bool {
    debug_assert!(hsl.h >= 0.0 && hsl.h <= 1.0, "{}", hsl.h);
    debug_assert!(hsl.s >= 0.0 && hsl.s <= 1.0, "{}", hsl.s);
    debug_assert!(hsl.l >= 0.0 && hsl.l <= 1.0, "{}", hsl.l);
    debug_assert!(
        lower_bound.h < 0.0
            || upper_bound.h < 0.0
            || (lower_bound.h <= 1.0 && upper_bound.h <= lower_bound.h + 1.0),
        "lower_bound.h: {}, upper_bound.h: {}",
        lower_bound.h,
        upper_bound.h
    );
    debug_assert!(
        lower_bound.s < 0.0
            || upper_bound.s < 0.0
            || (lower_bound.s <= upper_bound.s && upper_bound.s <= 1.0),
        "lower_bound.s: {}, upper_bound.s: {}",
        lower_bound.s,
        upper_bound.s
    );
    debug_assert!(
        lower_bound.l < 0.0
            || upper_bound.l < 0.0
            || (lower_bound.l <= upper_bound.l && upper_bound.l <= 1.0),
        "lower_bound.l: {}, upper_bound.l: {}",
        lower_bound.l,
        upper_bound.l
    );

    // If the upper hue is > 1, the given hue bounds wrap around at 1.
    let matches_hue = if upper_bound.h > 1.0 {
        hsl.h >= lower_bound.h || hsl.h <= upper_bound.h - 1.0
    } else {
        hsl.h >= lower_bound.h && hsl.h <= upper_bound.h
    };
    (upper_bound.h < 0.0 || lower_bound.h < 0.0 || matches_hue)
        && (upper_bound.s < 0.0
            || lower_bound.s < 0.0
            || (hsl.s >= lower_bound.s && hsl.s <= upper_bound.s))
        && (upper_bound.l < 0.0
            || lower_bound.l < 0.0
            || (hsl.l >= lower_bound.l && hsl.l <= upper_bound.l))
}

/// `MakeHSLShiftValid`: sets each component that is outside [0, 1] to -1, which
/// means "no change".
pub fn make_hsl_shift_valid(hsl: &mut Hsl) {
    if hsl.h < 0.0 || hsl.h > 1.0 {
        hsl.h = -1.0;
    }
    if hsl.s < 0.0 || hsl.s > 1.0 {
        hsl.s = -1.0;
    }
    if hsl.l < 0.0 || hsl.l > 1.0 {
        hsl.l = -1.0;
    }
}

/// `IsHSLShiftMeaningful`: whether passing `hsl` to `hsl_shift` has any effect.
/// Assumes `hsl` is a valid shift, as made by `make_hsl_shift_valid`.
pub fn is_hsl_shift_meaningful(hsl: &Hsl) -> bool {
    // -1 in any channel has no effect, and 0.5 has no effect for S/L. A shift with
    // an effective value in ANY channel is meaningful.
    hsl.h != -1.0 || (hsl.s != -1.0 && hsl.s != 0.5) || (hsl.l != -1.0 && hsl.l != 0.5)
}

/// `HSLShift`: HSL-shifts a colour. The shift values are in [0, 1], with -1 for
/// "no change":
///
/// - `h` (hue): the absolute hue value. 0 and 1 map to 0 and 360 on the hue wheel.
/// - `s` (saturation): 0 removes all colour, 0.5 leaves it unchanged, 1 fully
///   saturates it.
/// - `l` (lightness): 0 makes all pixels black, 0.5 leaves them unchanged, 1 makes
///   them white.
pub fn hsl_shift(color: Color, shift: &Hsl) -> Color {
    let alpha = color_get_a(color);
    let mut color = color;

    if shift.h >= 0.0 || shift.s >= 0.0 {
        let mut hsl = sk_color_to_hsl(color);

        // Replace the hue with the tint's hue.
        if shift.h >= 0.0 {
            hsl.h = shift.h;
        }

        // Change the saturation.
        if shift.s >= 0.0 {
            if shift.s <= 0.5 {
                hsl.s *= shift.s * 2.0;
            } else {
                hsl.s += (1.0 - hsl.s) * ((shift.s - 0.5) * 2.0);
            }
        }

        color = hsl_to_sk_color(hsl, alpha);
    }

    if shift.l < 0.0 {
        return color;
    }

    // Lightness shifts in the style of popular image editors are not represented
    // in HSL. The L value does have some effect on saturation. The arithmetic is
    // in double, and the result is rounded to float, as in the C++.
    let mut r = color_get_r(color) as f32;
    let mut g = color_get_g(color) as f32;
    let mut b = color_get_b(color) as f32;
    if shift.l <= 0.5 {
        r = (f64::from(r) * (shift.l * 2.0)) as f32;
        g = (f64::from(g) * (shift.l * 2.0)) as f32;
        b = (f64::from(b) * (shift.l * 2.0)) as f32;
    } else {
        let scale = (shift.l - 0.5) * 2.0;
        r = (f64::from(r) + f64::from(255.0f32 - r) * scale) as f32;
        g = (f64::from(g) + f64::from(255.0f32 - g) * scale) as f32;
        b = (f64::from(b) + f64::from(255.0f32 - b) * scale) as f32;
    }
    color_set_argb(
        alpha,
        clamp_round_u8(r),
        clamp_round_u8(g),
        clamp_round_u8(b),
    )
}

/// `AlphaBlend(SkColor, SkColor, SkAlpha)`.
pub fn alpha_blend(foreground: Color, background: Color, alpha: u8) -> Color {
    alpha_blend_float(foreground, background, alpha as f32 / 255.0)
}

/// `AlphaBlend(SkColor, SkColor, float)`: a blend with alpha in [0, 1]. The
/// returned colour may be partially transparent.
pub fn alpha_blend_float(foreground: Color, background: Color, alpha: f32) -> Color {
    debug_assert!(alpha >= 0.0);
    debug_assert!(alpha <= 1.0);

    if alpha == 0.0 {
        return background;
    }
    if alpha == 1.0 {
        return foreground;
    }

    let f_alpha = color_get_a(foreground) as i32;
    let b_alpha = color_get_a(background) as i32;

    let normalizer = f_alpha as f32 * alpha + b_alpha as f32 * (1.0 - alpha);
    if normalizer == 0.0 {
        return COLOR_TRANSPARENT;
    }

    let f_weight = f_alpha as f32 * alpha / normalizer;
    let b_weight = b_alpha as f32 * (1.0 - alpha) / normalizer;

    let r = color_get_r(foreground) as f32 * f_weight + color_get_r(background) as f32 * b_weight;
    let g = color_get_g(foreground) as f32 * f_weight + color_get_g(background) as f32 * b_weight;
    let b = color_get_b(foreground) as f32 * f_weight + color_get_b(background) as f32 * b_weight;

    color_set_argb(
        clamp_round_u8(normalizer),
        clamp_round_u8(r),
        clamp_round_u8(g),
        clamp_round_u8(b),
    )
}

/// `GetResultingPaintColor`: the colour that results from painting `foreground`
/// on top of `background`.
pub fn get_resulting_paint_color(foreground: Color, background: Color) -> Color {
    alpha_blend(
        color_set_a(foreground, SK_ALPHA_OPAQUE),
        background,
        color_get_a(foreground),
    )
}

/// `IsDark`: whether `color` contrasts more with white than with the darkest
/// colour.
pub fn is_dark(color: Color) -> bool {
    get_relative_luminance(color) < LUMINANCE_MIDPOINT.with(Cell::get)
}

/// `GetColorWithMaxContrast`: white or the darkest colour, whichever contrasts
/// more with `color`.
pub fn get_color_with_max_contrast(color: Color) -> Color {
    if is_dark(color) {
        COLOR_WHITE
    } else {
        DARKEST_COLOR.with(Cell::get)
    }
}

/// `GetEndpointColorWithMinContrast`: white or the darkest colour, whichever
/// contrasts less with `color`.
pub fn get_endpoint_color_with_min_contrast(color: Color) -> Color {
    if is_dark(color) {
        DARKEST_COLOR.with(Cell::get)
    } else {
        COLOR_WHITE
    }
}

/// `BlendTowardMaxContrast`: blends `color` towards the colour with the most
/// contrast by `alpha`. The alpha of the original colour is kept.
pub fn blend_toward_max_contrast(color: Color, alpha: u8) -> Color {
    let original_alpha = color_get_a(color);
    let blended_color = alpha_blend(
        get_color_with_max_contrast(color),
        color_set_a(color, SK_ALPHA_OPAQUE),
        alpha,
    );
    color_set_a(blended_color, original_alpha)
}

/// `PickContrastingColor`: whichever of `foreground1` or `foreground2` contrasts
/// more with `background`.
pub fn pick_contrasting_color(foreground1: Color, foreground2: Color, background: Color) -> Color {
    let background_luminance = get_relative_luminance(background);
    if get_contrast_ratio_from_luminances(get_relative_luminance(foreground1), background_luminance)
        >= get_contrast_ratio_from_luminances(
            get_relative_luminance(foreground2),
            background_luminance,
        )
    {
        foreground1
    } else {
        foreground2
    }
}

/// `BlendForMinContrast`: blends `default_foreground` towards either
/// `high_contrast_foreground` (if given) or the colour with the most contrast
/// with `background`, until the contrast against `background` is at least
/// `contrast_ratio`, or the blend can go no further. Returns the blended colour
/// and the alpha used. If `default_foreground` already has enough contrast, the
/// alpha is 0 and the colour is `default_foreground`.
///
/// # Panics
///
/// Debug builds panic if `background` is not opaque, as the C++ `DCHECK_EQ` does.
pub fn blend_for_min_contrast(
    default_foreground: Color,
    background: Color,
    high_contrast_foreground: Option<Color>,
    contrast_ratio: f32,
) -> BlendResult {
    debug_assert_eq!(color_get_a(background), SK_ALPHA_OPAQUE);
    let default_foreground = get_resulting_paint_color(default_foreground, background);
    if get_contrast_ratio(default_foreground, background) >= contrast_ratio {
        return BlendResult {
            alpha: SK_ALPHA_TRANSPARENT,
            color: default_foreground,
        };
    }
    let target_foreground = get_resulting_paint_color(
        high_contrast_foreground.unwrap_or(get_color_with_max_contrast(background)),
        background,
    );

    let background_luminance = get_relative_luminance(background);

    let mut best_alpha = SK_ALPHA_OPAQUE;
    let mut best_color = target_foreground;
    // Use int for the inclusive lower bound and the exclusive upper bound, and
    // convert to SkAlpha at the end, which reduces casts.
    let mut low: i32 = SK_ALPHA_TRANSPARENT as i32;
    let mut high: i32 = SK_ALPHA_OPAQUE as i32 + 1;
    while low < high {
        // std::midpoint of two non-negative ints rounds down.
        let alpha = ((low + high) / 2) as u8;
        let color = alpha_blend(target_foreground, default_foreground, alpha);
        let luminance = get_relative_luminance(color);
        let contrast = get_contrast_ratio_from_luminances(luminance, background_luminance);
        if contrast >= contrast_ratio {
            best_alpha = alpha;
            best_color = color;
            high = alpha as i32;
        } else {
            low = alpha as i32 + 1;
        }
    }
    BlendResult {
        alpha: best_alpha,
        color: best_color,
    }
}

/// `InvertColor`: inverts the RGB channels and keeps the alpha.
pub fn invert_color(color: Color) -> Color {
    color_set_argb(
        color_get_a(color),
        255 - color_get_r(color),
        255 - color_get_g(color),
        255 - color_get_b(color),
    )
}

/// `DeriveDefaultIconColor`: derives a colour for icons on a UI surface from the
/// text colour on the same surface. The alpha, 0x4c, gives a colour close to
/// `GOOGLE_GREY_700` from `GOOGLE_GREY_900`.
pub fn derive_default_icon_color(text_color: Color) -> Color {
    blend_toward_max_contrast(text_color, 0x4c)
}

/// `SkColorToRgbString`: `"r,g,b"`, for example `"255,0,255"`.
pub fn sk_color_to_rgb_string(color: Color) -> String {
    format!(
        "{},{},{}",
        color_get_r(color),
        color_get_g(color),
        color_get_b(color)
    )
}

/// `SkColor4fToRgbString`: `"rgba(r, g, b"`, as written by the C++ `%f` format.
/// The string has no closing parenthesis, as in the C++.
pub fn sk_color4f_to_rgb_string(color: Color4f) -> String {
    format!(
        "rgba({}, {}, {}",
        printf_f(color.r),
        printf_f(color.g),
        printf_f(color.b)
    )
}

/// `SkColorToRgbaString`: `"rgba(r,g,b,a)"`, for example `"rgba(255,0,255,0.5)"`.
/// The alpha is written as the shortest decimal for `alpha / 255`, as
/// `base::NumberToString` does.
pub fn sk_color_to_rgba_string(color: Color) -> String {
    format!(
        "rgba({},{})",
        sk_color_to_rgb_string(color),
        color_get_a(color) as f64 / 255.0
    )
}

/// `SkColor4fToRgbaString`: `"rgba(r, g, b, a"`, as written by the C++ `%f` format.
/// The string has no closing parenthesis, as in the C++.
pub fn sk_color4f_to_rgba_string(color: Color4f) -> String {
    format!(
        "rgba({}, {}, {}, {}",
        printf_f(color.r),
        printf_f(color.g),
        printf_f(color.b),
        printf_f(color.a)
    )
}

/// `printf("%f")` of a float: six decimals, and `nan` or `inf` for the special
/// values.
fn printf_f(value: f32) -> String {
    if value.is_nan() {
        if value.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        }
    } else if value.is_infinite() {
        if value > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        }
    } else {
        format!("{value:.6}")
    }
}

/// `SetDarkestColorForTesting`: sets the darkest available colour, and returns the
/// previous one. Thread-local, as the state is per thread in this port.
pub fn set_darkest_color_for_testing(color: Color) -> Color {
    let previous_darkest_color = DARKEST_COLOR.with(|darkest| darkest.replace(color));

    let dark_luminance = get_relative_luminance(color);
    // The midpoint is the luminance where GetContrastRatio(dark_luminance, m)
    // equals GetContrastRatio(white, m).
    let midpoint = ((dark_luminance + 0.05) * (WHITE_LUMINANCE + 0.05)).sqrt() - 0.05;
    LUMINANCE_MIDPOINT.with(|cell| cell.set(midpoint));

    previous_darkest_color
}

/// `GetLuminancesForTesting`: the luminances of the darkest colour, the midpoint,
/// and white.
pub fn get_luminances_for_testing() -> (f32, f32, f32) {
    (
        get_relative_luminance(DARKEST_COLOR.with(Cell::get)),
        LUMINANCE_MIDPOINT.with(Cell::get),
        WHITE_LUMINANCE,
    )
}

/// The `PickGoogleColor` of the anonymous namespace: picks a colour from one
/// palette, with the constraints of `pick_google_color`. Returns a palette entry.
fn pick_google_color_from_palette(
    colors: &[Color; NUM_GOOGLE_COLORS],
    color: Color,
    background_color_a: Color,
    background_color_b: Color,
    min_contrast: f32,
    max_contrast_with_nearer: f32,
) -> Color {
    // Sanity checks.
    debug_assert!(min_contrast >= 0.0);
    debug_assert!(min_contrast <= max_contrast_with_nearer);

    // First set up `lum_colors`, the corresponding relative luminances of `colors`.
    let mut lum_colors = [0.0f32; NUM_GOOGLE_COLORS];
    for (lum, palette_color) in lum_colors.iter_mut().zip(colors.iter()) {
        *lum = get_relative_luminance(*palette_color);
    }
    let count = NUM_GOOGLE_COLORS;

    // Returns the index of the least-contrasting luminance in `lum_colors` to
    // `lum`. The luminances are sorted in decreasing order.
    let find_nearest_lum_idx = |lum: f32| -> usize {
        // Find the first luminance (since they are sorted decreasing) <= `lum`.
        let mut idx = partition_point_by(count, |i| lum_colors[i] > lum);
        // If applicable, check against the next greater luminance for whichever is
        // lower-contrast.
        if idx >= count
            || (idx > 0
                && get_contrast_ratio_from_luminances(lum, lum_colors[idx])
                    > get_contrast_ratio_from_luminances(lum_colors[idx - 1], lum))
        {
            idx -= 1;
        }
        idx
    };

    // Compute `src_idx`, the element in `lum_colors` which is closest to `color`.
    let mut src_idx = find_nearest_lum_idx(get_relative_luminance(color));

    // Compute the background luminances.
    let one_bg = background_color_a == background_color_b;
    let lum_a = get_relative_luminance(background_color_a);
    let lum_b = if one_bg {
        lum_a
    } else {
        get_relative_luminance(background_color_b)
    };

    // Compute `lum_mid`, the luminance between `lum_a` and `lum_b` that contrasts
    // equally with both.
    let lum_mid = if one_bg {
        lum_a
    } else {
        ((lum_a + 0.05) * (lum_b + 0.05)).sqrt() - 0.05
    };

    // Returns the luminance of whichever background contrasts less with some
    // given luminance (the "nearer background").
    let bg_lum_near_lum = |lum: f32| -> f32 {
        if (lum_a > lum_b) == (lum > lum_mid) {
            lum_a
        } else {
            lum_b
        }
    };

    // Compute the contrast of `src_idx` against the nearer background.
    let nearer_bg_lum = bg_lum_near_lum(lum_colors[src_idx]);
    let src_contrast_with_near =
        get_contrast_ratio_from_luminances(lum_colors[src_idx], nearer_bg_lum);

    // Compute `res_idx`, the desired result element in `lum_colors`. Start with
    // `src_idx`, then adjust depending on the contrast against the nearer
    // background.
    let mut res_idx = src_idx;
    if src_contrast_with_near < min_contrast {
        // Need to increase contrast. This is done by iterating through `lum_colors`
        // towards a target element with sufficient contrast. The potential targets
        // are the two endpoints and (if there are two backgrounds) the element
        // nearest `lum_mid`.
        let mut targets: Vec<usize> = vec![0, count - 1];
        let src_darker_than_bg_a = lum_colors[src_idx] < lum_a;
        if one_bg {
            // To avoid inverting the relationship between source and background,
            // prefer the endpoint on the "same side" as the source, then the other.
            if src_darker_than_bg_a {
                targets.swap(0, 1);
            }
        } else if src_darker_than_bg_a == (lum_colors[src_idx] < lum_b) {
            // The source is either lighter or darker than both backgrounds, so prefer
            // the endpoint on the "same side", then the midpoint, then the other
            // endpoint.
            if src_darker_than_bg_a {
                targets.swap(0, 1);
            }
            targets.insert(1, find_nearest_lum_idx(lum_mid));
        } else {
            // The source is between the two backgrounds, so prefer the midpoint,
            // then the endpoint on the "same side" of the midpoint as the source,
            // then the other endpoint.
            if lum_colors[src_idx] < lum_mid {
                targets.swap(0, 1);
            }
            targets.insert(0, find_nearest_lum_idx(lum_mid));
        }

        // Set `targ_idx` to the first target in the priority list that has at least
        // `min_contrast` against the nearer background. If none of the targets meet
        // the contrast threshold, use the one with the best contrast.
        let proj = |lum: f32| get_contrast_ratio_from_luminances(lum, bg_lum_near_lum(lum));
        let mut targ_idx = targets[0];
        let mut best_contrast = 0.0f32;
        for &elem in &targets {
            let contrast = proj(lum_colors[elem]);
            if contrast > best_contrast {
                targ_idx = elem;
                best_contrast = contrast;
                if best_contrast >= min_contrast {
                    break;
                }
            }
        }

        if best_contrast < min_contrast {
            // Could not meet the threshold, so `targ_idx` is the best possible result.
            res_idx = targ_idx;
        } else {
            // `targ_idx` has sufficient contrast. Since `src_idx` is already known to
            // have insufficient contrast, move it one step towards `targ_idx`.
            src_idx = if targ_idx < src_idx {
                src_idx - 1
            } else {
                src_idx + 1
            };

            // Now keep moving towards `targ_idx` until contrast is sufficient.
            res_idx =
                first_across_threshold(&lum_colors, src_idx, targ_idx, min_contrast, true, &proj);
        }
    } else if src_contrast_with_near > max_contrast_with_nearer {
        // Need to reduce contrast if possible by moving toward the nearer background.
        // Compute `targ_idx`, the element in `lum_colors` whose luminance is closest
        // to the nearer background while staying on the "same side" as `src_idx`.
        // This intentionally allows `targ_idx` to match the nearer background's
        // luminance exactly, in case `min_contrast == 0`.
        let targ_idx0 = if lum_colors[src_idx] > nearer_bg_lum {
            // std::ranges::upper_bound over [src_idx, end) with `greater`: the first
            // element that is less than `nearer_bg_lum`. Element 0 of the range is
            // greater than `nearer_bg_lum`, so the result is at least 1.
            let offset = partition_point_by(count - src_idx, |k| {
                !matches!(
                    nearer_bg_lum.partial_cmp(&lum_colors[src_idx + k]),
                    Some(std::cmp::Ordering::Greater)
                )
            });
            src_idx + offset - 1
        } else {
            // std::ranges::lower_bound over [0, src_idx) with `greater`: the first
            // element that is not greater than `nearer_bg_lum`.
            partition_point_by(src_idx, |k| lum_colors[k] > nearer_bg_lum)
        };

        // Ensure `targ_idx` reaches `min_contrast` against the nearer background by
        // moving toward `src_idx`.
        let proj = |lum: f32| get_contrast_ratio_from_luminances(lum, nearer_bg_lum);
        let targ_idx =
            first_across_threshold(&lum_colors, targ_idx0, src_idx, min_contrast, true, &proj);

        // Now move `res_idx` towards `targ_idx` until contrast is sufficiently low.
        res_idx = first_across_threshold(
            &lum_colors,
            src_idx,
            targ_idx,
            max_contrast_with_nearer,
            false,
            &proj,
        );
    }

    // Convert `res_idx` back to a colour.
    colors[res_idx]
}

/// Returns the first element E, moving from `begin` towards `end` (inclusive of
/// `begin`, exclusive of `end`), that does not satisfy `proj(E) < threshold` when
/// `less` is true, or `proj(E) > threshold` when it is false. This is a
/// direction-agnostic `lower_bound`. If no element qualifies, `end` is returned.
fn first_across_threshold(
    lums: &[f32; NUM_GOOGLE_COLORS],
    begin: usize,
    end: usize,
    threshold: f32,
    less: bool,
    proj: &dyn Fn(f32) -> f32,
) -> usize {
    let pred = |value: f32| {
        if less {
            value < threshold
        } else {
            value > threshold
        }
    };
    if end >= begin {
        begin + partition_point_by(end - begin, |k| pred(proj(lums[begin + k])))
    } else {
        // The reversed range runs from `begin` down to `end + 1`.
        begin - partition_point_by(begin - end, |k| pred(proj(lums[begin - k])))
    }
}

/// `PickGoogleColorImpl`: chooses the palette for the hue of `color`, and calls
/// `pick_color` with it.
fn pick_google_color_impl(
    color: Color,
    pick_color: impl Fn(&[Color; NUM_GOOGLE_COLORS]) -> Color,
) -> Color {
    let hsl = sk_color_to_hsl(color);
    if hsl.s < 0.1 {
        // Low saturation, let this be a grey.
        return pick_color(&GREY);
    }

    // Map the hue to angles for readability.
    let color_angle = (hsl.h * 360.0) as f32;

    // Hues in the comments below are those of the corresponding GOOGLE_XXX_500
    // colour. Every cutoff is a halfway point between the two neighbouring hue
    // values.
    // RED: 4
    if color_angle < 15.0 {
        return pick_color(&RED);
    }
    // ORANGE: 26
    if color_angle < 35.0 {
        return pick_color(&ORANGE);
    }
    // YELLOW: 44
    if color_angle < 90.0 {
        return pick_color(&YELLOW);
    }
    // GREEN: 136
    if color_angle < 163.0 {
        return pick_color(&GREEN);
    }
    // CYAN: 189
    // In dark mode, the Mac system blue hue is right on the border between a
    // GOOGLE_CYAN and GOOGLE_BLUE colour, so the cutoff is tweaked to map it to a
    // GOOGLE_BLUE colour.
    if color_angle < 202.0 {
        return pick_color(&CYAN);
    }
    // BLUE: 217
    if color_angle < 245.0 {
        return pick_color(&BLUE);
    }
    // PURPLE: 272
    if color_angle < 284.0 {
        return pick_color(&PURPLE);
    }
    // MAGENTA: 295
    if color_angle < 311.0 {
        return pick_color(&MAGENTA);
    }
    // PINK: 326
    if color_angle < 345.0 {
        return pick_color(&PINK);
    }

    // The end of the hue wheel is red.
    pick_color(&RED)
}

/// `PickGoogleColor`: a Google colour with a similar hue to `color`, and a similar
/// contrast against `background_color`, subject to being at least `min_contrast`
/// and at most `max_contrast`. If `color` is not very saturated, grey is used.
///
/// Each of the following constraints takes precedence over the ones below it:
///
/// 1. Ensure `min_contrast`, if possible, lest the UI become unreadable. If there
///    are no sufficiently-contrasting colours of the desired hue, falls back to
///    white or grey 900.
/// 2. Avoid returning a lighter colour than the background if the input was
///    darker, and vice versa.
/// 3. Ensure `max_contrast`, if possible, lest some UI elements stick out too much.
/// 4. Adjust the relative luminance of the returned colour as little as possible.
pub fn pick_google_color(
    color: Color,
    background_color: Color,
    min_contrast: f32,
    max_contrast: f32,
) -> Color {
    let pick_color = |colors: &[Color; NUM_GOOGLE_COLORS]| {
        pick_google_color_from_palette(
            colors,
            color,
            background_color,
            background_color,
            min_contrast,
            max_contrast,
        )
    };
    pick_google_color_impl(color, pick_color)
}

/// `PickGoogleColorTwoBackgrounds`: like `pick_google_color`, with these
/// constraints instead:
///
/// 1. Ensure `min_contrast`, if possible, with both backgrounds simultaneously.
/// 2. If the input is lighter than both backgrounds, make it lighter; if it is
///    darker than both, make it darker; if it is between the two, keep it between.
/// 3. Ensure `max_contrast_with_nearer` against the lower-contrast ("nearer")
///    background.
/// 4. Unchanged.
pub fn pick_google_color_two_backgrounds(
    color: Color,
    background_color_a: Color,
    background_color_b: Color,
    min_contrast: f32,
    max_contrast_with_nearer: f32,
) -> Color {
    let pick_color = |colors: &[Color; NUM_GOOGLE_COLORS]| {
        pick_google_color_from_palette(
            colors,
            color,
            background_color_a,
            background_color_b,
            min_contrast,
            max_contrast_with_nearer,
        )
    };
    pick_google_color_impl(color, pick_color)
}

#[cfg(test)]
mod tests;
