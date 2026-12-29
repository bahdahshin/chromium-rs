// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the geometry functions of `media/base/video_util.h` and
//! `video_util.cc`.
//!
//! The functions that work on frames, on Skia images, or on GPU readback are
//! not in this module yet. See the crate documentation.

use media_base_s1::limits::MAX_DIMENSION;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `base::RoundedDivision`-style division used by the C++ `RoundedDivision`:
/// `(a + b / 2) / b`, for `a >= 0` and `b > 0`.
///
/// # Panics
///
/// Panics if `a` is negative, or if the result does not fit in `i32`. The C++
/// code crashes in both cases, through `ValueOrDieForType`.
fn rounded_division(a: i64, b: i32) -> i32 {
    debug_assert!(a >= 0);
    debug_assert!(b > 0);
    let a = match u64::try_from(a) {
        Ok(a) => a,
        Err(_) => panic!("RoundedDivision of a negative value"),
    };
    // `b > 0` is a debug assertion above, so `b` converts to a `u32` exactly.
    let b = u64::from(b as u32);
    let sum = match a.checked_add(b / 2) {
        Some(sum) => sum,
        None => panic!("RoundedDivision overflows"),
    };
    match i32::try_from(sum / b) {
        Ok(result) => result,
        Err(_) => panic!("RoundedDivision result does not fit in an int"),
    }
}

/// Scales `size` to fit within `target` (when `fit_within_target` is true), or
/// to encompass `target` (when it is false), keeping the aspect ratio. An empty
/// `size` gives an empty size, because its aspect ratio is undefined.
fn scale_size_to_target(size: Size, target: Size, fit_within_target: bool) -> Size {
    if size.is_empty() {
        return Size::default();
    }
    let x = i64::from(size.width()) * i64::from(target.height());
    let y = i64::from(size.height()) * i64::from(target.width());
    let use_target_width = if fit_within_target { y < x } else { x < y };
    if use_target_width {
        Size::new(target.width(), rounded_division(y, size.width()))
    } else {
        Size::new(rounded_division(x, size.height()), target.height())
    }
}

/// Returns the region of `bounds` where `content` is shown, centered, with the
/// aspect ratio of `content`. The result is empty if `content` is empty.
pub fn compute_letterbox_region(bounds: Rect, content: Size) -> Rect {
    if content.is_empty() {
        return Rect::default();
    }
    let mut result = bounds;
    result.clamp_to_centered_size(scale_size_to_target(content, *bounds.size(), true));
    result
}

/// Like [`compute_letterbox_region`], but the region starts at an even position
/// and has an even size, as I420 needs.
///
/// `bounds` must have even coordinates and sizes. A failed check is a debug
/// assertion, as in C++.
pub fn compute_letterbox_region_for_i420(bounds: Rect, content: Size) -> Rect {
    debug_assert_eq!(bounds.x() % 2, 0);
    debug_assert_eq!(bounds.y() % 2, 0);
    debug_assert_eq!(bounds.width() % 2, 0);
    debug_assert_eq!(bounds.height() % 2, 0);
    let mut result = compute_letterbox_region(bounds, content);
    if result.x() & 1 != 0 {
        result.set_x(result.x() - 1);
        if result.width() & 1 != 0 {
            result.set_width(result.width() + 1);
        }
    } else if result.width() & 1 != 0 {
        result.set_width(result.width() - 1);
    }
    if result.y() & 1 != 0 {
        result.set_y(result.y() - 1);
        if result.height() & 1 != 0 {
            result.set_height(result.height() + 1);
        }
    } else if result.height() & 1 != 0 {
        result.set_height(result.height() - 1);
    }
    result
}

/// Shrinks `rect` so that its edges are on even coordinates, which I420 needs.
/// Its size is never negative.
pub fn minimally_shrink_rect_for_i420(rect: Rect) -> Rect {
    const MIN_DIMENSION: i32 = -MAX_DIMENSION;
    debug_assert!(Rect::from_xywh(
        MIN_DIMENSION,
        MIN_DIMENSION,
        MAX_DIMENSION * 2,
        MAX_DIMENSION * 2
    )
    .contains_rect(&rect));
    let positive_mod = |a: i32, b: i32| (a % b + b) % b;
    let left = rect.x() + positive_mod(rect.x(), 2);
    let top = rect.y() + positive_mod(rect.y(), 2);
    let right = rect.right() - (rect.right() % 2);
    let bottom = rect.bottom() - (rect.bottom() % 2);
    Rect::from_xywh(left, top, (right - left).max(0), (bottom - top).max(0))
}

/// Scales `size` to fit within `target`, keeping the aspect ratio.
pub fn scale_size_to_fit_within_target(size: Size, target: Size) -> Size {
    scale_size_to_target(size, target, true)
}

/// Scales `size` to encompass `target`, keeping the aspect ratio.
pub fn scale_size_to_encompass_target(size: Size, target: Size) -> Size {
    scale_size_to_target(size, target, false)
}

/// Returns the part of `size` that is cropped when `size` is scaled to `target`.
/// Its width and height are multiples of `alignment`, and it is centered.
/// The result is empty if either size is empty.
///
/// # Panics
///
/// Panics if `alignment` is zero in release builds, as the C++ division would
/// fail. A zero `alignment` is a debug assertion.
pub fn crop_size_for_scaling_to_target(size: Size, target: Size, alignment: usize) -> Rect {
    debug_assert!(alignment > 0);
    if size.is_empty() || target.is_empty() {
        return Rect::default();
    }
    let mut crop = Rect::from_size(scale_size_to_fit_within_target(target, size));
    crop.set_width(align_down_to_i32(crop.width(), alignment));
    crop.set_height(align_down_to_i32(crop.height(), alignment));
    crop.set_x(align_down_to_i32(
        (size.width() - crop.width()) / 2,
        alignment,
    ));
    crop.set_y(align_down_to_i32(
        (size.height() - crop.height()) / 2,
        alignment,
    ));
    debug_assert!(Rect::from_size(size).contains_rect(&crop));
    crop
}

/// `base::bits::AlignDown` for a non-negative `value`, returned as `i32`.
///
/// # Panics
///
/// Panics if `value` is negative, or if the result does not fit in `i32`. These
/// are the `checked_cast` failures of the C++ code.
fn align_down_to_i32(value: i32, alignment: usize) -> i32 {
    let value = match usize::try_from(value) {
        Ok(value) => value,
        Err(_) => panic!("checked_cast of a negative value"),
    };
    let aligned = value - value % alignment;
    match i32::try_from(aligned) {
        Ok(aligned) => aligned,
        Err(_) => panic!("checked_cast of a value that does not fit in an int"),
    }
}

/// Returns the size of `rect` measured from the origin: its right and bottom
/// edges.
pub fn get_rect_size_from_origin(rect: Rect) -> Size {
    Size::new(rect.right(), rect.bottom())
}

/// Returns the size that `size` needs, with padding, to have the aspect ratio
/// of `target`. The result is empty if `target` is empty.
pub fn pad_to_match_aspect_ratio(size: Size, target: Size) -> Size {
    if target.is_empty() {
        return Size::default();
    }
    let x = i64::from(size.width()) * i64::from(target.height());
    let y = i64::from(size.height()) * i64::from(target.width());
    if x < y {
        Size::new(rounded_division(y, target.height()), size.height())
    } else {
        Size::new(size.width(), rounded_division(x, target.width()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_letterbox_region_cases() {
        assert_eq!(
            compute_letterbox_region(Rect::from_xywh(0, 0, 1000, 500), Size::new(640, 480)),
            Rect::from_xywh(166, 0, 667, 500)
        );
        assert_eq!(
            compute_letterbox_region(Rect::from_xywh(0, 0, 500, 1000), Size::new(640, 480)),
            Rect::from_xywh(0, 312, 500, 375)
        );
        assert_eq!(
            compute_letterbox_region(Rect::from_xywh(0, 0, 1000, 500), Size::new(1920, 1080)),
            Rect::from_xywh(55, 0, 889, 500)
        );
        assert_eq!(
            compute_letterbox_region(Rect::from_xywh(0, 0, 100, 100), Size::new(400, 300)),
            Rect::from_xywh(0, 12, 100, 75)
        );
        assert_eq!(
            compute_letterbox_region(
                Rect::from_xywh(0, 0, 2000000000, 2000000000),
                Size::new(40000, 30000)
            ),
            Rect::from_xywh(0, 250000000, 2000000000, 1500000000)
        );
        assert!(compute_letterbox_region(
            Rect::from_xywh(0, 0, 2000000000, 2000000000),
            Size::new(0, 0)
        )
        .is_empty());
        assert_eq!(
            compute_letterbox_region(Rect::from_xywh(0, 0, 1280, 720), Size::new(1057, 595)),
            Rect::from_xywh(0, 0, 1279, 720)
        );
    }

    #[test]
    fn compute_letterbox_region_for_i420_cases() {
        assert_eq!(
            compute_letterbox_region_for_i420(
                Rect::from_xywh(0, 0, 1000, 500),
                Size::new(640, 480)
            ),
            Rect::from_xywh(166, 0, 666, 500)
        );
        assert_eq!(
            compute_letterbox_region_for_i420(
                Rect::from_xywh(0, 0, 500, 1000),
                Size::new(640, 480)
            ),
            Rect::from_xywh(0, 312, 500, 374)
        );
        assert_eq!(
            compute_letterbox_region_for_i420(
                Rect::from_xywh(0, 0, 1000, 500),
                Size::new(1920, 1080)
            ),
            Rect::from_xywh(54, 0, 890, 500)
        );
        assert_eq!(
            compute_letterbox_region_for_i420(Rect::from_xywh(0, 0, 100, 100), Size::new(400, 300)),
            Rect::from_xywh(0, 12, 100, 74)
        );
        assert_eq!(
            compute_letterbox_region_for_i420(
                Rect::from_xywh(0, 0, 2000000000, 2000000000),
                Size::new(40000, 30000)
            ),
            Rect::from_xywh(0, 250000000, 2000000000, 1500000000)
        );
        assert!(compute_letterbox_region_for_i420(
            Rect::from_xywh(0, 0, 2000000000, 2000000000),
            Size::new(0, 0)
        )
        .is_empty());
    }

    #[test]
    fn minimally_shrink_rect_for_i420_cases() {
        let shrink = |x, y, w, h| minimally_shrink_rect_for_i420(Rect::from_xywh(x, y, w, h));
        assert_eq!(shrink(2, 2, 100, 100), Rect::from_xywh(2, 2, 100, 100));
        assert_eq!(shrink(2, -2, 100, 100), Rect::from_xywh(2, -2, 100, 100));
        assert_eq!(shrink(-2, 2, 100, 100), Rect::from_xywh(-2, 2, 100, 100));
        assert_eq!(shrink(1, 1, 100, 100), Rect::from_xywh(2, 2, 98, 98));
        assert_eq!(shrink(-1, 1, 100, 100), Rect::from_xywh(0, 2, 98, 98));
        assert_eq!(shrink(1, -1, 100, 100), Rect::from_xywh(2, 0, 98, 98));
        assert_eq!(shrink(2, 2, 99, 99), Rect::from_xywh(2, 2, 98, 98));
        assert_eq!(shrink(-2, 2, 99, 99), Rect::from_xywh(-2, 2, 98, 98));
        assert_eq!(shrink(2, -2, 99, 99), Rect::from_xywh(2, -2, 98, 98));
        assert_eq!(shrink(1, 1, 99, 99), Rect::from_xywh(2, 2, 98, 98));
        assert_eq!(shrink(-1, 1, 99, 99), Rect::from_xywh(0, 2, 98, 98));
        assert_eq!(shrink(1, -1, 99, 99), Rect::from_xywh(2, 0, 98, 98));

        // The largest rect that the function accepts.
        let min_dimension = -MAX_DIMENSION;
        if MAX_DIMENSION % 2 == 0 {
            assert_eq!(
                shrink(
                    min_dimension,
                    min_dimension,
                    2 * MAX_DIMENSION,
                    2 * MAX_DIMENSION
                ),
                Rect::from_xywh(
                    min_dimension,
                    min_dimension,
                    2 * MAX_DIMENSION,
                    2 * MAX_DIMENSION
                )
            );
        } else {
            assert_eq!(
                shrink(
                    min_dimension,
                    min_dimension,
                    2 * MAX_DIMENSION,
                    2 * MAX_DIMENSION
                ),
                Rect::from_xywh(
                    min_dimension + 1,
                    min_dimension + 1,
                    2 * MAX_DIMENSION - 2,
                    2 * MAX_DIMENSION - 2
                )
            );
        }
    }

    #[test]
    fn scale_size_to_encompass_target_cases() {
        assert_eq!(
            scale_size_to_encompass_target(Size::new(640, 480), Size::new(1000, 500)),
            Size::new(1000, 750)
        );
        assert_eq!(
            scale_size_to_encompass_target(Size::new(640, 480), Size::new(500, 1000)),
            Size::new(1333, 1000)
        );
        assert_eq!(
            scale_size_to_encompass_target(Size::new(1920, 1080), Size::new(1000, 500)),
            Size::new(1000, 563)
        );
        assert_eq!(
            scale_size_to_encompass_target(Size::new(400, 300), Size::new(100, 100)),
            Size::new(133, 100)
        );
        assert_eq!(
            scale_size_to_encompass_target(
                Size::new(40000, 30000),
                Size::new(200000000, 200000000)
            ),
            Size::new(266666667, 200000000)
        );
        assert!(
            scale_size_to_encompass_target(Size::new(0, 0), Size::new(2000000000, 2000000000))
                .is_empty()
        );
    }

    #[test]
    fn crop_size_for_scaling_to_target_cases() {
        let crop = |size: (i32, i32), target: (i32, i32), alignment: usize| {
            crop_size_for_scaling_to_target(
                Size::new(size.0, size.1),
                Size::new(target.0, target.1),
                alignment,
            )
        };
        assert_eq!(
            crop((640, 360), (16, 9), 1),
            Rect::from_xywh(0, 0, 640, 360)
        );
        assert_eq!(crop((320, 240), (4, 3), 1), Rect::from_xywh(0, 0, 320, 240));
        assert_eq!(crop((321, 241), (4, 3), 2), Rect::from_xywh(0, 0, 320, 240));
        assert_eq!(
            crop((640, 360), (4, 3), 1),
            Rect::from_xywh(80, 0, 480, 360)
        );
        assert_eq!(
            crop((426, 240), (4, 3), 1),
            Rect::from_xywh(53, 0, 320, 240)
        );
        assert_eq!(
            crop((426, 240), (4, 3), 2),
            Rect::from_xywh(52, 0, 320, 240)
        );
        assert_eq!(
            crop((320, 240), (16, 9), 1),
            Rect::from_xywh(0, 30, 320, 180)
        );
        assert_eq!(crop((96, 72), (16, 9), 1), Rect::from_xywh(0, 9, 96, 54));
        assert_eq!(crop((96, 72), (16, 9), 2), Rect::from_xywh(0, 8, 96, 54));
        assert_eq!(crop((0, 1), (1, 1), 1), Rect::default());
        assert_eq!(crop((1, 0), (1, 1), 1), Rect::default());
        assert_eq!(crop((1, 1), (0, 1), 1), Rect::default());
        assert_eq!(crop((1, 1), (1, 0), 1), Rect::default());
    }

    #[test]
    fn pad_to_match_aspect_ratio_cases() {
        let pad = |size: (i32, i32), target: (i32, i32)| {
            pad_to_match_aspect_ratio(Size::new(size.0, size.1), Size::new(target.0, target.1))
        };
        assert_eq!(pad((640, 480), (640, 480)), Size::new(640, 480));
        assert_eq!(pad((640, 480), (4, 3)), Size::new(640, 480));
        assert_eq!(pad((640, 480), (1000, 500)), Size::new(960, 480));
        assert_eq!(pad((640, 480), (500, 1000)), Size::new(640, 1280));
        assert_eq!(pad((1920, 1080), (1000, 500)), Size::new(2160, 1080));
        assert_eq!(pad((400, 300), (100, 100)), Size::new(400, 400));
        assert_eq!(pad((300, 400), (100, 100)), Size::new(400, 400));
        assert_eq!(
            pad((40000, 30000), (2000000000, 2000000000)),
            Size::new(40000, 40000)
        );
        assert!(pad((40000, 30000), (0, 0)).is_empty());
    }

    #[test]
    fn rect_size_from_origin() {
        assert_eq!(
            get_rect_size_from_origin(Rect::from_xywh(3, 4, 10, 20)),
            Size::new(13, 24)
        );
    }

    #[test]
    #[should_panic]
    fn rounded_division_of_negative_panics() {
        rounded_division(-1, 2);
    }
}
