// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/metrics_handler.{h,cc}`: the UMA histograms of a PDF.
//!
//! The C++ `base::UmaHistogram*` calls record into the process-wide metrics
//! system. Here the samples go to the [`Histograms`] that the handler is given,
//! so that a caller, or a test, can read them back. Each sample is the value
//! that C++ records: 0 or 1 for a boolean, the number of an enum value, and the
//! count for a count.

use chromium_base::metrics::Histograms;
use ui_webui_s1::document_metadata::DocumentMetadata;

/// The value recorded for "PDF.HasAttachment": whether a document has
/// attachments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum PdfHasAttachment {
    No = 0,
    Yes = 1,
}

/// Handles the various UMA metrics. Action metrics are handled separately.
#[derive(Clone, Debug)]
pub struct MetricsHandler {
    histograms: Histograms,
}

impl MetricsHandler {
    /// A handler that records into `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }

    /// Records whether the accessibility tree comes from a tagged PDF.
    pub fn record_accessibility_is_doc_tagged(&self, is_tagged: bool) {
        self.histograms
            .record("Accessibility.PDF.IsPDFTagged", i64::from(is_tagged));
    }

    /// Records the version, page count, attachments and form type of a
    /// document.
    pub fn record_document_metrics<L>(&self, metadata: &DocumentMetadata<L>) {
        self.histograms
            .record("PDF.Version", metadata.version as i64);
        // The page count is recorded as a count. A count too large for the
        // sample type is recorded as the largest sample, which the histogram
        // counts in its overflow bucket.
        let page_count = i64::try_from(metadata.page_count).unwrap_or(i64::MAX);
        self.histograms.record("PDF.PageCount", page_count);
        let has_attachment = if metadata.has_attachments {
            PdfHasAttachment::Yes
        } else {
            PdfHasAttachment::No
        };
        self.histograms
            .record("PDF.HasAttachment", has_attachment as i64);
        self.histograms
            .record("PDF.FormType", metadata.form_type as i64);
    }

    /// Records whether the URL of the document uses the `file` scheme.
    pub fn record_url_scheme_is_file(&self, is_file: bool) {
        self.histograms
            .record("PDF.SchemeIsFile", i64::from(is_file));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use ui_webui_s1::document_metadata::{FormType, PdfVersion};

    fn metadata(page_count: usize, has_attachments: bool) -> DocumentMetadata {
        DocumentMetadata {
            version: PdfVersion::k1_7,
            size_bytes: 0,
            page_count,
            linearized: false,
            has_attachments,
            form_type: FormType::AcroForm,
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
            creator: String::new(),
            producer: String::new(),
            creation_date: Time::default(),
            mod_date: Time::default(),
            language_tag: None,
        }
    }

    #[test]
    fn records_accessibility_tagged() {
        let histograms = Histograms::default();
        let handler = MetricsHandler::new(histograms.clone());
        handler.record_accessibility_is_doc_tagged(true);
        handler.record_accessibility_is_doc_tagged(false);
        assert_eq!(1, histograms.count("Accessibility.PDF.IsPDFTagged", 1));
        assert_eq!(1, histograms.count("Accessibility.PDF.IsPDFTagged", 0));
        assert_eq!(2, histograms.total("Accessibility.PDF.IsPDFTagged"));
    }

    #[test]
    fn records_url_scheme_is_file() {
        let histograms = Histograms::default();
        let handler = MetricsHandler::new(histograms.clone());
        handler.record_url_scheme_is_file(true);
        assert_eq!(vec![1], histograms.samples("PDF.SchemeIsFile"));
    }

    #[test]
    fn records_document_metrics() {
        let histograms = Histograms::default();
        let handler = MetricsHandler::new(histograms.clone());
        handler.record_document_metrics(&metadata(12, true));
        assert_eq!(
            vec![PdfVersion::k1_7 as i64],
            histograms.samples("PDF.Version")
        );
        assert_eq!(vec![12], histograms.samples("PDF.PageCount"));
        assert_eq!(vec![1], histograms.samples("PDF.HasAttachment"));
        assert_eq!(
            vec![FormType::AcroForm as i64],
            histograms.samples("PDF.FormType")
        );
    }

    #[test]
    fn records_no_attachment() {
        let histograms = Histograms::default();
        let handler = MetricsHandler::new(histograms.clone());
        handler.record_document_metrics(&metadata(1, false));
        assert_eq!(vec![0], histograms.samples("PDF.HasAttachment"));
    }
}
