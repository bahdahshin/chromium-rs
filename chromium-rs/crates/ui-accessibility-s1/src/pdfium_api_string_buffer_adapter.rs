// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdfium/pdfium_api_string_buffer_adapter.h` and `.cc`.
//!
//! The C++ adapter lets a PDFium function write into the buffer of a string.
//! Here the adapter owns the buffer, and `close` returns the string, so there
//! is no separate string to write into. The `DCHECK`s become `debug_assert!`s.
//! The helper functions take the PDFium call as a closure, which is called
//! first with an empty buffer to ask for the size, as the C++ does.

/// A character type that PDFium writes: `u8` for `std::string`, `u16` for
/// `std::u16string`.
pub trait PdfiumChar: Copy + Default + PartialEq {}

impl PdfiumChar for u8 {}
impl PdfiumChar for u16 {}

/// `PDFiumAPIStringBufferAdapter`: a buffer for `expected_size` characters
/// plus one for the null terminator.
#[derive(Debug)]
pub struct PdfiumApiStringBufferAdapter<T: PdfiumChar> {
    buffer: Vec<T>,
    expected_size: usize,
    check_expected_size: bool,
}

impl<T: PdfiumChar> PdfiumApiStringBufferAdapter<T> {
    /// `expected_size` is the number of characters the PDFium API writes,
    /// including the null terminator. It should be at least 1.
    /// `check_expected_size` says whether `close` checks the actual size
    /// against `expected_size`.
    pub fn new(expected_size: usize, check_expected_size: bool) -> Self {
        Self {
            buffer: vec![T::default(); expected_size.saturating_add(1)],
            expected_size,
            check_expected_size,
        }
    }

    /// The buffer that the PDFium API writes into. It has room for
    /// `expected_size + 1` characters.
    pub fn get_data(&mut self) -> &mut [T] {
        &mut self.buffer
    }

    /// Ends the buffer use and returns the string. The string has
    /// `actual_size - 1` characters, which removes the null terminator. A
    /// size of zero gives the empty string. A size beyond the buffer is limited
    /// to the buffer.
    pub fn close(self, actual_size: usize) -> Vec<T> {
        if self.check_expected_size {
            debug_assert_eq!(self.expected_size, actual_size);
        }
        let written = actual_size.min(self.buffer.len());
        let mut buffer = self.buffer;
        if written > 0 {
            debug_assert!(buffer[written - 1] == T::default());
            buffer.truncate(written - 1);
        } else {
            buffer.clear();
        }
        buffer
    }
}

/// `PDFiumAPIStringBufferSizeInBytesAdapter`: the same adapter for a UTF-16
/// string, where the PDFium API gives and takes sizes in bytes.
#[derive(Debug)]
pub struct PdfiumApiStringBufferSizeInBytesAdapter {
    adapter: PdfiumApiStringBufferAdapter<u16>,
}

impl PdfiumApiStringBufferSizeInBytesAdapter {
    /// `expected_size` is the number of bytes, including the null terminator.
    pub fn new(expected_size: usize, check_expected_size: bool) -> Self {
        debug_assert!(expected_size.is_multiple_of(2));
        Self {
            adapter: PdfiumApiStringBufferAdapter::new(expected_size / 2, check_expected_size),
        }
    }

    /// The buffer that the PDFium API writes into.
    pub fn get_data(&mut self) -> &mut [u16] {
        self.adapter.get_data()
    }

    /// Ends the buffer use with `actual_size` in bytes.
    pub fn close(self, actual_size: usize) -> Vec<u16> {
        debug_assert!(actual_size.is_multiple_of(2));
        self.adapter.close(actual_size / 2)
    }
}

/// `CallPDFiumStringBufferApiAndReturnOptional` for an API that returns the
/// size. The API gets a buffer and its size. It is first called with an empty
/// buffer and size 0, to get the expected size.
///
/// Returns `None` when the expected size is 0.
pub fn call_pdfium_string_buffer_api_and_return_optional<T: PdfiumChar>(
    mut api: impl FnMut(&mut [T], usize) -> usize,
    check_expected_size: bool,
) -> Option<Vec<T>> {
    let expected_size = api(&mut [], 0);
    if expected_size == 0 {
        return None;
    }
    let mut adapter = PdfiumApiStringBufferAdapter::<T>::new(expected_size, check_expected_size);
    let actual_size = api(adapter.get_data(), expected_size);
    Some(adapter.close(actual_size))
}

/// `CallPDFiumStringBufferApi` for an API that returns the size. The result is
/// the empty string when the expected size is 0.
pub fn call_pdfium_string_buffer_api<T: PdfiumChar>(
    api: impl FnMut(&mut [T], usize) -> usize,
    check_expected_size: bool,
) -> Vec<T> {
    call_pdfium_string_buffer_api_and_return_optional(api, check_expected_size).unwrap_or_default()
}

/// `CallPDFiumStringBufferApiAndReturnOptional` for an API that reports
/// success and writes the size through an out parameter.
///
/// The API is first called with an empty buffer and size 0. The result is
/// `None` if that call fails, if the expected size is 0, or if the second call
/// fails.
pub fn call_pdfium_string_buffer_api_with_out_size<T: PdfiumChar>(
    mut api: impl FnMut(&mut [T], usize, &mut usize) -> bool,
    check_expected_size: bool,
) -> Option<Vec<T>> {
    let mut expected_size = 0usize;
    let success = api(&mut [], 0, &mut expected_size);
    if !success || expected_size == 0 {
        return None;
    }
    let mut adapter = PdfiumApiStringBufferAdapter::<T>::new(expected_size, check_expected_size);
    let mut actual_size = 0usize;
    let success = api(adapter.get_data(), expected_size, &mut actual_size);
    if !success {
        return None;
    }
    Some(adapter.close(actual_size))
}

/// `CallPDFiumWideStringBufferApi`: an API that takes and returns sizes in
/// bytes, for a UTF-16 string. Returns the empty string when the expected size
/// is 0.
pub fn call_pdfium_wide_string_buffer_api(
    mut api: impl FnMut(&mut [u16], usize) -> usize,
    check_expected_size: bool,
) -> Vec<u16> {
    call_pdfium_wide_string_buffer_api_and_return_optional(&mut api, check_expected_size)
        .unwrap_or_default()
}

/// `CallPDFiumWideStringBufferApiAndReturnOptional` for an API that takes and
/// returns sizes in bytes.
pub fn call_pdfium_wide_string_buffer_api_and_return_optional(
    mut api: impl FnMut(&mut [u16], usize) -> usize,
    check_expected_size: bool,
) -> Option<Vec<u16>> {
    let expected_size = api(&mut [], 0);
    if expected_size == 0 {
        return None;
    }
    let mut adapter =
        PdfiumApiStringBufferSizeInBytesAdapter::new(expected_size, check_expected_size);
    let actual_size = api(adapter.get_data(), expected_size);
    Some(adapter.close(actual_size))
}

/// `CallPDFiumWideStringBufferApiAndReturnOptional` for an API that reports
/// success and writes the size in bytes through an out parameter.
pub fn call_pdfium_wide_string_buffer_api_with_out_size(
    mut api: impl FnMut(&mut [u16], usize, &mut usize) -> bool,
    check_expected_size: bool,
) -> Option<Vec<u16>> {
    let mut expected_size = 0usize;
    let success = api(&mut [], 0, &mut expected_size);
    if !success || expected_size == 0 {
        return None;
    }
    let mut adapter =
        PdfiumApiStringBufferSizeInBytesAdapter::new(expected_size, check_expected_size);
    let mut actual_size = 0usize;
    let success = api(adapter.get_data(), expected_size, &mut actual_size);
    if !success {
        return None;
    }
    Some(adapter.close(actual_size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_string_from_size_api() {
        let text = b"abc\0";
        let result = call_pdfium_string_buffer_api::<u8>(
            |buffer, size| {
                if size == 0 {
                    return text.len();
                }
                buffer[..text.len()].copy_from_slice(text);
                text.len()
            },
            true,
        );
        assert_eq!(result, b"abc");
    }

    #[test]
    fn empty_expected_size_gives_none_and_empty() {
        assert_eq!(
            call_pdfium_string_buffer_api_and_return_optional::<u8>(|_, _| 0, false),
            None
        );
        assert!(call_pdfium_string_buffer_api::<u8>(|_, _| 0, false).is_empty());
    }

    #[test]
    fn zero_actual_size_clears_the_string() {
        let result = call_pdfium_string_buffer_api::<u8>(
            |buffer, size| {
                if size == 0 {
                    4
                } else {
                    let _ = buffer;
                    0
                }
            },
            false,
        );
        assert!(result.is_empty());
    }

    #[test]
    fn wide_string_uses_byte_sizes() {
        let text: Vec<u16> = "hé\u{0}".encode_utf16().collect();
        let mut bytes = Vec::new();
        for unit in &text {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let result = call_pdfium_wide_string_buffer_api(
            |buffer, size| {
                if size == 0 {
                    return bytes.len();
                }
                buffer[..text.len()].copy_from_slice(&text);
                bytes.len()
            },
            true,
        );
        assert_eq!(result, vec![b'h' as u16, 'é' as u16]);
    }

    #[test]
    fn out_size_api_reports_failure() {
        let failed = call_pdfium_string_buffer_api_with_out_size::<u8>(
            |_, _, size| {
                *size = 3;
                false
            },
            false,
        );
        assert_eq!(failed, None);
        let succeeded = call_pdfium_string_buffer_api_with_out_size::<u8>(
            |buffer, size, out| {
                if size == 0 {
                    *out = 3;
                    return true;
                }
                buffer[0] = b'x';
                buffer[1] = 0;
                *out = 2;
                true
            },
            false,
        );
        assert_eq!(succeeded, Some(vec![b'x']));
    }

    #[test]
    fn wide_out_size_api_uses_bytes() {
        let result = call_pdfium_wide_string_buffer_api_with_out_size(
            |buffer, size, out| {
                if size == 0 {
                    *out = 4;
                    return true;
                }
                buffer[0] = 0x2022;
                buffer[1] = 0;
                *out = 4;
                true
            },
            false,
        );
        assert_eq!(result, Some(vec![0x2022]));
    }

    #[test]
    fn adapter_limits_a_size_beyond_the_buffer() {
        let mut adapter = PdfiumApiStringBufferAdapter::<u8>::new(2, false);
        adapter.get_data()[0] = b'a';
        assert_eq!(adapter.close(100), vec![b'a', 0]);
    }
}
