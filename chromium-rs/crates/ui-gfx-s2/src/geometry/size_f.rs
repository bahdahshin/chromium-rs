// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/size_f.cc`. `SizeF` is in `ui-gfx-s1`, so its functions
//! are a trait here. Apple's `CGSize` conversions are not ported.

use ui_gfx_s1::geometry::size_f as s1;
use ui_gfx_s1::geometry::SizeF;

use crate::printf::format_g;

/// The functions of `size_f.cc` on `SizeF`.
pub trait SizeFCc {
    fn get_area(&self) -> f32;
    fn enlarge(&mut self, grow_width: f32, grow_height: f32);
    fn set_to_min(&mut self, other: &SizeF);
    fn set_to_max(&mut self, other: &SizeF);
    /// `"wxh"`, with `%g`.
    fn to_string_cc(&self) -> String;
}

impl SizeFCc for SizeF {
    fn get_area(&self) -> f32 {
        SizeF::get_area(self)
    }

    fn enlarge(&mut self, grow_width: f32, grow_height: f32) {
        SizeF::enlarge(self, grow_width, grow_height);
    }

    fn set_to_min(&mut self, other: &SizeF) {
        SizeF::set_to_min(self, other);
    }

    fn set_to_max(&mut self, other: &SizeF) {
        SizeF::set_to_max(self, other);
    }

    fn to_string_cc(&self) -> String {
        format!(
            "{}x{}",
            format_g(f64::from(self.width())),
            format_g(f64::from(self.height()))
        )
    }
}

/// `ScaleSize` of `size_f.cc`.
pub fn scale_size(s: &SizeF, x_scale: f32, y_scale: f32) -> SizeF {
    s1::scale_size(*s, x_scale, y_scale)
}
