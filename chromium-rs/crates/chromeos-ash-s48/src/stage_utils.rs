// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/util/stage_utils.cc` (namespace `device::vr_utils`).

use ui_gfx_s4::geometry::point3_f::Point3F;

/// Returns the four corners of a rectangle centered at 0,0 with the length
/// `size_x` and the width `size_z`, in counter-clockwise order. Returns an
/// empty vector unless both sizes are greater than zero.
pub fn get_stage_bounds_from_size(size_x: f32, size_z: f32) -> Vec<Point3F> {
    if size_x <= 0.0 || size_z <= 0.0 {
        return Vec::new();
    }

    let hx = size_x * 0.5;
    let hz = size_z * 0.5;

    vec![
        Point3F::new(hx, 0.0, -hz),
        Point3F::new(hx, 0.0, hz),
        Point3F::new(-hx, 0.0, hz),
        Point3F::new(-hx, 0.0, -hz),
    ]
}

#[cfg(test)]
mod tests {
    use super::get_stage_bounds_from_size;
    use ui_gfx_s4::geometry::point3_f::Point3F;

    #[test]
    fn basic() {
        let bounds = get_stage_bounds_from_size(2.0, 2.0);

        // The expected bounds are a 2x2 box centered around 0, counter-clockwise.
        let expected_bounds = [
            Point3F::new(1.0, 0.0, -1.0),
            Point3F::new(1.0, 0.0, 1.0),
            Point3F::new(-1.0, 0.0, 1.0),
            Point3F::new(-1.0, 0.0, -1.0),
        ];

        assert_eq!(bounds.len(), 4);
        for (bound, expected) in bounds.iter().zip(expected_bounds) {
            assert_eq!(bound.x(), expected.x());
            assert_eq!(bound.y(), expected.y());
            assert_eq!(bound.z(), expected.z());
        }
    }

    #[test]
    fn invalid_bounds() {
        let test_data: [(f32, f32); 6] = [
            (0.0, 0.0),
            (0.0, 1.0),
            (1.0, 0.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
        ];
        for (size_x, size_z) in test_data {
            assert_eq!(get_stage_bounds_from_size(size_x, size_z).len(), 0);
        }
    }
}
