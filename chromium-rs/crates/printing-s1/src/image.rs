// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/image.h` and `.cc`.

use ui_gfx_s1::geometry::Size;

/// Lightweight raw-bitmap management. The image, once initialized, is immutable.
/// The only purpose is testing image contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Pixel dimensions of the image.
    size: Size,
    /// Length of a line in bytes.
    row_length: i32,
    /// Actual bitmap data in arrays of RGBAs (so when loaded as u32 in native
    /// byte order, it's 0xABGR).
    data: Vec<u8>,
}

impl Image {
    /// Creates an image from raw ARGB pixel data, 32 bits per pixel.
    pub fn new(size: Size, line_stride: i32, buffer: Vec<u8>) -> Self {
        Self {
            size,
            row_length: line_stride,
            data: buffer,
        }
    }

    pub fn size(&self) -> &Size {
        &self.size
    }

    /// Returns the 0x0RGB value of the pixel at the given location.
    pub fn color(&self, color: u32) -> u32 {
        color & 0xFFFFFF // Strip out alpha channel.
    }

    /// Returns the 0x0RGB value of the pixel at `(x, y)`.
    ///
    /// # Panics
    ///
    /// Panics if the location is outside the image, or if the line length or
    /// the buffer do not hold the pixels, as the C++ `CHECK`s do.
    pub fn pixel_at(&self, x: i32, y: i32) -> u32 {
        assert!(x >= 0 && x < self.size.width());
        assert!(y >= 0 && y < self.size.height());
        let row_length = usize::try_from(self.row_length).unwrap_or(0);
        assert!(row_length > 0 && row_length % 4 == 0);
        let row_start = (y as usize).checked_mul(row_length);
        let row_end = row_start.and_then(|start| start.checked_add(row_length));
        let row = match (row_start, row_end) {
            (Some(start), Some(end)) => self.data.get(start..end),
            _ => None,
        };
        let row = row.unwrap_or_default();
        assert!(!row.is_empty());
        // The row holds `row_length / 4` pixels, and `x` must be one of them.
        assert!((x as usize) < row_length / 4);
        let offset = (x as usize) * 4;
        let pixel = row.get(offset..offset + 4).unwrap_or_default();
        let bytes: [u8; 4] = match pixel.try_into() {
            Ok(bytes) => bytes,
            Err(_) => panic!("pixel outside the row"),
        };
        self.color(u32::from_ne_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_at_strips_alpha() {
        // A 2x2 image with a line stride of 8 bytes. The alpha bytes are set.
        let mut data = Vec::new();
        for pixel in [0xFF11_2233u32, 0x0044_5566, 0x8077_8899, 0x00AA_BBCC] {
            data.extend_from_slice(&pixel.to_ne_bytes());
        }
        let image = Image::new(Size::new(2, 2), 8, data);
        assert_eq!(image.size(), &Size::new(2, 2));
        assert_eq!(image.pixel_at(0, 0), 0x11_2233);
        assert_eq!(image.pixel_at(1, 0), 0x44_5566);
        assert_eq!(image.pixel_at(0, 1), 0x77_8899);
        assert_eq!(image.pixel_at(1, 1), 0xAA_BBCC);
        assert_eq!(image.color(0xFF00_0001), 1);
    }
}
