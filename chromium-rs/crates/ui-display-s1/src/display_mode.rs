// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/display/types/display_mode.{h,cc}`.
//!
//! The C++ class cannot be copied, and `Clone()` returns a new owned mode. Here
//! the mode is not `Clone`, and `clone_mode` returns a `Box`. `operator<` and
//! `operator>` are `less_than` and `greater_than`, because the type does not
//! implement `PartialOrd`: the C++ comparison is not consistent with `==`.
//! `operator==` is `PartialEq`.

use std::fmt;

use ui_gfx_s1::geometry::size::Size;

/// `display::DisplayMode`: the basic information for a native mode.
#[derive(Debug, PartialEq)]
pub struct DisplayMode {
    /// Display size of the mode (hdisplay x vdisplay).
    size: Size,
    /// Precise refresh rate of the mode in Hz.
    refresh_rate: f32,
    /// True if the mode is interlaced.
    is_interlaced: bool,
    /// Precise minimum vsync rate in Hz. `None` when the range is not known.
    vsync_rate_min: Option<f32>,
}

impl DisplayMode {
    /// `DisplayMode(size, interlaced, refresh_rate, vsync_rate_min)`.
    pub fn new(
        size: Size,
        interlaced: bool,
        refresh_rate: f32,
        vsync_rate_min: Option<f32>,
    ) -> Self {
        Self {
            size,
            refresh_rate,
            is_interlaced: interlaced,
            vsync_rate_min,
        }
    }

    /// `DisplayMode(size, interlaced, refresh_rate)`: the vsync range is not set.
    pub fn new_without_vsync_rate_min(size: Size, interlaced: bool, refresh_rate: f32) -> Self {
        Self::new(size, interlaced, refresh_rate, None)
    }

    /// `DisplayMode::Clone`.
    pub fn clone_mode(&self) -> Box<DisplayMode> {
        Box::new(Self::new(
            self.size,
            self.is_interlaced,
            self.refresh_rate,
            self.vsync_rate_min,
        ))
    }

    /// `DisplayMode::CopyWithSize`: a mode with the same rates and another size.
    pub fn copy_with_size(&self, size: Size) -> Box<DisplayMode> {
        Box::new(Self::new(
            size,
            self.is_interlaced,
            self.refresh_rate,
            self.vsync_rate_min,
        ))
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn is_interlaced(&self) -> bool {
        self.is_interlaced
    }

    pub fn refresh_rate(&self) -> f32 {
        self.refresh_rate
    }

    pub fn vsync_rate_min(&self) -> Option<f32> {
        self.vsync_rate_min
    }

    /// `DisplayMode::operator<`. An interlaced mode is less than a progressive
    /// one. Otherwise the smaller area, then the smaller width, then the lower
    /// refresh rate is less.
    ///
    /// # Panics
    ///
    /// When the area of either size does not fit in an `int`: the C++ `GetArea()`
    /// is a CHECK.
    pub fn less_than(&self, other: &DisplayMode) -> bool {
        if self.is_interlaced && !other.is_interlaced {
            return true;
        }
        let area = area_of(self.size);
        let other_area = area_of(other.size);
        if area < other_area {
            return true;
        }
        if area > other_area {
            return false;
        }
        if self.size.width() < other.size.width() {
            return true;
        }
        if self.size.width() > other.size.width() {
            return false;
        }
        self.refresh_rate < other.refresh_rate
    }

    /// `DisplayMode::operator>`: `other < self`.
    ///
    /// # Panics
    ///
    /// As `less_than`.
    pub fn greater_than(&self, other: &DisplayMode) -> bool {
        other.less_than(self)
    }

    /// `DisplayMode::ToStringForTest`: the properties that do not change in a
    /// configuration request.
    pub fn to_string_for_test(&self) -> String {
        format!(
            "[size={} {}rate={}]",
            self.size,
            interlaced_text(self.is_interlaced),
            printf_f6(self.refresh_rate)
        )
    }
}

/// `DisplayMode::ToString` is the `Display` of the mode:
/// `[size=WxH interlaced rate=R vsync_min=M]`. A missing vsync minimum prints
/// as 0, as `value_or(0)` does in C++.
impl fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[size={} {}rate={} vsync_min={}]",
            self.size,
            interlaced_text(self.is_interlaced),
            printf_f6(self.refresh_rate),
            printf_f6(self.vsync_rate_min.unwrap_or(0.0))
        )
    }
}

/// `PrintTo`: the text that gtest prints for a mode.
pub fn print_to(mode: &DisplayMode) -> String {
    mode.to_string()
}

fn interlaced_text(is_interlaced: bool) -> &'static str {
    if is_interlaced {
        "interlaced "
    } else {
        ""
    }
}

/// `gfx::Size::GetArea()`, a CHECK when the area overflows an `int`.
fn area_of(size: Size) -> i32 {
    let area = size.get_checked_area();
    assert!(
        area.is_some(),
        "the area of a display mode does not fit in an int"
    );
    area.unwrap_or(0)
}

/// `%f` of `printf`: six digits after the point. NaN and the infinities print as
/// the C library prints them.
fn printf_f6(value: f32) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    format!("{value:.6}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: i32, height: i32, interlaced: bool, rate: f32) -> DisplayMode {
        DisplayMode::new_without_vsync_rate_min(Size::new(width, height), interlaced, rate)
    }

    #[test]
    fn to_string_shows_the_vsync_minimum() {
        let with_vsync = DisplayMode::new(Size::new(1920, 1080), true, 60.0, Some(48.5));
        assert_eq!(
            with_vsync.to_string(),
            "[size=1920x1080 interlaced rate=60.000000 vsync_min=48.500000]"
        );
        let without = mode(1280, 720, false, 59.94);
        assert_eq!(
            without.to_string(),
            "[size=1280x720 rate=59.939999 vsync_min=0.000000]"
        );
    }

    #[test]
    fn to_string_for_test_leaves_out_the_vsync_minimum() {
        let m = DisplayMode::new(Size::new(800, 600), false, 75.0, Some(30.0));
        assert_eq!(m.to_string_for_test(), "[size=800x600 rate=75.000000]");
        let interlaced = mode(800, 600, true, 50.0);
        assert_eq!(
            interlaced.to_string_for_test(),
            "[size=800x600 interlaced rate=50.000000]"
        );
    }

    #[test]
    fn print_to_is_the_to_string_text() {
        let m = mode(640, 480, false, 60.0);
        assert_eq!(print_to(&m), m.to_string());
    }

    #[test]
    fn clone_and_copy_keep_the_rates() {
        let m = DisplayMode::new(Size::new(1024, 768), true, 60.0, Some(50.0));
        let cloned = m.clone_mode();
        assert_eq!(*cloned, m);
        let resized = m.copy_with_size(Size::new(640, 480));
        assert_eq!(resized.size(), Size::new(640, 480));
        assert!(resized.is_interlaced());
        assert_eq!(resized.refresh_rate(), 60.0);
        assert_eq!(resized.vsync_rate_min(), Some(50.0));
    }

    #[test]
    fn less_than_orders_interlaced_modes_first() {
        let progressive = mode(1920, 1080, false, 60.0);
        let interlaced = mode(640, 480, true, 60.0);
        assert!(interlaced.less_than(&progressive));
        assert!(!progressive.less_than(&interlaced));
        assert!(progressive.greater_than(&interlaced));
    }

    #[test]
    fn less_than_compares_area_then_width_then_refresh_rate() {
        let small = mode(800, 600, false, 60.0);
        let wide = mode(1000, 480, false, 60.0);
        let tall = mode(600, 800, false, 60.0);
        // Same area 480000: the narrower width is less.
        assert!(tall.less_than(&wide));
        assert!(!wide.less_than(&tall));
        let slow = mode(800, 600, false, 50.0);
        let fast = mode(800, 600, false, 75.0);
        assert!(slow.less_than(&fast));
        assert!(!fast.less_than(&slow));
        assert!(!slow.less_than(&slow));
        assert!(small.less_than(&wide));
    }

    #[test]
    fn equal_modes_are_equal_and_not_ordered() {
        let a = mode(800, 600, false, 60.0);
        let b = mode(800, 600, false, 60.0);
        assert_eq!(a, b);
        assert!(!a.less_than(&b));
        assert!(!a.greater_than(&b));
    }

    #[test]
    fn nan_and_infinity_print_as_c_printf_does() {
        assert_eq!(printf_f6(f32::NAN), "nan");
        assert_eq!(printf_f6(f32::INFINITY), "inf");
        assert_eq!(printf_f6(f32::NEG_INFINITY), "-inf");
        assert_eq!(printf_f6(-0.5), "-0.500000");
    }
}
