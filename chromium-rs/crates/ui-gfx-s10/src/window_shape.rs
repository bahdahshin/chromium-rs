// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/views/window/window_shape.h` and `.cc`: the mask of a window that has
//! the default rounded corners.
//!
//! `SkPath` is not in `third-party-api`. The mask is built with a closed
//! polygon, so the caller supplies the path type through [`SkPathFactory`],
//! which makes the closed polygon of the points.

use ui_gfx_s1::geometry::Size;

/// The path-building call of `SkPath` that this file makes: `SkPath::Polygon`.
pub trait SkPathFactory {
    /// The path type.
    type Path;

    /// `SkPath::Polygon(points, isClosed)`.
    fn polygon(&self, points: &[(f32, f32)], is_closed: bool) -> Self::Path;
}

/// `views::GetDefaultWindowMask(size, window_mask)`: the mask of a window of
/// `size`, as a closed polygon with 3 pixel corner steps. The result is
/// returned instead of written to `window_mask`.
pub fn get_default_window_mask<F: SkPathFactory>(factory: &F, size: Size) -> F::Path {
    let width = size.width() as f32;
    let height = size.height() as f32;
    let points = [
        (0.0, 3.0),
        (1.0, 3.0),
        (1.0, 1.0),
        (3.0, 1.0),
        (3.0, 0.0),
        (width - 3.0, 0.0),
        (width - 3.0, 1.0),
        (width - 1.0, 1.0),
        (width - 1.0, 3.0),
        (width, 3.0),
        (width, height - 3.0),
        (width - 1.0, height - 3.0),
        (width - 1.0, height - 1.0),
        (width - 3.0, height - 1.0),
        (width - 3.0, height),
        (3.0, height),
        (3.0, height - 1.0),
        (1.0, height - 1.0),
        (1.0, height - 3.0),
        (0.0, height - 3.0),
    ];
    factory.polygon(&points, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that is the list of its points, with whether it is closed.
    struct FakeFactory;

    impl SkPathFactory for FakeFactory {
        type Path = (Vec<(f32, f32)>, bool);

        fn polygon(&self, points: &[(f32, f32)], is_closed: bool) -> Self::Path {
            (points.to_vec(), is_closed)
        }
    }

    #[test]
    fn default_mask_is_a_closed_polygon_with_the_corner_steps() {
        let (points, is_closed) = get_default_window_mask(&FakeFactory, Size::new(10, 20));
        assert!(is_closed);
        assert_eq!(
            points,
            vec![
                (0.0, 3.0),
                (1.0, 3.0),
                (1.0, 1.0),
                (3.0, 1.0),
                (3.0, 0.0),
                (7.0, 0.0),
                (7.0, 1.0),
                (9.0, 1.0),
                (9.0, 3.0),
                (10.0, 3.0),
                (10.0, 17.0),
                (9.0, 17.0),
                (9.0, 19.0),
                (7.0, 19.0),
                (7.0, 20.0),
                (3.0, 20.0),
                (3.0, 19.0),
                (1.0, 19.0),
                (1.0, 17.0),
                (0.0, 17.0),
            ]
        );
    }

    #[test]
    fn empty_size_gives_points_that_run_backwards() {
        let (points, _) = get_default_window_mask(&FakeFactory, Size::new(0, 0));
        assert_eq!(points.len(), 20);
        assert_eq!(points[5], (-3.0, 0.0));
        assert_eq!(points[19], (0.0, -3.0));
    }
}
