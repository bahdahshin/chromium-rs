// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/browser/image_visual_diff.{h,cc}`.
//!
//! `CheckImageDiffMoreThanTenPercent` tells whether two bitmaps differ by more
//! than 10 percent. The comparison runs on a background thread, as the C++
//! posts it to the thread pool, and the callback runs on the task queue of the
//! caller, through a [`RemotePoster`].
//!
//! Differences from the C++: `SkBitmap::getColor` is ported for the color types
//! `BGRA_8888` (the N32 type), `RGBA_8888`, `Alpha_8` and `Gray_8`. The
//! unpremultiplication of `BGRA_8888` and `RGBA_8888` pixels rounds to the
//! nearest value, where Skia uses a table. For any other color type the pixel
//! cannot be read, and the two bitmaps are reported as different.

use std::thread;

use chromium_base::task::RemotePoster;
use third_party_api::skia::{
    color_get_a, color_get_b, color_get_g, color_get_r, color_set_argb, Bitmap, Color, ColorType,
};

/// `SkBitmap::getColor(x, y)`: the color of one pixel, not premultiplied.
/// `None` for a color type that is not ported, or a pixel outside the bitmap.
fn get_color(bitmap: &Bitmap, x: i32, y: i32) -> Option<Color> {
    let pixel = bitmap.pixel(x, y)?;
    match bitmap.info().color_type {
        // The bytes are blue, green, red, alpha, premultiplied.
        ColorType::BGRA_8888 => match pixel {
            [b, g, r, a] => Some(unpremultiply(*a, *r, *g, *b)),
            _ => None,
        },
        // The bytes are red, green, blue, alpha, premultiplied.
        ColorType::RGBA_8888 => match pixel {
            [r, g, b, a] => Some(unpremultiply(*a, *r, *g, *b)),
            _ => None,
        },
        // Gray is the same value in the three color channels, with full alpha.
        ColorType::Gray_8 => match pixel {
            [v] => Some(color_set_argb(0xff, *v, *v, *v)),
            _ => None,
        },
        // Alpha only: the color is black.
        ColorType::Alpha_8 => match pixel {
            [a] => Some(color_set_argb(*a, 0, 0, 0)),
            _ => None,
        },
        _ => None,
    }
}

/// Converts a premultiplied color to the color that `SkColor` holds. The color
/// channels are rounded to the nearest value.
fn unpremultiply(a: u8, r: u8, g: u8, b: u8) -> Color {
    if a == 0xff {
        return color_set_argb(a, r, g, b);
    }
    if a == 0 {
        return color_set_argb(0, 0, 0, 0);
    }
    let channel = |c: u8| -> u8 {
        let value = (u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a);
        value.min(255) as u8
    };
    color_set_argb(a, channel(r), channel(g), channel(b))
}

/// `ColorPercentDiff(color1, color2)`: the mean of the differences of the four
/// channels, each from 0 to 1.
fn color_percent_diff(color1: Color, color2: Color) -> f32 {
    let channel_diff = |c1: u8, c2: u8| -> f32 { (f32::from(c1) - f32::from(c2)).abs() / 255.0 };
    let diff_red = channel_diff(color_get_r(color1), color_get_r(color2));
    let diff_green = channel_diff(color_get_g(color1), color_get_g(color2));
    let diff_blue = channel_diff(color_get_b(color1), color_get_b(color2));
    let diff_alpha = channel_diff(color_get_a(color1), color_get_a(color2));
    (diff_red + diff_green + diff_blue + diff_alpha) / 4.0
}

/// `HasMoreThanTenPercentImageDiffSync(before, after)`.
fn has_more_than_ten_percent_image_diff_sync(before: &Bitmap, after: &Bitmap) -> bool {
    let before_empty = before.info().is_empty();
    let after_empty = after.info().is_empty();
    if before_empty && after_empty {
        return false;
    }
    if before_empty || after_empty {
        return true;
    }
    if before.width() != after.width() || before.height() != after.height() {
        return true;
    }
    if before.info().color_type != after.info().color_type {
        return true;
    }

    let mut difference: f32 = 0.0;
    let num_pixels = before.height() as f32 * before.width() as f32;
    if num_pixels == 0.0 {
        return false;
    }
    // 10% of the total pixels that form the image.
    let max_allowed_pixel_difference = 0.10_f32 * num_pixels;

    for y in 0..before.height() {
        for x in 0..before.width() {
            let (Some(before_color), Some(after_color)) =
                (get_color(before, x, y), get_color(after, x, y))
            else {
                // The color type is not ported: the pixels cannot be compared.
                return true;
            };
            difference += color_percent_diff(before_color, after_color);
            if difference >= max_allowed_pixel_difference {
                return true;
            }
        }
    }
    false
}

/// `web_app::CheckImageDiffMoreThanTenPercent(before, after, callback)`. The
/// comparison runs on a background thread. `callback` runs on the task queue of
/// `poster`, with the answer.
pub fn check_image_diff_more_than_ten_percent(
    before: Bitmap,
    after: Bitmap,
    poster: RemotePoster,
    callback: Box<dyn FnOnce(bool) + Send>,
) {
    thread::spawn(move || {
        let more_than_ten_percent = has_more_than_ten_percent_image_diff_sync(&before, &after);
        // The reply does not run when the task queue is gone, as in C++.
        poster.post(move || callback(more_than_ten_percent));
    });
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use chromium_base::task::TaskQueue;
    use third_party_api::skia::{color_set_rgb, ImageInfo};

    use super::*;

    const SK_COLOR_BLACK: Color = 0xff00_0000;
    const SK_COLOR_WHITE: Color = 0xffff_ffff;
    const SK_COLOR_RED: Color = 0xffff_0000;

    /// `CreateBitmap(width, height, color)`: an N32 bitmap erased to `color`.
    fn create_bitmap(width: i32, height: i32, color: Color) -> Bitmap {
        let Some(mut bitmap) = Bitmap::new(ImageInfo::n32_premul(width, height)) else {
            panic!("the test bitmap cannot be allocated");
        };
        erase_area(&mut bitmap, 0, 0, width, height, color);
        bitmap
    }

    /// `SkBitmap::eraseArea(rect, color)` for an N32 bitmap with opaque colors.
    fn erase_area(bitmap: &mut Bitmap, x0: i32, y0: i32, width: i32, height: i32, color: Color) {
        let row_bytes = bitmap.row_bytes();
        let bitmap_width = bitmap.width();
        let pixels = bitmap.pixels_mut();
        let bytes = [
            color_get_b(color),
            color_get_g(color),
            color_get_r(color),
            color_get_a(color),
        ];
        for y in y0..y0 + height {
            for x in x0..x0 + width {
                if x < 0 || y < 0 || x >= bitmap_width {
                    continue;
                }
                let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                    continue;
                };
                let start = y * row_bytes + x * 4;
                if let Some(pixel) = pixels.get_mut(start..start + 4) {
                    pixel.copy_from_slice(&bytes);
                }
            }
        }
    }

    /// `IsImageDiffMoreThanTenPercent(before, after)`: runs the check and waits
    /// for the callback on the task queue.
    fn is_image_diff_more_than_ten_percent(before: Bitmap, after: Bitmap) -> bool {
        let queue = TaskQueue::default();
        let (sender, receiver) = mpsc::channel();
        check_image_diff_more_than_ten_percent(
            before,
            after,
            queue.remote_poster(),
            Box::new(move |diff| {
                let _ = sender.send(diff);
            }),
        );
        assert!(queue.run_until_remote_task(Duration::from_secs(30)));
        match receiver.try_recv() {
            Ok(diff) => diff,
            Err(error) => panic!("the callback did not run: {error:?}"),
        }
    }

    const WIDTH: i32 = 100;
    const HEIGHT: i32 = 100;

    #[test]
    fn null_image_diff() {
        assert!(!is_image_diff_more_than_ten_percent(
            Bitmap::default(),
            Bitmap::default()
        ));
        let bitmap1 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        assert!(is_image_diff_more_than_ten_percent(
            bitmap1,
            Bitmap::default()
        ));
    }

    #[test]
    fn two_identical_image_diff() {
        let bitmap1 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        let bitmap2 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        assert!(!is_image_diff_more_than_ten_percent(bitmap1, bitmap2));
    }

    #[test]
    fn image_with_more_than_ten_percent_image_diff() {
        let bitmap1 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        let bitmap2 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_WHITE);
        assert!(is_image_diff_more_than_ten_percent(bitmap1, bitmap2));
    }

    #[test]
    fn image_with_less_than_ten_percent_image_diff() {
        let bitmap1 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        let mut bitmap2 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        // To achieve less than 10% difference, change fewer than 1334 pixels. Change
        // the first 13 rows. 13 rows * 100 columns = 1300 pixels. 1300 pixels * 0.75
        // diff/pixel = 975 total difference sum. Percentage = 100 * 975 / 10000
        // = 9.75, which is < 10%.
        erase_area(&mut bitmap2, 0, 0, WIDTH, 13, SK_COLOR_WHITE);
        assert!(!is_image_diff_more_than_ten_percent(bitmap1, bitmap2));
    }

    #[test]
    fn black_image_compared_with_colored_image_diff() {
        let bitmap1 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_BLACK);
        let bitmap2 = create_bitmap(WIDTH, HEIGHT, SK_COLOR_RED);
        assert!(is_image_diff_more_than_ten_percent(bitmap1, bitmap2));
    }

    #[test]
    fn color_percent_diff_of_opaque_colors() {
        // Black against white: the three color channels differ by the whole range,
        // and the alpha channels are equal, so the mean is 3 / 4.
        assert_eq!(color_percent_diff(SK_COLOR_BLACK, SK_COLOR_WHITE), 0.75);
        assert_eq!(
            color_percent_diff(color_set_rgb(1, 2, 3), color_set_rgb(1, 2, 3)),
            0.0
        );
    }
}
