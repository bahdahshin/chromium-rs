// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/printer_provider/printer_provider_print_job.{h,cc}`.

use chromium_base::value::Dict;
use std::rc::Rc;

/// A print job that is forwarded to an extension through the
/// `chrome.printerProvider.onPrintRequested` event.
///
/// The C++ type is move-only. Rust moves are the same, and the type has no
/// destructor of its own.
#[derive(Debug, Default)]
pub struct PrinterProviderPrintJob {
    /// The id of the printer that should handle the print job, formatted as
    /// `<extension_id>:<printer_id>`.
    pub printer_id: String,
    /// The print job title. C++ `std::u16string`, so it is kept as UTF-16
    /// code units and may hold unpaired surrogates.
    pub job_title: Vec<u16>,
    /// The print job ticket.
    pub ticket: Dict,
    /// Content type of the document that should be printed.
    pub content_type: String,
    /// The document data that should be printed. `None` is the null
    /// `scoped_refptr` of C++.
    pub document_bytes: Option<Rc<Vec<u8>>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_job_is_empty() {
        let job = PrinterProviderPrintJob::default();
        assert!(job.printer_id.is_empty());
        assert!(job.job_title.is_empty());
        assert!(job.ticket.is_empty());
        assert!(job.content_type.is_empty());
        assert!(job.document_bytes.is_none());
    }
}
