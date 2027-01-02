// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/qr_code_generator/dino_image.h`: the bitmaps of the
//! dinosaur that is drawn in the middle of a QR code. Each row is
//! `DINO_WIDTH_BYTES` bytes, most significant bit first.

/// `dino_image::kDinoWidth`.
pub const DINO_WIDTH: usize = 20;
/// `dino_image::kDinoHeight`.
pub const DINO_HEIGHT: usize = 22;
/// `dino_image::kDinoHeadHeight`.
pub const DINO_HEAD_HEIGHT: usize = 8;
/// `dino_image::kDinoBodyHeight`.
pub const DINO_BODY_HEIGHT: usize = DINO_HEIGHT - DINO_HEAD_HEIGHT;
/// `dino_image::kDinoWidthBytes`.
pub const DINO_WIDTH_BYTES: usize = DINO_WIDTH.div_ceil(8);

/// `dino_image::kDinoHeadRight`. The head of the dinosaur, facing right.
pub const DINO_HEAD_RIGHT: [u8; DINO_WIDTH_BYTES * DINO_HEAD_HEIGHT] = [
    0b00000000, 0b00011111, 0b11100000, 0b00000000, 0b00111111, 0b11110000, 0b00000000, 0b00110111,
    0b11110000, 0b00000000, 0b00111111, 0b11110000, 0b00000000, 0b00111111, 0b11110000, 0b00000000,
    0b00111111, 0b11110000, 0b00000000, 0b00111110, 0b00000000, 0b00000000, 0b00111111, 0b11000000,
];

/// `dino_image::kDinoHeadLeft`. The head of the dinosaur, facing left.
pub const DINO_HEAD_LEFT: [u8; DINO_WIDTH_BYTES * DINO_HEAD_HEIGHT] = [
    0b00000111, 0b11111000, 0b00000000, 0b00001111, 0b11111100, 0b00000000, 0b00001111, 0b11101100,
    0b00000000, 0b00001111, 0b11111100, 0b00000000, 0b00001111, 0b11111100, 0b00000000, 0b00001111,
    0b11111100, 0b00000000, 0b00000000, 0b01111100, 0b00000000, 0b00000011, 0b11111100, 0b00000000,
];

/// `dino_image::kDinoBody`. The body of the dinosaur.
pub const DINO_BODY: [u8; DINO_WIDTH_BYTES * DINO_BODY_HEIGHT] = [
    0b10000000, 0b01111100, 0b00000000, 0b10000001, 0b11111100, 0b00000000, 0b11000011, 0b11111111,
    0b00000000, 0b11100111, 0b11111101, 0b00000000, 0b11111111, 0b11111100, 0b00000000, 0b11111111,
    0b11111100, 0b00000000, 0b01111111, 0b11111000, 0b00000000, 0b00111111, 0b11111000, 0b00000000,
    0b00011111, 0b11110000, 0b00000000, 0b00001111, 0b11100000, 0b00000000, 0b00000111, 0b01100000,
    0b00000000, 0b00000110, 0b00100000, 0b00000000, 0b00000100, 0b00100000, 0b00000000, 0b00000110,
    0b00110000, 0b00000000,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_edges() {
        assert_eq!(DINO_WIDTH_BYTES, 3);
        assert_eq!(DINO_BODY_HEIGHT, 14);
        assert_eq!(DINO_HEAD_RIGHT.len(), DINO_WIDTH_BYTES * DINO_HEAD_HEIGHT);
        assert_eq!(DINO_HEAD_LEFT.len(), DINO_WIDTH_BYTES * DINO_HEAD_HEIGHT);
        assert_eq!(DINO_BODY.len(), DINO_WIDTH_BYTES * DINO_BODY_HEIGHT);
        assert_eq!(DINO_HEAD_RIGHT[0..3], [0x00, 0x1f, 0xe0]);
        assert_eq!(DINO_HEAD_LEFT[0..3], [0x07, 0xf8, 0x00]);
        assert_eq!(DINO_BODY[DINO_BODY.len() - 3..], [0x06, 0x30, 0x00]);
    }
}
