// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A byte range from an HTTP `Range` request header, as described in RFC 7233
//! Section 2.1. Ported from `net/http/http_byte_range.{h,cc}`.

/// Marks a position as not specified. The C++ code uses the same value, so a
/// range set to -1 is treated as unspecified.
const POSITION_NOT_SPECIFIED: i64 = -1;

/// A range that is `bytes=first-last`, `bytes=first-`, or `bytes=-suffix`.
///
/// The three fields hold `-1` when they are not specified, as in the C++
/// class. Setting a field to `-1` therefore makes it unspecified, which can
/// surprise callers that parse `-1` from input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpByteRange {
    first_byte_position: i64,
    last_byte_position: i64,
    suffix_length: i64,
    has_computed_bounds: bool,
}

impl Default for HttpByteRange {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpByteRange {
    /// Creates a range with no positions specified.
    pub fn new() -> Self {
        HttpByteRange {
            first_byte_position: POSITION_NOT_SPECIFIED,
            last_byte_position: POSITION_NOT_SPECIFIED,
            suffix_length: POSITION_NOT_SPECIFIED,
            has_computed_bounds: false,
        }
    }

    /// Creates `bytes=first-last`.
    pub fn bounded(first_byte_position: i64, last_byte_position: i64) -> Self {
        let mut range = Self::new();
        range.set_first_byte_position(first_byte_position);
        range.set_last_byte_position(last_byte_position);
        range
    }

    /// Creates `bytes=first-`.
    pub fn right_unbounded(first_byte_position: i64) -> Self {
        let mut range = Self::new();
        range.set_first_byte_position(first_byte_position);
        range
    }

    /// Creates `bytes=-suffix_length`.
    pub fn suffix(suffix_length: i64) -> Self {
        let mut range = Self::new();
        range.set_suffix_length(suffix_length);
        range
    }

    /// The first byte position, or `-1` if unspecified.
    pub fn first_byte_position(&self) -> i64 {
        self.first_byte_position
    }

    /// Sets the first byte position. `-1` means unspecified.
    pub fn set_first_byte_position(&mut self, value: i64) {
        self.first_byte_position = value;
    }

    /// The last byte position, or `-1` if unspecified.
    pub fn last_byte_position(&self) -> i64 {
        self.last_byte_position
    }

    /// Sets the last byte position. `-1` means unspecified.
    pub fn set_last_byte_position(&mut self, value: i64) {
        self.last_byte_position = value;
    }

    /// The suffix length, or `-1` if unspecified.
    pub fn suffix_length(&self) -> i64 {
        self.suffix_length
    }

    /// Sets the suffix length. `-1` means unspecified.
    pub fn set_suffix_length(&mut self, value: i64) {
        self.suffix_length = value;
    }

    /// True if this is a suffix range (`bytes=-N`).
    pub fn is_suffix_byte_range(&self) -> bool {
        self.suffix_length != POSITION_NOT_SPECIFIED
    }

    /// True if the first byte position is specified.
    pub fn has_first_byte_position(&self) -> bool {
        self.first_byte_position != POSITION_NOT_SPECIFIED
    }

    /// True if the last byte position is specified.
    pub fn has_last_byte_position(&self) -> bool {
        self.last_byte_position != POSITION_NOT_SPECIFIED
    }

    /// True if this range is well-formed. A suffix must be positive. Otherwise
    /// the first position must be non-negative, and the last position, if
    /// given, must not be before it.
    pub fn is_valid(&self) -> bool {
        if self.suffix_length > 0 {
            return true;
        }
        self.first_byte_position >= 0
            && (self.last_byte_position == POSITION_NOT_SPECIFIED
                || self.last_byte_position >= self.first_byte_position)
    }

    /// The `Range` header value, such as `bytes=0-100`, `bytes=100-` or
    /// `bytes=-100`.
    ///
    /// Returns `None` if the range is not valid. The C++ code only asserts
    /// that here, and it then prints whatever the fields hold.
    pub fn header_value(&self) -> Option<String> {
        if !self.is_valid() {
            return None;
        }
        if self.is_suffix_byte_range() {
            return Some(format!("bytes=-{}", self.suffix_length));
        }
        if !self.has_first_byte_position() {
            return None;
        }
        if !self.has_last_byte_position() {
            return Some(format!("bytes={}-", self.first_byte_position));
        }
        Some(format!(
            "bytes={}-{}",
            self.first_byte_position, self.last_byte_position
        ))
    }

    /// Resolves the range against an object of `size` bytes, rewriting the
    /// positions to concrete values.
    ///
    /// Returns false, without changing the range, if `size` is negative, the
    /// range is not valid for it, or bounds were already computed. Returns
    /// false, with the range unchanged, if the suffix arithmetic would
    /// overflow. The C++ code has undefined behaviour there.
    pub fn compute_bounds(&mut self, size: i64) -> bool {
        if size < 0 {
            return false;
        }
        if self.has_computed_bounds {
            return false;
        }
        self.has_computed_bounds = true;

        // An empty range covers the whole object.
        if !self.has_first_byte_position()
            && !self.has_last_byte_position()
            && !self.is_suffix_byte_range()
        {
            self.first_byte_position = 0;
            self.last_byte_position = size.saturating_sub(1);
            return true;
        }
        if !self.is_valid() {
            return false;
        }
        if self.is_suffix_byte_range() {
            let Some(first) = size.checked_sub(size.min(self.suffix_length)) else {
                return false;
            };
            self.first_byte_position = first;
            self.last_byte_position = size.saturating_sub(1);
            return true;
        }
        if self.first_byte_position < size {
            self.last_byte_position = if self.has_last_byte_position() {
                (size - 1).min(self.last_byte_position)
            } else {
                size - 1
            };
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_ranges() {
        // (first, last, suffix, expected validity)
        let tests: &[(i64, i64, i64, bool)] = &[
            (-1, -1, 0, false),
            (0, 0, 0, true),
            (-10, 0, 0, false),
            (10, 0, 0, false),
            (10, -1, 0, true),
            (-1, -1, -1, false),
            (-1, 50, 0, false),
            (10, 10000, 0, true),
            (-1, -1, 100000, true),
        ];
        for &(first, last, suffix, valid) in tests {
            let mut range = HttpByteRange::new();
            range.set_first_byte_position(first);
            range.set_last_byte_position(last);
            range.set_suffix_length(suffix);
            assert_eq!(valid, range.is_valid(), "{first} {last} {suffix}");
        }
    }

    #[test]
    fn set_instance_size() {
        // (first, last, suffix, instance size, expected return, lower, upper)
        let tests: &[(i64, i64, i64, i64, bool, i64, i64)] = &[
            (-10, 0, -1, 0, false, -1, -1),
            (10, 0, -1, 0, false, -1, -1),
            // A zero instance size is valid. Callers have to handle it.
            (-1, -1, -1, 0, true, 0, -1),
            (-1, -1, 500, 0, true, 0, -1),
            (-1, 50, -1, 0, false, -1, -1),
            (-1, -1, 500, 300, true, 0, 299),
            (-1, -1, -1, 100, true, 0, 99),
            (10, -1, -1, 100, true, 10, 99),
            (-1, -1, 500, 1000, true, 500, 999),
            (10, 10000, -1, 1000000, true, 10, 10000),
        ];
        for &(first, last, suffix, size, expected_ret, lower, upper) in tests {
            let mut range = HttpByteRange::new();
            range.set_first_byte_position(first);
            range.set_last_byte_position(last);
            range.set_suffix_length(suffix);

            let ret = range.compute_bounds(size);
            assert_eq!(expected_ret, ret, "{first} {last} {suffix} {size}");
            if ret {
                assert_eq!(lower, range.first_byte_position());
                assert_eq!(upper, range.last_byte_position());

                // A second call fails and changes nothing.
                assert!(!range.compute_bounds(size));
                assert_eq!(lower, range.first_byte_position());
                assert_eq!(upper, range.last_byte_position());
                assert_eq!(suffix, range.suffix_length());
            }
        }
    }

    #[test]
    fn compute_bounds_rejects_negative_size() {
        let mut range = HttpByteRange::new();
        assert!(!range.compute_bounds(-1));
        // A rejected size does not count as computing the bounds.
        assert!(range.compute_bounds(10));
    }

    #[test]
    fn compute_bounds_with_overflowing_suffix_arithmetic() {
        // Only reachable through the setters, since parsing never produces a
        // negative suffix with a first position.
        let mut range = HttpByteRange::new();
        range.set_first_byte_position(3);
        range.set_suffix_length(i64::MIN);
        assert!(!range.compute_bounds(i64::MAX));
        assert_eq!(3, range.first_byte_position());
    }

    #[test]
    fn header_value() {
        assert_eq!(
            Some("bytes=0-0".to_string()),
            HttpByteRange::bounded(0, 0).header_value()
        );
        assert_eq!(
            Some("bytes=0-100".to_string()),
            HttpByteRange::bounded(0, 100).header_value()
        );
        assert_eq!(
            Some("bytes=0-".to_string()),
            HttpByteRange::bounded(0, -1).header_value()
        );
        assert_eq!(
            Some("bytes=100-".to_string()),
            HttpByteRange::right_unbounded(100).header_value()
        );
        assert_eq!(
            Some("bytes=-100".to_string()),
            HttpByteRange::suffix(100).header_value()
        );
        // Invalid ranges have no header value.
        assert_eq!(None, HttpByteRange::bounded(10, 5).header_value());
        assert_eq!(None, HttpByteRange::new().header_value());
    }
}
