// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/draw_utils/shadow.{h,cc}`: a matrix of shadow colors, and the
//! painting of a shadow around a rectangle into a bitmap.
//!
//! Pixels are packed in a `u32` as `0xAARRGGBB`, and written to the bitmap in
//! native byte order, as `SkBitmap::getAddr32()` does.

use third_party_api::skia::Bitmap;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::rect::intersect_rects;
use ui_gfx_s2::geometry::Rect;

const OPAQUE_ALPHA: u8 = 0xFF;
const TRANSPARENT_ALPHA: u8 = 0x00;

fn get_blue(pixel: u32) -> u8 {
    (pixel & 0xFF) as u8
}

fn get_green(pixel: u32) -> u8 {
    ((pixel >> 8) & 0xFF) as u8
}

fn get_red(pixel: u32) -> u8 {
    ((pixel >> 16) & 0xFF) as u8
}

fn get_alpha(pixel: u32) -> u8 {
    ((pixel >> 24) & 0xFF) as u8
}

fn make_pixel(red: u8, green: u8, blue: u8, alpha: u8) -> u32 {
    (u32::from(alpha) << 24) | (u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue)
}

/// Blends `src_color` over `dest_color` with `alpha`.
fn process_color(src_color: u8, dest_color: u8, alpha: u8) -> u8 {
    let processed =
        u32::from(src_color) * u32::from(alpha) + u32::from(dest_color) * (0xFF - u32::from(alpha));
    ((processed / 0xFF) & 0xFF) as u8
}

/// A square matrix of shadow pixels, `depth` by `depth`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShadowMatrix {
    depth: u32,
    matrix: Vec<u32>,
}

impl ShadowMatrix {
    /// Builds the matrix. `depth` is its size: the shadow fades from black to
    /// the background over the whole matrix. With `factor` 1 the fade is
    /// linear. With a smaller `factor` it drops faster near 0, and with a
    /// larger one it drops faster near `depth`. `depth` must be greater than
    /// zero.
    pub fn new(depth: u32, factor: f64, background: u32) -> Self {
        debug_assert!(depth > 0);
        let n = depth as usize;
        let mut matrix = vec![0u32; n * n];

        // `pv` is a rounding power factor for smoothing corners. `pv` = 2.0
        // would make the corners completely round.
        const PV: f64 = 4.0;
        let pow_pv: Vec<f64> = (0..n).map(|x| (x as f64).powf(PV)).collect();
        let r = f64::from(depth);
        let coef = 256.0 / r.powf(factor);

        for y in 0..n {
            // The matrix is symmetrical, so each value is computed once and
            // mirrored.
            for x in 0..=y {
                // `v` is the value for the smoothing function.
                let v = if x == 0 {
                    y as f64
                } else {
                    (pow_pv[x] + pow_pv[y]).powf(1.0 / PV)
                };
                // The smoothing function.
                let f = 256.0 - coef * v.powf(factor);
                let alpha = if f > f64::from(OPAQUE_ALPHA) {
                    OPAQUE_ALPHA
                } else if f < f64::from(TRANSPARENT_ALPHA) {
                    TRANSPARENT_ALPHA
                } else {
                    f as u8
                };
                let red = process_color(0, get_red(background), alpha);
                let green = process_color(0, get_green(background), alpha);
                let blue = process_color(0, get_blue(background), alpha);
                let pixel = make_pixel(red, green, blue, get_alpha(background));
                matrix[y * n + x] = pixel;
                matrix[x * n + y] = pixel;
            }
        }
        Self { depth, matrix }
    }

    /// The pixel at column `x` and row `y`. Returns 0 outside the matrix.
    pub fn get_value(&self, x: i32, y: i32) -> u32 {
        // The index is computed in 32 bits, as in the C++.
        let index = (y as u32).wrapping_mul(self.depth).wrapping_add(x as u32) as usize;
        self.matrix.get(index).copied().unwrap_or(0)
    }

    /// The size of the matrix.
    pub fn depth(&self) -> u32 {
        self.depth
    }
}

/// Fills the part of `shadow_rc` that is also inside `clip_rc` with the
/// matrix values.
fn paint_shadow(image: &mut Bitmap, clip_rc: &Rect, shadow_rc: &Rect, matrix: &ShadowMatrix) {
    let draw_rc = intersect_rects(shadow_rc, clip_rc);
    if draw_rc.is_empty() {
        return;
    }
    // The arithmetic is done in 64 bits, so that it cannot overflow.
    let depth = i64::from(matrix.depth());
    let max_index = depth - 1;
    for y in draw_rc.y()..draw_rc.bottom() {
        for x in draw_rc.x()..draw_rc.right() {
            let (x, y) = (i64::from(x), i64::from(y));
            let shadow_x = i64::from(shadow_rc.x());
            let shadow_y = i64::from(shadow_rc.y());
            let shadow_right = i64::from(shadow_rc.right());
            let shadow_bottom = i64::from(shadow_rc.bottom());
            let matrix_x = (depth + shadow_x - x - 1)
                .max(depth - shadow_right + x)
                .clamp(0, max_index);
            let matrix_y = (depth + shadow_y - y - 1)
                .max(depth - shadow_bottom + y)
                .clamp(0, max_index);
            let value = matrix.get_value(matrix_x as i32, matrix_y as i32);
            if let Some(pixel) = image.pixel_mut(x as i32, y as i32) {
                for (dst, src) in pixel.iter_mut().zip(value.to_ne_bytes()) {
                    *dst = src;
                }
            }
        }
    }
}

/// Draws a shadow into `image` with `matrix`. The shadow occupies `shadow_rc`
/// and is cast by `object_rc`, so it is not drawn under the object. Only the
/// part inside `clip_rc` is drawn. Pixels outside the bitmap are skipped.
pub fn draw_shadow(
    image: &mut Bitmap,
    shadow_rc: &Rect,
    object_rc: &Rect,
    clip_rc: &Rect,
    matrix: &ShadowMatrix,
) {
    if shadow_rc == object_rc {
        // Nothing to paint.
        return;
    }

    // Fill the top part.
    let rc = Rect::from_origin_size(
        *shadow_rc.origin(),
        Size::new(
            shadow_rc.width(),
            object_rc.y().saturating_sub(shadow_rc.y()),
        ),
    );
    paint_shadow(image, &intersect_rects(&rc, clip_rc), shadow_rc, matrix);

    // Fill the bottom part.
    let rc = Rect::from_xywh(
        shadow_rc.x(),
        object_rc.bottom(),
        shadow_rc.width(),
        shadow_rc.bottom().saturating_sub(object_rc.bottom()),
    );
    paint_shadow(image, &intersect_rects(&rc, clip_rc), shadow_rc, matrix);

    // Fill the left part.
    let rc = Rect::from_xywh(
        shadow_rc.x(),
        object_rc.y(),
        object_rc.x().saturating_sub(shadow_rc.x()),
        object_rc.height(),
    );
    paint_shadow(image, &intersect_rects(&rc, clip_rc), shadow_rc, matrix);

    // Fill the right part.
    let rc = Rect::from_xywh(
        object_rc.right(),
        object_rc.y(),
        shadow_rc.right().saturating_sub(object_rc.right()),
        object_rc.height(),
    );
    paint_shadow(image, &intersect_rects(&rc, clip_rc), shadow_rc, matrix);
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::skia::ImageInfo;

    const WHITE: u32 = 0xFFFF_FFFF;

    #[test]
    fn process_color_blends() {
        assert_eq!(0, process_color(0, 255, 255));
        assert_eq!(255, process_color(255, 0, 255));
        assert_eq!(127, process_color(0, 255, 128));
        // With alpha 0 only the destination shows.
        assert_eq!(255, process_color(0, 255, 0));
    }

    #[test]
    fn pixel_channels_round_trip() {
        let pixel = make_pixel(1, 2, 3, 4);
        assert_eq!(0x0401_0203, pixel);
        assert_eq!(1, get_red(pixel));
        assert_eq!(2, get_green(pixel));
        assert_eq!(3, get_blue(pixel));
        assert_eq!(4, get_alpha(pixel));
    }

    #[test]
    fn depth_one_is_opaque_black_on_opaque_white() {
        let matrix = ShadowMatrix::new(1, 1.0, WHITE);
        assert_eq!(1, matrix.depth());
        assert_eq!(0xFF00_0000, matrix.get_value(0, 0));
        // Outside the matrix there is no value.
        assert_eq!(0, matrix.get_value(1, 0));
        assert_eq!(0, matrix.get_value(0, -1));
    }

    #[test]
    fn transparent_background_gives_transparent_pixels() {
        let matrix = ShadowMatrix::new(1, 1.0, 0x00FF_FFFF);
        assert_eq!(0x0000_0000, matrix.get_value(0, 0));
    }

    #[test]
    fn depth_two_values_follow_the_smoothing_function() {
        let matrix = ShadowMatrix::new(2, 1.0, WHITE);
        // Corner: fully opaque shadow, which is black.
        assert_eq!(0xFF00_0000, matrix.get_value(0, 0));
        // Alpha 128 gives a gray of 127 on white.
        assert_eq!(0xFF7F_7F7F, matrix.get_value(0, 1));
        assert_eq!(0xFF7F_7F7F, matrix.get_value(1, 0));
        // Alpha 103 gives a gray of 152 on white.
        assert_eq!(0xFF98_9898, matrix.get_value(1, 1));
    }

    #[test]
    fn draw_shadow_paints_around_the_object() {
        let mut image = Bitmap::new(ImageInfo::n32_premul(6, 6)).expect("image is created");
        let matrix = ShadowMatrix::new(1, 1.0, WHITE);
        let shadow = Rect::from_xywh(0, 0, 6, 6);
        let object = Rect::from_xywh(2, 2, 2, 2);
        let clip = Rect::from_xywh(0, 0, 6, 6);
        draw_shadow(&mut image, &shadow, &object, &clip, &matrix);
        // Every pixel of the shadow outside the object has the value of the
        // matrix, which is opaque black here.
        let black = 0xFF00_0000u32.to_ne_bytes();
        assert_eq!(Some(&black[..]), image.pixel(0, 0));
        assert_eq!(Some(&black[..]), image.pixel(5, 5));
        // The object itself is not painted.
        assert_eq!(Some(&[0u8, 0, 0, 0][..]), image.pixel(2, 2));
    }

    #[test]
    fn draw_shadow_with_equal_rects_paints_nothing() {
        let mut image = Bitmap::new(ImageInfo::n32_premul(2, 2)).expect("image is created");
        let matrix = ShadowMatrix::new(1, 1.0, WHITE);
        let rect = Rect::from_xywh(0, 0, 2, 2);
        draw_shadow(&mut image, &rect, &rect, &rect, &matrix);
        assert_eq!(Some(&[0u8, 0, 0, 0][..]), image.pixel(0, 0));
    }
}
