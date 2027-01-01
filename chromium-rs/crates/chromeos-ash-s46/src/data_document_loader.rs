// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/loader/data_document_loader.{h,cc}`: a document loader that
//! serves a PDF that is already in memory.

use sandbox_linux_s6::document_loader::DocumentLoader;
use sandbox_linux_s6::url_loader_wrapper::URLLoaderWrapper;

/// `chrome_pdf::DataDocumentLoader`: loads from data in memory. The data is not
/// copied, so the slice must outlive the loader.
pub struct DataDocumentLoader<'a> {
    pdf_data: &'a [u8],
}

impl<'a> DataDocumentLoader<'a> {
    /// `DataDocumentLoader(base::span<const uint8_t> pdf_data)`.
    pub fn new(pdf_data: &'a [u8]) -> Self {
        Self { pdf_data }
    }
}

impl DocumentLoader for DataDocumentLoader<'_> {
    /// `Init`: never called, as the PDFium document does not call it.
    ///
    /// # Panics
    ///
    /// Always, as the C++ `NOTREACHED()` ends the process.
    fn init(&mut self, _loader: Box<dyn URLLoaderWrapper>, _url: &str) -> bool {
        panic!("PDFiumDocument doesn't call this");
    }

    fn get_block(&self, position: u32, buf: &mut [u8]) -> bool {
        if !self.is_data_available(position, buf.len() as u32) {
            return false;
        }
        let start = position as usize;
        match self.pdf_data.get(start..start + buf.len()) {
            Some(data) => {
                buf.copy_from_slice(data);
                true
            }
            None => false,
        }
    }

    /// `IsDataAvailable`: the data is all in memory, so it is available when it
    /// is inside the document.
    ///
    /// # Panics
    ///
    /// When the range is outside the document, as the C++ `CHECK_LE` ends the
    /// process.
    fn is_data_available(&self, position: u32, size: u32) -> bool {
        let document_size = self.get_document_size();
        assert!(position <= document_size);
        assert!(size <= document_size - position);
        true
    }

    fn request_data(&mut self, _position: u32, _size: u32) {}

    fn is_document_complete(&self) -> bool {
        true
    }

    fn get_document_size(&self) -> u32 {
        self.pdf_data.len() as u32
    }

    fn bytes_received(&self) -> u32 {
        self.pdf_data.len() as u32
    }

    fn clear_pending_requests(&mut self) {}

    /// The file name is not known for data in memory: an empty name.
    fn get_file_name_from_content_disposition(&self) -> Vec<u8> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_size_and_bytes_received_are_the_data_length() {
        let data = b"%PDF-1.7";
        let loader = DataDocumentLoader::new(data);
        assert_eq!(loader.get_document_size(), 8);
        assert_eq!(loader.bytes_received(), 8);
        assert!(loader.is_document_complete());
    }

    #[test]
    fn get_block_copies_the_requested_range() {
        let data = b"0123456789";
        let loader = DataDocumentLoader::new(data);
        let mut buf = [0u8; 4];
        assert!(loader.get_block(3, &mut buf));
        assert_eq!(&buf, b"3456");
    }

    #[test]
    fn is_data_available_inside_the_document() {
        let data = b"0123456789";
        let loader = DataDocumentLoader::new(data);
        assert!(loader.is_data_available(0, 10));
        assert!(loader.is_data_available(10, 0));
    }

    #[test]
    #[should_panic]
    fn is_data_available_outside_the_document_panics() {
        let data = b"0123456789";
        let loader = DataDocumentLoader::new(data);
        loader.is_data_available(5, 6);
    }

    #[test]
    fn file_name_is_empty() {
        let loader = DataDocumentLoader::new(b"");
        assert!(loader.get_file_name_from_content_disposition().is_empty());
    }
}
