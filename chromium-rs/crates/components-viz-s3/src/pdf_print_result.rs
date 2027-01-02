// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/printing/browser/print_to_pdf/pdf_print_result.{h,cc}`.

/// `print_to_pdf::PdfPrintResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfPrintResult {
    PrintSuccess,
    PrintFailure,
    InvalidSharedMemoryRegion,
    InvalidSharedMemoryMapping,
    PageRangeSyntaxError,
    PageRangeInvalidRange,
    PageCountExceeded,
    PrintingInProgress,
}

/// `PdfPrintResultToString`. A success has no message, so it gives the empty
/// string.
pub fn pdf_print_result_to_string(result: PdfPrintResult) -> &'static str {
    match result {
        PdfPrintResult::PrintSuccess => "",
        PdfPrintResult::PrintFailure => "Printing failed",
        PdfPrintResult::InvalidSharedMemoryRegion => "Invalid shared memory region",
        PdfPrintResult::InvalidSharedMemoryMapping => "Invalid shared memory mapping",
        PdfPrintResult::PageRangeSyntaxError => "Page range syntax error",
        PdfPrintResult::PageRangeInvalidRange => "Page range is invalid (start > end)",
        PdfPrintResult::PageCountExceeded => "Page range exceeds page count",
        PdfPrintResult::PrintingInProgress => "Page is already being printed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_match_the_cc_file() {
        assert_eq!(pdf_print_result_to_string(PdfPrintResult::PrintSuccess), "");
        assert_eq!(
            pdf_print_result_to_string(PdfPrintResult::PageRangeInvalidRange),
            "Page range is invalid (start > end)"
        );
        assert_eq!(
            pdf_print_result_to_string(PdfPrintResult::PrintingInProgress),
            "Page is already being printed"
        );
    }
}
