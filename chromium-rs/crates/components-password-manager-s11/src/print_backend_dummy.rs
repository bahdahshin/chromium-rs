// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/print_backend_dummy.cc`.
//!
//! The C++ file is compiled only when `PRINT_BACKEND_AVAILABLE` is not
//! defined. This port keeps its behaviour, so that code can use a print
//! backend that has no printers. It is not selected on any platform here.

use std::sync::Arc;

use chromium_mojom::printing::mojom::print::ResultCode;
use services_on_device_model_s1::print_backend::{
    PrintBackend, PrinterBasicInfo, PrinterList, PrinterSemanticCapsAndDefaults, SharedPrintBackend,
};

/// `DummyPrintBackend`: a print backend with no printers.
#[derive(Debug, Default)]
pub struct DummyPrintBackend;

impl PrintBackend for DummyPrintBackend {
    fn enumerate_printers(&self, _printer_list: &mut PrinterList) -> ResultCode {
        ResultCode::kFailed
    }

    fn get_default_printer_name(&self, default_printer: &mut String) -> ResultCode {
        default_printer.clear();
        ResultCode::kSuccess
    }

    fn get_printer_basic_info(
        &self,
        _printer_name: &str,
        _printer_info: &mut PrinterBasicInfo,
    ) -> ResultCode {
        ResultCode::kFailed
    }

    fn get_printer_semantic_caps_and_defaults(
        &self,
        _printer_name: &str,
        _printer_info: &mut PrinterSemanticCapsAndDefaults,
    ) -> ResultCode {
        ResultCode::kFailed
    }

    fn get_printer_driver_info(&self, _printer_name: &str) -> Vec<String> {
        Vec::new()
    }

    fn is_valid_printer(&self, _printer_name: &str) -> bool {
        false
    }
}

/// `PrintBackend::CreateInstanceImpl(locale)`: the dummy backend. The locale
/// is not used.
pub fn create_instance_impl<L>(_locale: Option<L>) -> SharedPrintBackend {
    Arc::new(DummyPrintBackend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummy_backend_has_no_printers() {
        let backend = create_instance_impl::<()>(None);
        let mut printers = PrinterList::new();
        assert_eq!(
            backend.enumerate_printers(&mut printers),
            ResultCode::kFailed
        );
        assert!(printers.is_empty());
        assert!(!backend.is_valid_printer("Any printer"));
        assert!(backend.get_printer_driver_info("Any printer").is_empty());
    }

    #[test]
    fn dummy_backend_default_printer_is_empty_success() {
        let backend = create_instance_impl::<()>(None);
        let mut default_printer = String::from("stale");
        assert_eq!(
            backend.get_default_printer_name(&mut default_printer),
            ResultCode::kSuccess
        );
        assert!(default_printer.is_empty());
    }

    #[test]
    fn dummy_backend_printer_queries_fail() {
        let backend = create_instance_impl::<()>(None);
        let mut basic = PrinterBasicInfo::default();
        assert_eq!(
            backend.get_printer_basic_info("Any printer", &mut basic),
            ResultCode::kFailed
        );
        let mut caps = PrinterSemanticCapsAndDefaults::default();
        assert_eq!(
            backend.get_printer_semantic_caps_and_defaults("Any printer", &mut caps),
            ResultCode::kFailed
        );
    }
}
