// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants for the MP4 boxes. Port of `media/formats/mp4/box_constants.h`.

/// A 3x3 transformation matrix, row by row, as in `mp4::DisplayMatrix` in
/// `box_reader.h`. That header is not part of this slice, so the alias is
/// written out here.
pub type DisplayMatrix = [i32; 9];

/// The identity display matrix (ISO/IEC 14496-12).
///
/// The value 0x00010000 in the top-left and middle element of the matrix
/// gives the horizontal and vertical scaling factor. Video frames are not
/// scaled and show at their original size. The bottom-right element,
/// 0x40000000, is the fixed-point value of the zoom or depth. It is 1.0, so
/// no zoom or depth applies.
pub const DISPLAY_IDENTITY_MATRIX: DisplayMatrix =
    [0x00010000, 0, 0, 0, 0x00010000, 0, 0, 0, 0x40000000];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_matrix_values() {
        assert_eq!(DISPLAY_IDENTITY_MATRIX[0], 0x00010000);
        assert_eq!(DISPLAY_IDENTITY_MATRIX[4], 0x00010000);
        assert_eq!(DISPLAY_IDENTITY_MATRIX[8], 0x40000000);
    }
}
