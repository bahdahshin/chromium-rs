// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/display_size.h` and `.cc`.
//!
//! A display size in device independent pixels (DIPs), with the dots per inch
//! of the display. The C++ class has no unit tests.
//!
//! The float-to-integer conversions truncate toward zero, as the C++ ones do.
//! A value that does not fit an `int32_t` saturates, and NaN becomes zero: that
//! is what Rust's `as` conversion gives.

use std::fmt;

use remoting_base_s1::constants::DEFAULT_DPI;

/// `remoting::DisplaySize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplaySize {
    width_dips: i32,
    height_dips: i32,
    dpi: u32,
}

impl DisplaySize {
    /// `DisplaySize(width_dips, height_dips, dpi)`. `DisplaySize()` is the
    /// derived `Default`: zero DIPs and zero DPI.
    pub const fn new(width_dips: i32, height_dips: i32, dpi: u32) -> Self {
        Self {
            width_dips,
            height_dips,
            dpi,
        }
    }

    /// `DisplaySize::FromPixels`: a size from pixels, converted to DIPs with the
    /// DPI of the display.
    pub fn from_pixels(width_px: i32, height_px: i32, dpi: u32) -> Self {
        // C++ computes `int * float` in float, then truncates to int32_t.
        let scale = DEFAULT_DPI as f32 / dpi as f32;
        let width_dips = (width_px as f32 * scale) as i32;
        let height_dips = (height_px as f32 * scale) as i32;
        Self::new(width_dips, height_dips, dpi)
    }

    /// `IsEmpty`: whether the width or the height is zero.
    pub fn is_empty(&self) -> bool {
        self.width_dips == 0 || self.height_dips == 0
    }

    /// `WidthAsDips`.
    pub fn width_as_dips(&self) -> i32 {
        self.width_dips
    }

    /// `HeightAsDips`.
    pub fn height_as_dips(&self) -> i32 {
        self.height_dips
    }

    /// `WidthAsPixels`: the width times the scaling factor, truncated.
    pub fn width_as_pixels(&self) -> i32 {
        (self.width_dips as f32 * self.get_scaling_factor()) as i32
    }

    /// `HeightAsPixels`: the height times the scaling factor, truncated.
    pub fn height_as_pixels(&self) -> i32 {
        (self.height_dips as f32 * self.get_scaling_factor()) as i32
    }

    /// `GetDpi`.
    pub fn get_dpi(&self) -> u32 {
        self.dpi
    }

    /// `GetScalingFactor`: the DPI relative to the default DPI.
    pub fn get_scaling_factor(&self) -> f32 {
        self.dpi as f32 / DEFAULT_DPI as f32
    }
}

/// `operator<<`: `"<width>x<height> @<dpi>"`.
impl fmt::Display for DisplaySize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} @{}",
            self.width_as_dips(),
            self.height_as_dips(),
            self.get_dpi()
        )
    }
}
