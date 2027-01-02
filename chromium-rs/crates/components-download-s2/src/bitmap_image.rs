// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/pwg_encoder/bitmap_image.h` and `bitmap_image.cc`.

use ui_gfx_s1::geometry::size::Size;

/// `pwg_encoder::BitmapImage`: a raster of 32-bit pixels, four channels each.
/// The pixels are zero-filled; the C++ leaves them uninitialized.
#[derive(Debug)]
pub struct BitmapImage {
    size: Size,
    data: Vec<u32>,
}

impl BitmapImage {
    /// `BitmapImage::channels()`.
    pub const fn channels() -> u8 {
        4
    }

    /// Creates an image of `size`.
    ///
    /// # Panics
    ///
    /// Panics if the width or the height is negative, or if the area does not
    /// fit in memory, as the C++ `CHECK` in `GetArea()` does.
    pub fn new(size: Size) -> Self {
        let area = size
            .get_checked_area()
            .and_then(|area| usize::try_from(area).ok());
        let (Some(area), true) = (area, size.width() >= 0 && size.height() >= 0) else {
            panic!("BitmapImage size must be non-negative and fit in memory");
        };
        Self {
            size,
            data: vec![0; area],
        }
    }

    /// `BitmapImage::size()`.
    pub fn size(&self) -> &Size {
        &self.size
    }

    /// `BitmapImage::pixels()`: every pixel, in rows from the top.
    pub fn pixels(&mut self) -> &mut [u32] {
        &mut self.data
    }

    /// `BitmapImage::GetRow()`: one row of pixels. With `flip_y` the rows are
    /// counted from the bottom.
    ///
    /// # Panics
    ///
    /// Panics if the row is outside the image, as the C++ `subspan` CHECKs.
    pub fn get_row(&self, row: usize, flip_y: bool) -> &[u32] {
        let width = usize::try_from(self.size.width()).unwrap_or(0);
        let height = usize::try_from(self.size.height()).unwrap_or(0);
        let actual_row = if flip_y {
            // The C++ computes `height - 1 - row` in unsigned arithmetic, which
            // wraps for a row past the bottom; the range check below rejects it.
            height.wrapping_sub(1).wrapping_sub(row)
        } else {
            row
        };
        let range = actual_row
            .checked_mul(width)
            .and_then(|start| start.checked_add(width).map(|end| start..end));
        let Some(pixels) = range.and_then(|r| self.data.get(r)) else {
            panic!("row {row} is outside the image");
        };
        pixels
    }
}

const _: () = assert!(
    BitmapImage::channels() as usize * std::mem::size_of::<u8>() == std::mem::size_of::<u32>(),
    "Underlying storage type of `BitmapImage` is conceptually tied to the raster being 4 channels"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_is_four() {
        assert_eq!(BitmapImage::channels(), 4);
    }

    #[test]
    fn rows_are_read_from_the_top_or_the_bottom() {
        let mut image = BitmapImage::new(Size::new(2, 3));
        for (i, pixel) in image.pixels().iter_mut().enumerate() {
            *pixel = i as u32;
        }
        assert_eq!(image.get_row(0, false), &[0, 1]);
        assert_eq!(image.get_row(2, false), &[4, 5]);
        assert_eq!(image.get_row(0, true), &[4, 5]);
        assert_eq!(image.get_row(2, true), &[0, 1]);
    }

    #[test]
    #[should_panic]
    fn row_past_the_bottom_panics() {
        let image = BitmapImage::new(Size::new(2, 3));
        let _ = image.get_row(3, false);
    }

    #[test]
    #[should_panic]
    fn flipped_row_past_the_bottom_panics() {
        let image = BitmapImage::new(Size::new(2, 3));
        let _ = image.get_row(usize::MAX, true);
    }

    #[test]
    fn empty_image_has_no_pixels() {
        let mut image = BitmapImage::new(Size::new(0, 5));
        assert!(image.pixels().is_empty());
        assert!(image.get_row(0, false).is_empty());
        assert_eq!(image.size().width(), 0);
    }

    #[test]
    #[should_panic]
    fn area_that_overflows_int_panics() {
        let _ = BitmapImage::new(Size::new(i32::MAX, 2));
    }
}
