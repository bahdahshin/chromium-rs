// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Small helpers shared by the modules.

use chromium_base::strings::base64_encode;

/// `CRYPTO_memcmp`: compares without stopping at the first difference. Unequal
/// lengths are unequal.
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// `base::Base64UrlEncode` with `OMIT_PADDING`: the URL-safe alphabet, without
/// `=` padding.
pub(crate) fn base64url_no_padding(bytes: &[u8]) -> String {
    base64_encode(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_compares_bytes_and_lengths() {
        assert!(constant_time_eq(&[1, 2], &[1, 2]));
        assert!(!constant_time_eq(&[1, 2], &[1, 3]));
        assert!(!constant_time_eq(&[1, 2], &[1]));
    }

    #[test]
    fn base64url_matches_rfc4648_section_5() {
        // 0xFB 0xFF is "+/8" in the standard alphabet, "-_8" in the URL one.
        assert_eq!(base64url_no_padding(&[0xfb, 0xff]), "-_8");
        assert_eq!(base64url_no_padding(b"f"), "Zg");
    }
}
