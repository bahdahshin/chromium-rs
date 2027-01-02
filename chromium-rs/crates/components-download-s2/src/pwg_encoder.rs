// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/pwg_encoder/pwg_encoder.h` and `pwg_encoder.cc`.
//!
//! The output is binary PWG raster data, so every encoded result is `Vec<u8>`.

use ui_gfx_s1::geometry::size::Size;

use crate::bitmap_image::BitmapImage;

const BITS_PER_COLOR: u32 = 8;
const COLOR_ORDER: u32 = 0; // chunky.
const RED_COEFFICIENT: u32 = 2125;
const GREEN_COEFFICIENT: u32 = 7154;
const BLUE_COEFFICIENT: u32 = 721;
const COLOR_COEFFICIENT_DENOMINATOR: u32 = 10000;
const PWG_KEYWORD: &[u8] = b"RaS2";
const HEADER_SIZE: usize = 1796;
const HEADER_CUPS_DUPLEX: usize = 272;
const HEADER_CUPS_HW_RESOLUTION_HORIZONTAL: usize = 276;
const HEADER_CUPS_HW_RESOLUTION_VERTICAL: usize = 280;
const HEADER_CUPS_TUMBLE: usize = 368;
const HEADER_CUPS_WIDTH: usize = 372;
const HEADER_CUPS_HEIGHT: usize = 376;
const HEADER_CUPS_BITS_PER_COLOR: usize = 384;
const HEADER_CUPS_BITS_PER_PIXEL: usize = 388;
const HEADER_CUPS_BYTES_PER_LINE: usize = 392;
const HEADER_CUPS_COLOR_ORDER: usize = 396;
const HEADER_CUPS_COLOR_SPACE: usize = 400;
const HEADER_CUPS_NUM_COLORS: usize = 420;
const HEADER_PWG_TOTAL_PAGE_COUNT: usize = 452;
const HEADER_PWG_CROSS_FEED_TRANSFORM: usize = 456;
const HEADER_PWG_FEED_TRANSFORM: usize = 460;
const PWG_MAX_PACKED_ROWS: usize = 256;
const PWG_MAX_PACKED_PIXELS: usize = 128;

/// `PwgHeaderInfo::ColorSpace`. The values are the CUPS colour space codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ColorSpace {
    SGray = 18,
    SRgb = 19,
}

/// `pwg_encoder::PwgHeaderInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PwgHeaderInfo {
    pub dpi: Size,
    pub total_pages: u32,
    pub flipx: bool,
    pub flipy: bool,
    pub color_space: ColorSpace,
    pub duplex: bool,
    pub tumble: bool,
}

impl Default for PwgHeaderInfo {
    fn default() -> Self {
        Self {
            dpi: Size::new(300, 300),
            total_pages: 1,
            flipx: false,
            flipy: false,
            color_space: ColorSpace::SRgb,
            duplex: false,
            tumble: false,
        }
    }
}

/// `pwg_encoder::PwgEncoder`.
pub struct PwgEncoder;

impl PwgEncoder {
    /// `PwgEncoder::GetDocumentHeader()`: the four bytes that start a PWG file.
    pub fn get_document_header() -> Vec<u8> {
        PWG_KEYWORD.to_vec()
    }

    /// `PwgEncoder::EncodePageFromBGRAColorspace()`: the PWG data of one page.
    ///
    /// # Panics
    ///
    /// Panics if the width is too large for the row arithmetic, as the C++
    /// `CHECK` does.
    pub fn encode_page_from_bgra_colorspace(
        image: &BitmapImage,
        pwg_header_info: &PwgHeaderInfo,
    ) -> Vec<u8> {
        let monochrome = pwg_header_info.color_space == ColorSpace::SGray;
        let mut output = encode_page_header(image, pwg_header_info);

        // Ensure no integer overflow.
        assert!(image.size().width() < i32::MAX / i32::from(BitmapImage::channels()));
        let height = usize::try_from(image.size().height()).unwrap_or(0);

        let mut row_number = 0usize;
        while row_number < height {
            let current_row = image.get_row(row_number, pwg_header_info.flipy);
            row_number += 1;
            let mut num_identical_rows = 1usize;
            // We count how many times the current row is repeated.
            while num_identical_rows < PWG_MAX_PACKED_ROWS
                && row_number < height
                && current_row == image.get_row(row_number, pwg_header_info.flipy)
            {
                num_identical_rows += 1;
                row_number += 1;
            }
            output.push((num_identical_rows - 1) as u8);

            // The BGRA colorspace has 32-bit pixels. The bytes of each pixel are
            // read in the native byte order, as the C++ does.
            if pwg_header_info.flipx {
                let reversed: Vec<u32> = current_row.iter().rev().copied().collect();
                encode_row(&reversed, monochrome, &mut output);
            } else {
                encode_row(current_row, monochrome, &mut output);
            }
        }
        output
    }
}

fn put_u32_be(header: &mut [u8], offset: usize, value: u32) {
    if let Some(field) = header.get_mut(offset..offset + 4) {
        field.copy_from_slice(&value.to_be_bytes());
    }
}

fn encode_page_header(image: &BitmapImage, pwg_header_info: &PwgHeaderInfo) -> Vec<u8> {
    let mut header = [0u8; HEADER_SIZE];
    let num_colors: u32 = if pwg_header_info.color_space == ColorSpace::SGray {
        1
    } else {
        3
    };
    let bits_per_pixel = num_colors * BITS_PER_COLOR;
    // C++ unsigned arithmetic wraps; the sizes are written the same way.
    let width = image.size().width() as u32;
    let height = image.size().height() as u32;
    let flip = |flipped: bool| if flipped { u32::MAX } else { 1 };

    put_u32_be(
        &mut header,
        HEADER_CUPS_DUPLEX,
        u32::from(pwg_header_info.duplex),
    );
    put_u32_be(
        &mut header,
        HEADER_CUPS_HW_RESOLUTION_HORIZONTAL,
        pwg_header_info.dpi.width() as u32,
    );
    put_u32_be(
        &mut header,
        HEADER_CUPS_HW_RESOLUTION_VERTICAL,
        pwg_header_info.dpi.height() as u32,
    );
    put_u32_be(
        &mut header,
        HEADER_CUPS_TUMBLE,
        u32::from(pwg_header_info.tumble),
    );
    put_u32_be(&mut header, HEADER_CUPS_WIDTH, width);
    put_u32_be(&mut header, HEADER_CUPS_HEIGHT, height);
    put_u32_be(&mut header, HEADER_CUPS_BITS_PER_COLOR, BITS_PER_COLOR);
    put_u32_be(&mut header, HEADER_CUPS_BITS_PER_PIXEL, bits_per_pixel);
    put_u32_be(
        &mut header,
        HEADER_CUPS_BYTES_PER_LINE,
        bits_per_pixel.wrapping_mul(width).wrapping_add(7) / 8,
    );
    put_u32_be(&mut header, HEADER_CUPS_COLOR_ORDER, COLOR_ORDER);
    put_u32_be(
        &mut header,
        HEADER_CUPS_COLOR_SPACE,
        pwg_header_info.color_space as u32,
    );
    put_u32_be(&mut header, HEADER_CUPS_NUM_COLORS, num_colors);
    put_u32_be(
        &mut header,
        HEADER_PWG_CROSS_FEED_TRANSFORM,
        flip(pwg_header_info.flipx),
    );
    put_u32_be(
        &mut header,
        HEADER_PWG_FEED_TRANSFORM,
        flip(pwg_header_info.flipy),
    );
    put_u32_be(
        &mut header,
        HEADER_PWG_TOTAL_PAGE_COUNT,
        pwg_header_info.total_pages,
    );
    header.to_vec()
}

/// `EncodePixelToRGB`: three bytes, red first.
fn encode_pixel_to_rgb(pixel: u32, output: &mut Vec<u8>) {
    let [b, g, r, _a] = pixel.to_ne_bytes();
    output.extend_from_slice(&[r, g, b]);
}

/// `EncodePixelToMonochrome`: one grey byte, from the weighted channels.
fn encode_pixel_to_monochrome(pixel: u32, output: &mut Vec<u8>) {
    let [b, g, r, _a] = pixel.to_ne_bytes();
    let grey = (u32::from(r) * RED_COEFFICIENT
        + u32::from(g) * GREEN_COEFFICIENT
        + u32::from(b) * BLUE_COEFFICIENT)
        / COLOR_COEFFICIENT_DENOMINATOR;
    output.push(grey as u8);
}

fn encode_pixel(pixel: u32, monochrome: bool, output: &mut Vec<u8>) {
    if monochrome {
        encode_pixel_to_monochrome(pixel, output);
    } else {
        encode_pixel_to_rgb(pixel, output);
    }
}

/// `EncodeRow`: run-length and literal packing of one row, as PWG-raster
/// describes it. The row is already reversed when the image is flipped in x.
fn encode_row(row: &[u32], monochrome: bool, output: &mut Vec<u8>) {
    // According to PWG-raster, a sequence of N identical pixels (up to 128)
    // can be encoded by a byte N-1, followed by the information on that pixel.
    // Any generic sequence of N pixels (up to 129) can be encoded with (signed)
    // byte 1-N, followed by the information on the N pixels.
    let row_end = row.len();
    let mut pos = 0usize;
    while pos < row_end {
        let end = if row_end - pos > PWG_MAX_PACKED_PIXELS {
            pos + PWG_MAX_PACKED_PIXELS
        } else {
            row_end
        };
        let first = row[pos];
        // Counts how many identical pixels (up to 128).
        let mut it = pos + 1;
        while it < end && row[it] == first {
            it += 1;
        }
        if it != pos + 1 {
            // More than one pixel.
            output.push(((it - pos) - 1) as u8);
            encode_pixel(first, monochrome, output);
            pos = it;
        } else {
            // Finds how many pixels there are, each different from the previous
            // one. Even if sequences of different pixels can contain 129 pixels,
            // the sequence is limited to 128 because some decoders do not manage
            // it correctly.
            while it < end && row[it] != row[it - 1] {
                it += 1;
            }
            // Ignores the last pixel of the sequence if it is followed by an
            // identical pixel: it is better as the start of a new run.
            if it != row_end && row[it] == row[it - 1] {
                it -= 1;
            }
            output.push((1i64 - (it - pos) as i64) as u8);
            while pos != it {
                encode_pixel(row[pos], monochrome, output);
                pos += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crypto_s1::reference::{digest, Alg};

    use super::*;

    #[test]
    fn document_header_is_the_keyword() {
        assert_eq!(PwgEncoder::get_document_header(), b"RaS2".to_vec());
    }

    #[test]
    fn default_header_info_matches_cpp() {
        let info = PwgHeaderInfo::default();
        assert_eq!(info.dpi, Size::new(300, 300));
        assert_eq!(info.total_pages, 1);
        assert!(!info.flipx);
        assert!(!info.flipy);
        assert_eq!(info.color_space, ColorSpace::SRgb);
        assert!(!info.duplex);
        assert!(!info.tumble);
    }

    #[test]
    fn color_space_codes_match_cpp() {
        assert_eq!(ColorSpace::SGray as u32, 18);
        assert_eq!(ColorSpace::SRgb as u32, 19);
    }

    const RASTER_WIDTH: i32 = 612;
    const RASTER_HEIGHT: i32 = 792;
    const RASTER_DPI: i32 = 72;

    /// `MakeSampleBitmap()` of the C++ test.
    fn make_sample_bitmap() -> BitmapImage {
        let mut image = BitmapImage::new(Size::new(RASTER_WIDTH, RASTER_HEIGHT));
        let width = RASTER_WIDTH as usize;
        let pixels = image.pixels();
        for pixel in pixels.iter_mut() {
            *pixel = 0xFFFFFF;
        }
        for i in 0..width {
            for j in 200..300 {
                let red = (i as u32 * 255) / RASTER_WIDTH as u32;
                pixels[j * width + i] = red << 16;
            }
        }
        // To test run length encoding.
        for i in 0..width {
            for j in 400..500 {
                pixels[j * width + i] = if (i / 40) % 2 == 0 { 255 << 8 } else { 255 };
            }
        }
        image
    }

    /// The upper-case hex of a SHA-1 digest, as `base::HexEncode` writes it.
    fn sha1_hex(data: &[u8]) -> String {
        digest(Alg::Sha1, data)
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect()
    }

    /// `PwgRasterTest.Encode`.
    #[test]
    fn pwg_raster_encode() {
        let image = make_sample_bitmap();
        let mut header_info = PwgHeaderInfo {
            dpi: Size::new(RASTER_DPI, RASTER_DPI),
            ..PwgHeaderInfo::default()
        };
        // Encode in colour by default.
        let mut output = PwgEncoder::get_document_header();
        output.extend(PwgEncoder::encode_page_from_bgra_colorspace(
            &image,
            &header_info,
        ));
        assert_eq!(output.len(), 2970);
        assert_eq!(
            sha1_hex(&output),
            "4AD7442998C8FEAE94BC9C8B177A7C94766CC9FB"
        );

        // Encode again in monochrome.
        header_info.color_space = ColorSpace::SGray;
        let mut output = PwgEncoder::get_document_header();
        output.extend(PwgEncoder::encode_page_from_bgra_colorspace(
            &image,
            &header_info,
        ));
        assert_eq!(output.len(), 2388);
        assert_eq!(
            sha1_hex(&output),
            "4E718B0A69AC26A366A2E23AE1ECA6055079A1FF"
        );
    }

    /// `PwgEncoderFuzzTest.EncodeDoesNotCrash`, with a fixed sequence of inputs
    /// in place of the fuzzer's random ones.
    #[test]
    fn encode_does_not_crash() {
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..200u32 {
            let width = (next() % 40) as i32;
            let height = (next() % 40) as i32;
            let mut image = BitmapImage::new(Size::new(width, height));
            for pixel in image.pixels().iter_mut() {
                // A few values make runs of equal pixels, which the encoder packs.
                *pixel = if round % 2 == 0 {
                    next() as u32
                } else {
                    (next() % 3) as u32
                };
            }
            let header_info = PwgHeaderInfo {
                dpi: Size::new((next() % 2400) as i32, (next() % 2400) as i32),
                total_pages: next() as u32,
                flipx: next() % 2 == 0,
                flipy: next() % 2 == 0,
                color_space: if next() % 2 == 0 {
                    ColorSpace::SGray
                } else {
                    ColorSpace::SRgb
                },
                duplex: next() % 2 == 0,
                tumble: next() % 2 == 0,
            };
            let output = PwgEncoder::encode_page_from_bgra_colorspace(&image, &header_info);
            assert!(output.len() >= HEADER_SIZE);
        }
    }
}
