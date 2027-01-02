// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/net_platform_api_util.cc`.
//!
//! The C++ works on `char` spans. Here the same bytes are `u8`, so the C++
//! `std::string_view` and `base::span<char>` become `&[u8]` and `&mut [u8]`.

/// `CopyStringAndNulToSpan`: copies `src` to the start of `dest` and writes a
/// terminating NUL byte right after it. Bytes of `dest` after the NUL are not
/// changed.
///
/// # Panics
///
/// Panics if `dest` has no room for all of `src` plus the NUL byte. The C++
/// checks the same size in `copy_prefix_from` and then writes `dest[size]`.
pub fn copy_string_and_nul_to_span(src: &[u8], dest: &mut [u8]) {
    dest[..src.len()].copy_from_slice(src);
    dest[src.len()] = 0;
}

/// `SpanMaybeWithNulToStringView`: returns the bytes of `span` up to the first
/// NUL byte, or all of `span` if it has no NUL byte. Bytes after the first NUL
/// are not part of the result.
pub fn span_maybe_with_nul_to_str(span: &[u8]) -> &[u8] {
    let length = span.iter().position(|&b| b == 0).unwrap_or(span.len());
    &span[..length]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_string_and_nul_to_span_copies_each_case() {
        let test_cases: [&[u8]; 3] = [b"", b"1", b"1234"];
        for test_case in test_cases {
            let mut dest = [b'a'; 5];
            copy_string_and_nul_to_span(test_case, &mut dest);

            assert_eq!(&dest[..test_case.len()], test_case);
            assert_eq!(dest[test_case.len()], b'\0');
            for &unmodified in &dest[test_case.len() + 1..] {
                assert_eq!(unmodified, b'a');
            }
        }
    }

    #[test]
    fn copy_string_and_nul_to_span_fills_exact_room() {
        // The NUL needs the byte after `src`, so `src` of length 4 fits in 5.
        let mut dest = [b'x'; 5];
        copy_string_and_nul_to_span(b"abcd", &mut dest);
        assert_eq!(&dest, b"abcd\0");
    }

    #[test]
    #[should_panic]
    fn copy_string_and_nul_to_span_panics_without_room_for_nul() {
        let mut dest = [b'x'; 4];
        copy_string_and_nul_to_span(b"abcd", &mut dest);
    }

    #[test]
    fn span_with_nul_to_str_handles_terminating_nul_and_no_nul() {
        // Empty string, with and without a terminating NUL.
        assert_eq!(span_maybe_with_nul_to_str(b"\0"), b"");
        assert_eq!(span_maybe_with_nul_to_str(b""), b"");

        // A string, with and without a terminating NUL.
        assert_eq!(span_maybe_with_nul_to_str(b"1234\0"), b"1234");
        assert_eq!(span_maybe_with_nul_to_str(b"1234"), b"1234");
    }

    #[test]
    fn span_with_nul_to_str_stops_at_first_nul() {
        assert_eq!(span_maybe_with_nul_to_str(b"1234\x005678"), b"1234");
        assert_eq!(span_maybe_with_nul_to_str(b"1234\x005\x00\x00678"), b"1234");
    }
}
