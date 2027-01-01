// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/flatten_pdf_result.{h,cc}`.

/// `FlattenPdfResult`: a flattened PDF document and its page count.
///
/// The C++ struct has public fields. The port keeps them private, so that the
/// invariants hold: the document is never empty, and the page count is always
/// greater than zero. The values are read with [`Self::pdf`] and
/// [`Self::page_count`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlattenPdfResult {
    pdf: Vec<u8>,
    page_count: u32,
}

impl FlattenPdfResult {
    /// The constructor of the C++ struct.
    ///
    /// # Panics
    ///
    /// Panics when `page_count` is zero (`CHECK_GT(page_count, 0U)`), or when
    /// `pdf_in` is empty (`CHECK(!pdf.empty())`).
    #[must_use]
    pub fn new(pdf_in: Vec<u8>, page_count: u32) -> Self {
        assert!(page_count > 0, "CHECK_GT(page_count, 0U) failed");
        assert!(!pdf_in.is_empty(), "CHECK(!pdf.empty()) failed");
        FlattenPdfResult {
            pdf: pdf_in,
            page_count,
        }
    }

    /// The flattened document. It is never empty.
    #[must_use]
    pub fn pdf(&self) -> &[u8] {
        &self.pdf
    }

    /// The number of pages. It is always greater than zero.
    #[must_use]
    pub const fn page_count(&self) -> u32 {
        self.page_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_document_and_the_page_count() {
        let result = FlattenPdfResult::new(vec![b'%', b'P', b'D', b'F'], 3);
        assert_eq!(result.pdf(), b"%PDF");
        assert_eq!(result.page_count(), 3);
    }

    #[test]
    fn copies_are_equal() {
        let result = FlattenPdfResult::new(vec![1, 2, 3], 1);
        let copy = result.clone();
        assert_eq!(result, copy);
    }

    #[test]
    #[should_panic(expected = "CHECK_GT(page_count, 0U) failed")]
    fn zero_pages_fail_the_check() {
        let _ = FlattenPdfResult::new(vec![1], 0);
    }

    #[test]
    #[should_panic(expected = "CHECK(!pdf.empty()) failed")]
    fn empty_document_fails_the_check() {
        let _ = FlattenPdfResult::new(Vec::new(), 1);
    }
}
