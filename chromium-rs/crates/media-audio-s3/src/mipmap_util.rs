// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/tiles/mipmap_util.h` and `cc/tiles/mipmap_util.cc`: the mip levels of
//! an image, where each level is half the size of the one before it.

use ui_gfx_s1::geometry::Size;
use ui_gfx_s4::geometry::skia_conversions::SkSize;

/// `ScaleAxisToMipLevel`. The C++ `DCHECK_LT(mip_level, 32)` is a
/// `debug_assert!`. For larger levels the shift is limited to 31 bits.
fn scale_axis_to_mip_level(axis_base_size: i32, mip_level: i32) -> i32 {
    debug_assert!(mip_level >= 0);
    debug_assert!(mip_level < 32);

    if mip_level == 0 {
        return axis_base_size;
    }

    // Increment the size by (2^mip_level - 1) so we round on when dividing it
    // below. A sum that does not fit in an `int` saturates to `INT_MAX`, like
    // `CheckedNumeric::ValueOrDefault`.
    let sum = i64::from(axis_base_size) + ((1i64 << mip_level.min(31)) - 1);
    let rounded = i32::try_from(sum).unwrap_or(i32::MAX);
    (rounded >> mip_level.min(31)).max(1)
}

/// `MipMapUtil`. The functions are associated functions of this type.
pub struct MipMapUtil;

impl MipMapUtil {
    /// Determines the smallest mip level that is larger than `target_size`.
    /// Level 0 is the original size, level 1 is 2x smaller, and so on.
    pub fn get_level_for_size(src_size: Size, target_size: Size) -> i32 {
        let src_height = src_size.height();
        let src_width = src_size.width();
        let target_height = target_size.height();
        let target_width = target_size.width();
        debug_assert!(target_height > 0);
        debug_assert!(target_width > 0);
        debug_assert!(src_width > 0);
        debug_assert!(src_height > 0);

        let mut next_mip_height = src_height;
        let mut next_mip_width = src_width;
        let mut current_mip_level: i32 = 0;
        loop {
            let mip_height = next_mip_height;
            let mip_width = next_mip_width;

            next_mip_height = scale_axis_to_mip_level(src_height, current_mip_level + 1);
            next_mip_width = scale_axis_to_mip_level(src_width, current_mip_level + 1);

            // Check if an axis on the next mip level would be smaller than the
            // target. If so, use the current mip level. This effectively always
            // uses the larger image and always scales down.
            if next_mip_height < target_height || next_mip_width < target_width {
                return current_mip_level;
            }

            if mip_height == 1 && mip_width == 1 {
                // The final mip level has been reached.
                return current_mip_level;
            }
            current_mip_level += 1;
        }
    }

    /// Determines the scale factor for the given `mip_level`.
    pub fn get_scale_adjustment_for_level(src_size: Size, mip_level: i32) -> SkSize {
        debug_assert!(src_size.width() > 0);
        debug_assert!(src_size.height() > 0);
        debug_assert!(mip_level >= 0);

        let target_size = Self::get_size_for_level(src_size, mip_level);

        SkSize {
            width: target_size.width() as f32 / src_size.width() as f32,
            height: target_size.height() as f32 / src_size.height() as f32,
        }
    }

    /// Determines the size of the given `mip_level`.
    pub fn get_size_for_level(src_size: Size, mip_level: i32) -> Size {
        debug_assert!(src_size.width() > 0);
        debug_assert!(src_size.height() > 0);
        debug_assert!(mip_level >= 0);

        Size::new(
            scale_axis_to_mip_level(src_size.width(), mip_level),
            scale_axis_to_mip_level(src_size.height(), mip_level),
        )
    }

    /// Determines the scale factor for the smallest mip level that is larger
    /// than `target_size`.
    pub fn get_scale_adjustment_for_size(src_size: Size, target_size: Size) -> SkSize {
        let target_mip_level = Self::get_level_for_size(src_size, target_size);
        Self::get_scale_adjustment_for_level(src_size, target_mip_level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_sk_size_eq(expected: SkSize, actual: SkSize) {
        assert_eq!(expected, actual);
    }

    #[test]
    fn basic() {
        let src_size = Size::new(64, 64);
        let target_size = Size::new(16, 16);
        let target_level = 2;
        let expected_scale = SkSize {
            width: 0.25,
            height: 0.25,
        };

        assert_eq!(
            target_level,
            MipMapUtil::get_level_for_size(src_size, target_size)
        );
        assert_sk_size_eq(
            expected_scale,
            MipMapUtil::get_scale_adjustment_for_level(src_size, target_level),
        );
        assert_eq!(
            target_size,
            MipMapUtil::get_size_for_level(src_size, target_level)
        );
        assert_sk_size_eq(
            expected_scale,
            MipMapUtil::get_scale_adjustment_for_size(src_size, target_size),
        );
    }

    #[test]
    fn no_scale() {
        let src_size = Size::new(64, 64);
        let target_size = Size::new(64, 64);
        let target_level = 0;
        let expected_scale = SkSize {
            width: 1.0,
            height: 1.0,
        };

        assert_eq!(
            target_level,
            MipMapUtil::get_level_for_size(src_size, target_size)
        );
        assert_sk_size_eq(
            expected_scale,
            MipMapUtil::get_scale_adjustment_for_level(src_size, target_level),
        );
        assert_eq!(
            target_size,
            MipMapUtil::get_size_for_level(src_size, target_level)
        );
        assert_sk_size_eq(
            expected_scale,
            MipMapUtil::get_scale_adjustment_for_size(src_size, target_size),
        );
    }

    #[test]
    fn upscale() {
        let src_size = Size::new(64, 64);
        let target_size = Size::new(128, 128);
        let result_size = SkSize {
            width: 1.0,
            height: 1.0,
        };
        let result_level = 0;

        assert_eq!(
            result_level,
            MipMapUtil::get_level_for_size(src_size, target_size)
        );
        assert_sk_size_eq(
            result_size,
            MipMapUtil::get_scale_adjustment_for_size(src_size, target_size),
        );
        assert_eq!(
            src_size,
            MipMapUtil::get_size_for_level(src_size, result_level)
        );
    }

    #[test]
    fn max_mip_level() {
        let max_mip_level =
            MipMapUtil::get_level_for_size(Size::new(i32::MAX, i32::MAX), Size::new(1, 1));
        assert_eq!(max_mip_level, 30);
    }

    #[test]
    fn non_square() {
        let src_size = Size::new(1024, 1);
        let target_size = Size::new(64, 1);
        let target_level = 4;
        let expected_scale = SkSize {
            width: target_size.width() as f32 / src_size.width() as f32,
            height: 1.0,
        };

        assert_eq!(
            target_level,
            MipMapUtil::get_level_for_size(src_size, target_size)
        );
        assert_sk_size_eq(
            expected_scale,
            MipMapUtil::get_scale_adjustment_for_level(src_size, target_level),
        );
        assert_eq!(
            target_size,
            MipMapUtil::get_size_for_level(src_size, target_level)
        );
        assert_sk_size_eq(
            expected_scale,
            MipMapUtil::get_scale_adjustment_for_size(src_size, target_size),
        );
    }

    #[test]
    fn rounding() {
        let src_size = Size::new(49, 49);
        let target_size_larger = Size::new(26, 26);
        let target_size_smaller = Size::new(25, 25);
        let target_level_larger = 0;
        let target_level_smaller = 1;
        let expected_scale_larger = SkSize {
            width: 1.0,
            height: 1.0,
        };
        let expected_scale_smaller = SkSize {
            width: target_size_smaller.width() as f32 / src_size.width() as f32,
            height: target_size_smaller.height() as f32 / src_size.height() as f32,
        };

        assert_eq!(
            target_level_larger,
            MipMapUtil::get_level_for_size(src_size, target_size_larger)
        );
        assert_eq!(
            target_level_smaller,
            MipMapUtil::get_level_for_size(src_size, target_size_smaller)
        );
        assert_sk_size_eq(
            expected_scale_larger,
            MipMapUtil::get_scale_adjustment_for_level(src_size, target_level_larger),
        );
        assert_sk_size_eq(
            expected_scale_smaller,
            MipMapUtil::get_scale_adjustment_for_level(src_size, target_level_smaller),
        );
        assert_eq!(
            src_size,
            MipMapUtil::get_size_for_level(src_size, target_level_larger)
        );
        assert_eq!(
            target_size_smaller,
            MipMapUtil::get_size_for_level(src_size, target_level_smaller)
        );
        assert_sk_size_eq(
            expected_scale_larger,
            MipMapUtil::get_scale_adjustment_for_size(src_size, target_size_larger),
        );
        assert_sk_size_eq(
            expected_scale_smaller,
            MipMapUtil::get_scale_adjustment_for_size(src_size, target_size_smaller),
        );
    }

    #[test]
    fn round_up() {
        let src_sizes = [
            Size::new(3, 3),
            Size::new(5, 7),
            Size::new(11, 14),
            Size::new(17, 31),
        ];
        for (i, src_size) in src_sizes.iter().enumerate() {
            let level = i as i32 + 1;
            assert_eq!(
                MipMapUtil::get_size_for_level(*src_size, level),
                Size::new(2, 2)
            );
        }
    }
}
