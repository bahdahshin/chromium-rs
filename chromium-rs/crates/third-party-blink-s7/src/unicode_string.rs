// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/wtf/text/unicode_string.h`.
//!
//! The functions call ICU (`u_strFoldCase`, `u_memcasecmp`) and read the buffer
//! of an `icu::UnicodeString`. ICU is not in the tree, so those calls are the
//! trait [`IcuUnicodeCalls`], and the caller supplies it. The functions here
//! hold the logic around them.

/// The status that ICU gives back from a call, reduced to what the callers
/// check: success, a buffer that was too small, or any other error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IcuStatus {
    /// `U_ZERO_ERROR` or any success.
    Success,
    /// `U_BUFFER_OVERFLOW_ERROR`: the result is longer than the buffer.
    BufferOverflow,
    /// Any other error.
    Error,
}

/// The ICU calls of this header.
pub trait IcuUnicodeCalls {
    /// `u_strFoldCase(result, result_capacity, src, src_length,
    /// U_FOLD_CASE_DEFAULT, &status)`. Returns the length of the folded string,
    /// which can be more than the capacity, and the status.
    fn str_fold_case(&self, result: &mut [u16], src: &[u16]) -> (i32, IcuStatus);

    /// `u_memcasecmp(a, b, len, U_FOLD_CASE_DEFAULT)`: compares the first `len`
    /// units of `a` and `b` ignoring case.
    fn mem_case_cmp(&self, a: &[u16], b: &[u16], len: usize) -> i32;

    /// `icu::UnicodeString::length()`.
    fn unicode_string_length(&self, ustring: &UnicodeStringRef<'_>) -> i32;

    /// `icu::UnicodeString::getBuffer()`: the UTF-16 units of the string.
    fn unicode_string_buffer<'a>(&self, ustring: &UnicodeStringRef<'a>) -> &'a [u16];
}

/// A view of an `icu::UnicodeString` for [`IcuUnicodeCalls`]: the caller makes it
/// from the ICU object, and the buffer is its UTF-16 units.
#[derive(Clone, Copy, Debug)]
pub struct UnicodeStringRef<'a> {
    /// The UTF-16 units of the string, as ICU's buffer has them.
    pub units: &'a [u16],
}

/// `FoldCase(base::span<const UChar> src, base::span<UChar> result)`: folds the
/// case of `src` into `result`. Returns the length of the folded string, which
/// can be more than `result` holds, or `None` on an error.
pub fn fold_case(icu: &dyn IcuUnicodeCalls, src: &[u16], result: &mut [u16]) -> Option<usize> {
    let (real_length, status) = icu.str_fold_case(result, src);
    match status {
        IcuStatus::Success | IcuStatus::BufferOverflow => usize::try_from(real_length).ok(),
        IcuStatus::Error => None,
    }
}

/// `Umemcasecmp(const UChar* a, const UChar* b, int len)`: compares `len` units
/// of `a` and `b` ignoring case. Returns `None` when either slice is shorter
/// than `len`, so that only units of the two slices are compared.
pub fn umemcasecmp(icu: &dyn IcuUnicodeCalls, a: &[u16], b: &[u16], len: usize) -> Option<i32> {
    if a.len() < len || b.len() < len {
        return None;
    }
    Some(icu.mem_case_cmp(a, b, len))
}

/// `ToSpan(const icu::UnicodeString&)`: the UTF-16 units of the string, which
/// are `length()` units of its buffer. `None` when the length is more than the
/// buffer holds, or negative.
pub fn to_span<'a>(icu: &dyn IcuUnicodeCalls, ustring: &UnicodeStringRef<'a>) -> Option<&'a [u16]> {
    let size = usize::try_from(icu.unicode_string_length(ustring)).ok()?;
    let buffer = icu.unicode_string_buffer(ustring);
    buffer.get(..size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for ICU that folds ASCII letters and reports a fixed length.
    struct AsciiFold;

    impl IcuUnicodeCalls for AsciiFold {
        fn str_fold_case(&self, result: &mut [u16], src: &[u16]) -> (i32, IcuStatus) {
            let length = src.len();
            if result.len() < length {
                return (length as i32, IcuStatus::BufferOverflow);
            }
            for (out, &unit) in result.iter_mut().zip(src) {
                *out = if (b'A' as u16..=b'Z' as u16).contains(&unit) {
                    unit + 32
                } else {
                    unit
                };
            }
            (length as i32, IcuStatus::Success)
        }

        fn mem_case_cmp(&self, a: &[u16], b: &[u16], len: usize) -> i32 {
            let fold = |u: u16| {
                if (b'A' as u16..=b'Z' as u16).contains(&u) {
                    u + 32
                } else {
                    u
                }
            };
            for (&x, &y) in a.iter().zip(b).take(len) {
                match fold(x).cmp(&fold(y)) {
                    std::cmp::Ordering::Less => return -1,
                    std::cmp::Ordering::Greater => return 1,
                    std::cmp::Ordering::Equal => {}
                }
            }
            0
        }

        fn unicode_string_length(&self, ustring: &UnicodeStringRef<'_>) -> i32 {
            ustring.units.len() as i32
        }

        fn unicode_string_buffer<'a>(&self, ustring: &UnicodeStringRef<'a>) -> &'a [u16] {
            ustring.units
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn fold_case_writes_the_folded_string() {
        let src = utf16("HeLLo");
        let mut result = vec![0u16; 5];
        assert_eq!(fold_case(&AsciiFold, &src, &mut result), Some(5));
        assert_eq!(result, utf16("hello"));
    }

    #[test]
    fn fold_case_reports_the_length_when_the_buffer_is_short() {
        let src = utf16("HELLO");
        let mut result = vec![0u16; 2];
        assert_eq!(fold_case(&AsciiFold, &src, &mut result), Some(5));
    }

    #[test]
    fn umemcasecmp_ignores_case_and_checks_lengths() {
        let a = utf16("ABC");
        let b = utf16("abd");
        assert_eq!(umemcasecmp(&AsciiFold, &a, &b, 2), Some(0));
        assert_eq!(umemcasecmp(&AsciiFold, &a, &b, 3), Some(-1));
        assert_eq!(umemcasecmp(&AsciiFold, &a, &b, 4), None);
    }

    #[test]
    fn to_span_takes_the_length_of_the_string() {
        let units = utf16("text");
        let string = UnicodeStringRef { units: &units };
        assert_eq!(to_span(&AsciiFold, &string), Some(&units[..]));
    }
}
