// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/content/
//! annotate_page_content_request_metrics.{h,cc}`.
//!
//! The C++ records with `base::UmaHistogramEnumeration`. Here the sample goes
//! to the `Histograms` that the caller passes in.

use chromium_base::metrics::Histograms;

pub const PAGE_CONTENT_EXTRACTION_REQUEST_TYPE_HISTOGRAM: &str =
    "OptimizationGuide.PageContentExtraction.RequestType";
pub const PAGE_CONTENT_EXTRACTION_PDF_DOCUMENT_STATUS_HISTOGRAM: &str =
    "OptimizationGuide.PageContentExtraction.PDF.DocumentStatus";

/// `ExtractionRequestType`. The values are recorded, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ExtractionRequestType {
    AnnotatedPageContent = 0,
    PdfText = 1,
    PdfPageCount = 2,
}

impl ExtractionRequestType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PdfPageCount;
}

/// `PDFDocumentStatus`. The values are recorded, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PdfDocumentStatus {
    LoadComplete = 0,
    LoadNotComplete = 1,
    PdfDocumentHelperUnavailable = 2,
}

impl PdfDocumentStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PdfDocumentHelperUnavailable;
}

/// `RecordRequestType()`.
pub fn record_request_type(histograms: &Histograms, request_type: ExtractionRequestType) {
    histograms.record(
        PAGE_CONTENT_EXTRACTION_REQUEST_TYPE_HISTOGRAM,
        request_type as i64,
    );
}

/// `RecordPDFDocumentStatus()`.
pub fn record_pdf_document_status(histograms: &Histograms, status: PdfDocumentStatus) {
    histograms.record(
        PAGE_CONTENT_EXTRACTION_PDF_DOCUMENT_STATUS_HISTOGRAM,
        status as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_request_type_uses_histogram_name_and_value() {
        let histograms = Histograms::default();
        record_request_type(&histograms, ExtractionRequestType::PdfText);
        record_request_type(&histograms, ExtractionRequestType::PdfText);
        record_request_type(&histograms, ExtractionRequestType::AnnotatedPageContent);
        assert_eq!(
            histograms.samples(PAGE_CONTENT_EXTRACTION_REQUEST_TYPE_HISTOGRAM),
            vec![1, 1, 0]
        );
        assert_eq!(
            histograms.total(PAGE_CONTENT_EXTRACTION_PDF_DOCUMENT_STATUS_HISTOGRAM),
            0
        );
    }

    #[test]
    fn record_pdf_document_status_uses_histogram_name_and_value() {
        let histograms = Histograms::default();
        record_pdf_document_status(&histograms, PdfDocumentStatus::LoadNotComplete);
        record_pdf_document_status(&histograms, PdfDocumentStatus::PdfDocumentHelperUnavailable);
        assert_eq!(
            histograms.samples(PAGE_CONTENT_EXTRACTION_PDF_DOCUMENT_STATUS_HISTOGRAM),
            vec![1, 2]
        );
        assert_eq!(
            histograms.total(PAGE_CONTENT_EXTRACTION_REQUEST_TYPE_HISTOGRAM),
            0
        );
    }

    #[test]
    fn max_values_match_cpp() {
        assert_eq!(ExtractionRequestType::MAX_VALUE as i32, 2);
        assert_eq!(PdfDocumentStatus::MAX_VALUE as i32, 2);
    }
}
