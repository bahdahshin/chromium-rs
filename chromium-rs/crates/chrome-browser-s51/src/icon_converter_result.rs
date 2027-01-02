// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/internal/icon_converter_result.h`
//! and `.cc`.
//!
//! The C++ `operator==` compares only the success flag and the number of
//! entries, not the entries. The `PartialEq` impls below do the same.

use third_party_api::skia::Bitmap;

/// `notifications::EncodeResult`. The encoded entries are binary, so they are
/// `Vec<u8>` and not text.
#[derive(Debug)]
pub struct EncodeResult {
    pub success: bool,
    pub encoded_data: Vec<Vec<u8>>,
}

impl EncodeResult {
    /// `EncodeResult::EncodeResult(bool success, std::vector<std::string> data)`.
    pub fn new(success: bool, data: Vec<Vec<u8>>) -> Self {
        Self {
            success,
            encoded_data: data,
        }
    }
}

impl PartialEq for EncodeResult {
    /// `EncodeResult::operator==`: the same success flag and the same number of
    /// entries.
    fn eq(&self, other: &Self) -> bool {
        self.success == other.success && self.encoded_data.len() == other.encoded_data.len()
    }
}

/// `notifications::DecodeResult`.
#[derive(Debug)]
pub struct DecodeResult {
    pub success: bool,
    pub decoded_icons: Vec<Bitmap>,
}

impl DecodeResult {
    /// `DecodeResult::DecodeResult(bool success, std::vector<SkBitmap> icons)`.
    pub fn new(success: bool, icons: Vec<Bitmap>) -> Self {
        Self {
            success,
            decoded_icons: icons,
        }
    }
}

impl PartialEq for DecodeResult {
    /// `DecodeResult::operator==`: the same success flag and the same number of
    /// icons.
    fn eq(&self, other: &Self) -> bool {
        self.success == other.success && self.decoded_icons.len() == other.decoded_icons.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_result_equality_compares_count_not_content() {
        let a = EncodeResult::new(true, vec![vec![1, 2, 3]]);
        let b = EncodeResult::new(true, vec![vec![9]]);
        assert!(a == b);
        let c = EncodeResult::new(true, vec![vec![1], vec![2]]);
        assert!(a != c);
        let d = EncodeResult::new(false, vec![vec![1, 2, 3]]);
        assert!(a != d);
    }

    #[test]
    fn decode_result_equality_compares_count_not_content() {
        let a = DecodeResult::new(true, Vec::new());
        let b = DecodeResult::new(true, Vec::new());
        assert!(a == b);
        let c = DecodeResult::new(false, Vec::new());
        assert!(a != c);
    }
}
