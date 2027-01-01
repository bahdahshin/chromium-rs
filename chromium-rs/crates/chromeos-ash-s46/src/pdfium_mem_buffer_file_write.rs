// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdfium/pdfium_mem_buffer_file_write.{h,cc}`: collects the blocks
//! that PDFium writes when it saves a document, into a memory buffer.
//!
//! The C++ class is an `FPDF_FILEWRITE` that PDFium calls through a C function
//! pointer. The Rust type has no such struct, so [`PDFiumMemBufferFileWrite::do_write_block`]
//! and [`PDFiumMemBufferFileWrite::write_block_impl`] take the block as a slice.

/// `chrome_pdf::PDFiumMemBufferFileWrite`.
#[derive(Debug, Default)]
pub struct PDFiumMemBufferFileWrite {
    buffer: Vec<u8>,
}

impl PDFiumMemBufferFileWrite {
    /// `PDFiumMemBufferFileWrite()`. The C++ sets `version` and `WriteBlock` of
    /// the `FPDF_FILEWRITE` struct, which the Rust type does not have.
    pub fn new() -> Self {
        Self::default()
    }

    /// The bytes that were written so far.
    pub fn buffer(&self) -> &[u8] {
        &self.buffer
    }

    /// `size()`: the number of bytes that were written so far.
    pub fn size(&self) -> usize {
        self.buffer.len()
    }

    /// `TakeBuffer`: returns the bytes that were written, and leaves the buffer
    /// empty.
    pub fn take_buffer(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buffer)
    }

    /// `DoWriteBlock`: appends the block, and returns 1 for success.
    pub fn do_write_block(&mut self, data: &[u8]) -> i32 {
        self.buffer.extend_from_slice(data);
        1
    }

    /// `WriteBlockImpl`: the `WriteBlock` callback of the `FPDF_FILEWRITE`
    /// struct, which PDFium calls with a block. The C++ casts the struct pointer
    /// and builds the span from `size`. The struct is not in the source tree, so
    /// the FFI layer that receives the C pointer and size gives the writer and
    /// the slice here.
    pub fn write_block_impl(this: &mut Self, data: &[u8]) -> i32 {
        this.do_write_block(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_appended_in_order() {
        let mut writer = PDFiumMemBufferFileWrite::new();
        assert_eq!(writer.do_write_block(b"%PDF"), 1);
        assert_eq!(writer.do_write_block(b"-1.7"), 1);
        assert_eq!(writer.buffer(), b"%PDF-1.7");
        assert_eq!(writer.size(), 8);
    }

    #[test]
    fn take_buffer_empties_the_writer() {
        let mut writer = PDFiumMemBufferFileWrite::new();
        writer.do_write_block(b"abc");
        assert_eq!(writer.take_buffer(), b"abc".to_vec());
        assert_eq!(writer.size(), 0);
        assert!(writer.take_buffer().is_empty());
    }

    #[test]
    fn write_block_impl_appends_the_block_and_returns_one() {
        let mut writer = PDFiumMemBufferFileWrite::new();
        assert_eq!(
            PDFiumMemBufferFileWrite::write_block_impl(&mut writer, b"%PDF"),
            1
        );
        assert_eq!(writer.buffer(), b"%PDF");
    }

    #[test]
    fn empty_block_is_accepted() {
        let mut writer = PDFiumMemBufferFileWrite::new();
        assert_eq!(writer.do_write_block(&[]), 1);
        assert_eq!(writer.size(), 0);
    }
}
