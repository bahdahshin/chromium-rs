// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_point.h` and `media/base/audio_point.cc`.

use ui_gfx_s4::geometry::point3_f::Point3F;

/// `media::Point`: a microphone position.
pub type Point = Point3F;

/// `media::PointsToString`: the points as `to_string`, separated by `, `.
pub fn points_to_string(points: &[Point]) -> String {
    points
        .iter()
        .map(Point3F::to_string_cc)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_to_string_test() {
        let points = [Point3F::new(1.0, 0.0, 0.01), Point3F::new(0.0, 2.0, 0.02)];
        assert_eq!("1,0,0.01, 0,2,0.02", points_to_string(&points));
        assert_eq!("", points_to_string(&[]));
    }
}
