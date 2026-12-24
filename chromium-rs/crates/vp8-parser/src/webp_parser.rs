// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Lightweight WebP container parser for simple (non-extended) lossy images.
//!
//! Ported from `media/parsers/webp_parser.{h,cc}`. See the WebP container
//! specification:
//! <https://developers.google.com/speed/webp/docs/riff_container>
//!
//! See the crate documentation for differences.

use crate::vp8_parser::{FrameHeader, Vp8Parser};
use crate::Cursor;

/// Offset of the RIFF file size field.
const FILE_SIZE_POSITION: usize = 4;
/// Offset where the WebP image data begins, after `RIFF` and the size.
const WEBP_FILE_BEGIN_POSITION: usize = 8;
/// Offset of the VP8 chunk size field.
const VP8_FRAME_SIZE_POSITION: usize = 16;
/// Bytes from the start of the file to the end of the VP8 chunk size field,
/// after the RIFF size (`WEBP` plus `VP8 ` plus the chunk size).
const WEBP_FILE_HEADER_BYTE_SIZE: usize = 12;
/// Bytes before the VP8 frame payload: RIFF header plus VP8 chunk header.
const WEBP_FILE_AND_VP8_CHUNK_HEADER_SIZE: usize = 20;
/// Largest allowed RIFF file size: 2^32 - 10, per the WebP specification.
const MAX_WEBP_FILE_SIZE: u32 = u32::MAX - 9;

const RIFF_HEADER: &[u8] = b"RIFF";
const LOSSY_HEADER: &[u8] = b"WEBPVP8 ";

/// Returns true if `encoded_data` starts with a simple (non-extended) lossy
/// WebP header. Returns false otherwise, including for data shorter than the
/// headers.
pub fn is_lossy_webp_image(encoded_data: &[u8]) -> bool {
    if encoded_data.len() < WEBP_FILE_AND_VP8_CHUNK_HEADER_SIZE {
        return false;
    }
    encoded_data.get(..RIFF_HEADER.len()) == Some(RIFF_HEADER)
        && encoded_data.get(WEBP_FILE_BEGIN_POSITION..WEBP_FILE_BEGIN_POSITION + LOSSY_HEADER.len())
            == Some(LOSSY_HEADER)
}

/// Parses a simple (non-extended) lossy WebP image and returns the header of
/// the VP8 frame it contains. Returns `None` if the image is not a lossy WebP
/// or if its sizes are inconsistent.
pub fn parse_webp_image(encoded_data: &[u8]) -> Option<FrameHeader> {
    if !is_lossy_webp_image(encoded_data) {
        return None;
    }

    // The RIFF file size counts the bytes after the size field itself.
    let file_size = read_u32_le(encoded_data, FILE_SIZE_POSITION)?;

    // The WebP specification requires an even file size.
    if file_size % 2 != 0 {
        return None;
    }
    if file_size > MAX_WEBP_FILE_SIZE {
        return None;
    }

    // The size in the header must match the data that was provided.
    let file_size = usize::try_from(file_size).ok()?;
    if file_size != encoded_data.len().checked_sub(WEBP_FILE_BEGIN_POSITION)? {
        return None;
    }

    let vp8_frame_size = read_u32_le(encoded_data, VP8_FRAME_SIZE_POSITION)?;
    let vp8_frame_size = usize::try_from(vp8_frame_size).ok()?;

    // The VP8 chunk must fit inside the RIFF payload.
    if file_size.checked_sub(WEBP_FILE_HEADER_BYTE_SIZE)? < vp8_frame_size {
        return None;
    }

    // Chunks are padded to an even size.
    let vp8_padded_frame_size = vp8_frame_size + (vp8_frame_size & 1);
    if encoded_data
        .len()
        .checked_sub(WEBP_FILE_AND_VP8_CHUNK_HEADER_SIZE)?
        != vp8_padded_frame_size
    {
        return None;
    }

    // An odd-sized chunk has a padding byte, which must be zero.
    if vp8_frame_size % 2 == 1 && encoded_data.last() != Some(&0) {
        return None;
    }

    let payload_end = WEBP_FILE_AND_VP8_CHUNK_HEADER_SIZE.checked_add(vp8_frame_size)?;
    let payload = encoded_data.get(WEBP_FILE_AND_VP8_CHUNK_HEADER_SIZE..payload_end)?;
    Vp8Parser::new().parse_frame(payload).ok()
}

/// Reads a little-endian `u32` at `offset`.
fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let mut cursor = Cursor::new(bytes.get(offset..)?);
    Some(u32::from_le_bytes(cursor.take()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    // clang-format off
    const LOSSY_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0x0c, 0x00, 0x00, 0x00, // == 12 (little endian)
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x00, 0x00, 0x00, 0x00, // == 0
    ];

    const LOSSLESS_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0x0c, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P', b'V', b'P', b'8',
        b'L', 0x00, 0x00, 0x00, 0x00,
    ];

    const EXTENDED_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0x0c, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P', b'V', b'P', b'8',
        b'X', 0x00, 0x00, 0x00, 0x00,
    ];

    const UNKNOWN_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0x0c, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P', b'V', b'P', b'8',
        b'~', 0x00, 0x00, 0x00, 0x00,
    ];

    const INVALID_RIFF_WEBP_FILE_HEADER: [u8; 20] = [
        b'X', b'I', b'F', b'F', 0x0c, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P', b'V', b'P', b'8',
        b' ', 0x00, 0x00, 0x00, 0x00,
    ];

    const INVALID_ODD_FILE_SIZE_IN_WEBP_FILE_HEADER: [u8; 21] = [
        b'R', b'I', b'F', b'F', 0x0d, 0x00, 0x00, 0x00, // == 13 (Invalid: should be even)
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x00, 0x00, 0x00, 0x00, 0x00,
    ];

    const INVALID_LARGER_THAN_LIMIT_FILE_SIZE_IN_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0xfe, 0xff, 0xff,
        0xff, // == 2^32 - 2 (Invalid: should be <= 2^32 - 10)
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x00, 0x00, 0x00, 0x00,
    ];

    const INVALID_LARGER_FILE_SIZE_IN_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0x10, 0x00, 0x00, 0x00, // == 16 (Invalid: should be 12)
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x00, 0x00, 0x00, 0x00,
    ];

    const INVALID_KEY_FRAME_SIZE_IN_WEBP_FILE_HEADER: [u8; 20] = [
        b'R', b'I', b'F', b'F', 0x0c, 0x00, 0x00, 0x00, // == 12
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0xc8, 0x00, 0x00,
        0x00, // == 200 (Invalid: should be 0)
    ];

    const MISMATCHING_ODD_VP8_FRAME_SIZE_AND_DATA_SIZE: [u8; 26] = [
        b'R', b'I', b'F', b'F', 0x12, 0x00, 0x00, 0x00, // == 18
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x03, 0x00, 0x00, 0x00, // == 3
        0x11, 0xa0, 0x23, 0x00, // Valid padding byte
        0xfa, 0xcc, // Should not exist.
    ];

    const MISMATCHING_EVEN_VP8_FRAME_SIZE_AND_DATA_SIZE: [u8; 26] = [
        b'R', b'I', b'F', b'F', 0x12, 0x00, 0x00, 0x00, // == 18
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x04, 0x00, 0x00, 0x00, // == 4
        0x11, 0xa0, 0x23, 0x12, 0xfc, 0xcd, // Should not exist.
    ];

    const INVALID_PADDING_BYTE_IN_VP8_DATA_CHUNK: [u8; 24] = [
        b'R', b'I', b'F', b'F', 0x10, 0x00, 0x00, 0x00, // == 16
        b'W', b'E', b'B', b'P', b'V', b'P', b'8', b' ', 0x03, 0x00, 0x00, 0x00, // == 3
        0x11, 0xa0, 0x23, 0xff, // Invalid: last byte should be 0
    ];
    // clang-format on

    // A simple lossy image from the Chromium test data, 3000x3000 pixels.
    const RED_GREEN_GRADIENT_LOSSY: &[u8] =
        include_bytes!("../tests/data/red_green_gradient_lossy.webp");
    // An extended (VP8X) image from the Chromium test data.
    const BOUNCY_BALL: &[u8] = include_bytes!("../tests/data/bouncy_ball.webp");

    #[test]
    fn webp_image_file_validator() {
        // Only lossy WebP formats pass.
        assert!(is_lossy_webp_image(&LOSSY_WEBP_FILE_HEADER));

        // Lossless, extended, and unknown WebP formats fail.
        assert!(!is_lossy_webp_image(&LOSSLESS_WEBP_FILE_HEADER));
        assert!(!is_lossy_webp_image(&EXTENDED_WEBP_FILE_HEADER));
        assert!(!is_lossy_webp_image(&UNKNOWN_WEBP_FILE_HEADER));

        // Invalid RIFF headers and sizes fail.
        assert!(!is_lossy_webp_image(&INVALID_RIFF_WEBP_FILE_HEADER));
        assert!(!is_lossy_webp_image(&LOSSY_WEBP_FILE_HEADER[..15]));
    }

    #[test]
    fn parse_lossy_webp() {
        let header = parse_webp_image(RED_GREEN_GRADIENT_LOSSY).unwrap();

        assert!(header.is_keyframe());
        assert!(header.frame_size > 0);
        // Original image is 3000x3000.
        assert_eq!(header.width, 3000);
        assert_eq!(header.height, 3000);
    }

    #[test]
    fn parse_lossless_webp() {
        // The C++ test reads a 2.5 MB lossless file. This uses the header of
        // that file instead, which is enough to take the same rejection path.
        assert!(parse_webp_image(&LOSSLESS_WEBP_FILE_HEADER).is_none());
    }

    #[test]
    fn parse_extended_webp() {
        // Should fail because the WebP parser does not parse extended images.
        assert!(parse_webp_image(BOUNCY_BALL).is_none());
    }

    #[test]
    fn parse_webp_with_unknown_format() {
        // Should fail when the specifier byte at position 16 holds anything but ' '.
        assert!(parse_webp_image(&UNKNOWN_WEBP_FILE_HEADER).is_none());
    }

    #[test]
    fn parse_webp_with_invalid_headers() {
        assert!(parse_webp_image(&INVALID_RIFF_WEBP_FILE_HEADER).is_none());
        // Shorter than the 20-byte header, so the size is invalid.
        assert!(parse_webp_image(&LOSSY_WEBP_FILE_HEADER[..15]).is_none());
    }

    #[test]
    fn parse_webp_with_invalid_odd_size_in_header() {
        assert!(parse_webp_image(&INVALID_ODD_FILE_SIZE_IN_WEBP_FILE_HEADER).is_none());
    }

    #[test]
    fn parse_webp_with_invalid_larger_than_limit_size_in_header() {
        assert!(
            parse_webp_image(&INVALID_LARGER_THAN_LIMIT_FILE_SIZE_IN_WEBP_FILE_HEADER).is_none()
        );
    }

    #[test]
    fn parse_webp_with_invalid_file_size_in_header() {
        assert!(parse_webp_image(&INVALID_LARGER_FILE_SIZE_IN_WEBP_FILE_HEADER).is_none());
    }

    #[test]
    fn parse_webp_with_empty_vp8_key_frame_and_incorrect_key_frame_size() {
        // The VP8 chunk size is larger than the data that follows.
        assert!(parse_webp_image(&INVALID_KEY_FRAME_SIZE_IN_WEBP_FILE_HEADER).is_none());
    }

    #[test]
    fn parse_webp_with_mismatching_vp8_frame_and_data_size() {
        assert!(parse_webp_image(&MISMATCHING_ODD_VP8_FRAME_SIZE_AND_DATA_SIZE).is_none());
        assert!(parse_webp_image(&MISMATCHING_EVEN_VP8_FRAME_SIZE_AND_DATA_SIZE).is_none());
    }

    #[test]
    fn parse_webp_with_invalid_padding_byte_in_vp8_data_chunk() {
        assert!(parse_webp_image(&INVALID_PADDING_BYTE_IN_VP8_DATA_CHUNK).is_none());
    }

    #[test]
    fn parse_webp_with_empty_vp8_key_frame() {
        // The VP8 parser gets a chunk of size 0.
        assert!(parse_webp_image(&LOSSY_WEBP_FILE_HEADER).is_none());
    }
}
