// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/point_f.cc`. `PointF` is in `ui-gfx-s1`, so its functions
//! are a trait here. Apple's `CGPoint` conversions are not ported.

use ui_gfx_s1::geometry::point_f as s1;
use ui_gfx_s1::geometry::PointF;

use crate::printf::format_g;
use crate::trace::TracedDictionary;

/// The functions of `point_f.cc` on `PointF`.
pub trait PointFCc {
    fn set_to_min(&mut self, other: &PointF);
    fn set_to_max(&mut self, other: &PointF);
    /// Whether the distance to `rhs` is less than `allowed_distance`.
    fn is_within_distance(&self, rhs: &PointF, allowed_distance: f32) -> bool;
    /// `"x,y"`, with `%g`.
    fn to_string_cc(&self) -> String;
    /// Writes `x` and `y` into the trace dictionary.
    fn write_into_trace(&self, dict: &mut dyn TracedDictionary);
}

impl PointFCc for PointF {
    fn set_to_min(&mut self, other: &PointF) {
        PointF::set_to_min(self, other);
    }

    fn set_to_max(&mut self, other: &PointF) {
        PointF::set_to_max(self, other);
    }

    fn is_within_distance(&self, rhs: &PointF, allowed_distance: f32) -> bool {
        PointF::is_within_distance(self, rhs, allowed_distance)
    }

    fn to_string_cc(&self) -> String {
        format!(
            "{},{}",
            format_g(f64::from(self.x())),
            format_g(f64::from(self.y()))
        )
    }

    fn write_into_trace(&self, dict: &mut dyn TracedDictionary) {
        dict.add_float("x", self.x());
        dict.add_float("y", self.y());
    }
}

/// `ScalePoint` of `point_f.cc`.
pub fn scale_point(p: &PointF, x_scale: f32, y_scale: f32) -> PointF {
    s1::scale_point(*p, x_scale, y_scale)
}

/// The one-scale `ScalePoint(p, scale)` overload of `point_f.h`.
pub fn scale_point_uniform(p: &PointF, scale: f32) -> PointF {
    s1::scale_point_uniform(*p, scale)
}
