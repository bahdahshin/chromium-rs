// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/content/page_context_fetcher_metrics.{h,cc}`.
//!
//! The `UmaHistogram*` calls go to a [`Histograms`] that the caller passes in.
//! Each sample is the value that the C++ records: enum values, 0 or 1 for
//! booleans, milliseconds for times and kilobytes for sizes.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

pub const PDF_BYTES_TOP_LEVEL_LATENCY_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfBytesExtraction.TopLevel.Time";
pub const PDF_BYTES_TOP_LEVEL_SIZE_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfBytesExtraction.TopLevel.Size";
pub const PDF_BYTES_TOP_LEVEL_SIZE_LIMIT_EXCEEDED_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfBytesExtraction.TopLevel.SizeLimitExceeded";

pub const PDF_BYTES_EMBEDDED_LATENCY_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfBytesExtraction.Embedded.Time";
pub const PDF_BYTES_EMBEDDED_SIZE_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfBytesExtraction.Embedded.Size";
pub const PDF_BYTES_EMBEDDED_SIZE_LIMIT_EXCEEDED_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfBytesExtraction.Embedded.SizeLimitExceeded";

pub const PDF_TEXT_TOP_LEVEL_LATENCY_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfTextExtraction.TopLevel.Time";
pub const PDF_TEXT_TOP_LEVEL_SIZE_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfTextExtraction.TopLevel.Size";
pub const PDF_TEXT_TOP_LEVEL_SIZE_LIMIT_EXCEEDED_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfTextExtraction.TopLevel.SizeLimitExceeded";

pub const PDF_TEXT_EXTRACTION_STATUS_HISTOGRAM: &str =
    "Glic.PageContextFetcher.PdfTextExtraction.Status";
pub const PDF_CONTENTS_REQUESTED_HISTOGRAM: &str = "Glic.TabContext.PdfContentsRequested";
pub const SCREENSHOT_CAPTURE_STATUS_HISTOGRAM: &str =
    "Glic.PageContextFetcher.GetEncodedScreenshot.Status2";

/// `PdfTextExtractionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfTextExtractionStatus {
    /// Extraction completed and returned non-empty text.
    Success = 0,
    /// Extraction completed but returned empty text. Possible scenarios:
    /// - PDF is blank. An empty text is the expected behavior.
    /// - PDF contains scanned text, but the OCR does not complete.
    /// - PDF contains scanned text, and the OCR completes but no text result.
    /// - PDF rendering fails.
    EmptyText = 1,
    /// Extraction requested but the document is not a PDF.
    NotPdf = 2,
    /// Extraction requested but extraction provider `PDFDocumentHelper` was not
    /// available.
    PdfExtractionNotAvailable = 3,
    /// Extraction requested but the PDF document was not fully loaded.
    PdfDocumentNotLoaded = 4,
}

impl PdfTextExtractionStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PdfDocumentNotLoaded;
}

/// `PdfRequestStates`, the sample of `RecordPdfContentsRequested`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfRequestStates {
    PdfMainDocPdfFound = 0,
    PdfMainDocPdfNotFound = 1,
    NonPdfMainDocPdfFound = 2,
    NonPdfMainDocPdfNotFound = 3,
}

impl PdfRequestStates {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NonPdfMainDocPdfNotFound;
}

/// `ScreenshotCaptureStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotCaptureStatus {
    /// Screenshot capture was not requested or status is unknown.
    Unknown = 0,
    /// Screenshot was captured, optionally redacted, and encoded successfully.
    Success = 1,
    /// `RenderWidgetHostView` was null or surface was not available for copy.
    NoViewOrSurface = 2,
    /// `RenderWidgetHostView::CopyFromSurface` failed.
    CopyFromSurfaceError = 3,
    /// Paint preview screenshot service was unavailable, redaction params failed,
    /// or `PageContentScreenshotService::RequestScreenshot` returned an error.
    PaintPreviewError = 4,
    /// Screenshot capture timed out before receiving the bitmap.
    Timeout = 5,
    /// Client-side redaction failed on the worker thread.
    RedactionError = 6,
    /// Image codec failed to encode the screenshot bitmap.
    EncodingError = 7,
    /// Screenshot capture was blocked by enterprise policy.
    BlockedByEnterprisePolicy = 8,
}

impl ScreenshotCaptureStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BlockedByEnterprisePolicy;
}

/// `RecordPdfTextExtractionStatus()`.
pub fn record_pdf_text_extraction_status(histograms: &Histograms, status: PdfTextExtractionStatus) {
    histograms.record(PDF_TEXT_EXTRACTION_STATUS_HISTOGRAM, status as i64);
}

/// `RecordScreenshotCaptureStatus()`.
pub fn record_screenshot_capture_status(histograms: &Histograms, status: ScreenshotCaptureStatus) {
    histograms.record(SCREENSHOT_CAPTURE_STATUS_HISTOGRAM, status as i64);
}

/// `RecordPdfContentsRequested()`.
pub fn record_pdf_contents_requested(
    histograms: &Histograms,
    is_pdf_main_doc: bool,
    pdf_found: bool,
) {
    let state = match (is_pdf_main_doc, pdf_found) {
        (true, true) => PdfRequestStates::PdfMainDocPdfFound,
        (true, false) => PdfRequestStates::PdfMainDocPdfNotFound,
        (false, true) => PdfRequestStates::NonPdfMainDocPdfFound,
        (false, false) => PdfRequestStates::NonPdfMainDocPdfNotFound,
    };
    histograms.record(PDF_CONTENTS_REQUESTED_HISTOGRAM, state as i64);
}

/// `RecordPdfBytesExtraction()`. `pdf_size_bytes` is `None` when the size is
/// not known, and then no size sample is recorded.
pub fn record_pdf_bytes_extraction(
    histograms: &Histograms,
    is_top_level_pdf: bool,
    latency: TimeDelta,
    pdf_size_bytes: Option<usize>,
    size_limit_exceeded: bool,
) {
    // The sample is recorded in milliseconds.
    let latency_histogram = if is_top_level_pdf {
        PDF_BYTES_TOP_LEVEL_LATENCY_HISTOGRAM
    } else {
        PDF_BYTES_EMBEDDED_LATENCY_HISTOGRAM
    };
    histograms.record(latency_histogram, latency.in_millis());

    // The sample is recorded in KB. Bytes extraction size is capped at 64MB by
    // default.
    if let Some(size) = pdf_size_bytes {
        let size_histogram = if is_top_level_pdf {
            PDF_BYTES_TOP_LEVEL_SIZE_HISTOGRAM
        } else {
            PDF_BYTES_EMBEDDED_SIZE_HISTOGRAM
        };
        let kilobytes = i64::try_from(size / 1024).unwrap_or(i64::MAX);
        histograms.record(size_histogram, kilobytes);
    }

    let limit_histogram = if is_top_level_pdf {
        PDF_BYTES_TOP_LEVEL_SIZE_LIMIT_EXCEEDED_HISTOGRAM
    } else {
        PDF_BYTES_EMBEDDED_SIZE_LIMIT_EXCEEDED_HISTOGRAM
    };
    histograms.record(limit_histogram, i64::from(size_limit_exceeded));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_text_extraction_status_is_recorded_with_its_value() {
        let histograms = Histograms::default();
        record_pdf_text_extraction_status(&histograms, PdfTextExtractionStatus::EmptyText);
        assert_eq!(
            vec![1],
            histograms.samples(PDF_TEXT_EXTRACTION_STATUS_HISTOGRAM)
        );
        assert_eq!(4, PdfTextExtractionStatus::MAX_VALUE as i64);
    }

    #[test]
    fn screenshot_capture_status_is_recorded_with_its_value() {
        let histograms = Histograms::default();
        record_screenshot_capture_status(
            &histograms,
            ScreenshotCaptureStatus::BlockedByEnterprisePolicy,
        );
        assert_eq!(
            vec![8],
            histograms.samples(SCREENSHOT_CAPTURE_STATUS_HISTOGRAM)
        );
        assert_eq!(8, ScreenshotCaptureStatus::MAX_VALUE as i64);
    }

    #[test]
    fn pdf_contents_requested_covers_all_four_states() {
        let histograms = Histograms::default();
        record_pdf_contents_requested(&histograms, true, true);
        record_pdf_contents_requested(&histograms, true, false);
        record_pdf_contents_requested(&histograms, false, true);
        record_pdf_contents_requested(&histograms, false, false);
        assert_eq!(
            vec![0, 1, 2, 3],
            histograms.samples(PDF_CONTENTS_REQUESTED_HISTOGRAM)
        );
        assert_eq!(3, PdfRequestStates::MAX_VALUE as i64);
    }

    #[test]
    fn bytes_extraction_top_level_records_latency_size_and_limit() {
        let histograms = Histograms::default();
        record_pdf_bytes_extraction(
            &histograms,
            true,
            TimeDelta::from_millis(250),
            Some(3 * 1024 + 7),
            false,
        );
        assert_eq!(
            vec![250],
            histograms.samples(PDF_BYTES_TOP_LEVEL_LATENCY_HISTOGRAM)
        );
        assert_eq!(
            vec![3],
            histograms.samples(PDF_BYTES_TOP_LEVEL_SIZE_HISTOGRAM)
        );
        assert_eq!(
            vec![0],
            histograms.samples(PDF_BYTES_TOP_LEVEL_SIZE_LIMIT_EXCEEDED_HISTOGRAM)
        );
        assert_eq!(0, histograms.total(PDF_BYTES_EMBEDDED_LATENCY_HISTOGRAM));
    }

    #[test]
    fn bytes_extraction_embedded_without_size_skips_size_sample() {
        let histograms = Histograms::default();
        record_pdf_bytes_extraction(&histograms, false, TimeDelta::from_millis(10), None, true);
        assert_eq!(
            vec![10],
            histograms.samples(PDF_BYTES_EMBEDDED_LATENCY_HISTOGRAM)
        );
        assert_eq!(0, histograms.total(PDF_BYTES_EMBEDDED_SIZE_HISTOGRAM));
        assert_eq!(
            vec![1],
            histograms.samples(PDF_BYTES_EMBEDDED_SIZE_LIMIT_EXCEEDED_HISTOGRAM)
        );
    }
}
