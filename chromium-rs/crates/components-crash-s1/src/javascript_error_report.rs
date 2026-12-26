// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/content/browser/error_reporting/javascript_error_report.h`.

/// The window type of the JavaScript context that reported an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowType {
    /// No browser found, thus no window exists.
    NoBrowser,
    /// Valid window types.
    RegularTabbed,
    WebApp,
    SystemWebApp,
}

/// The system that created the error report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceSystem {
    #[default]
    Unknown,
    CrashReportApi,
    WebUiObserver,
    DevToolsObserver,
    ExtensionObserver,
}

/// A report about a JavaScript error that we might want to send back to Google
/// so it can be fixed. Fill in the fields and then call
/// `JsErrorReportProcessor::send_error_report()`.
///
/// The text fields are bytes, as the C++ `std::string` fields are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JavaScriptErrorReport {
    /// The error message. Must be present.
    pub message: Vec<u8>,
    /// URL of the resource that threw or reported the error. Generally the URL
    /// of the JavaScript, not the page's URL. Must include the protocol but not
    /// query, fragment, or other privacy-sensitive details.
    pub url: Vec<u8>,
    /// The system that created the error report.
    pub source_system: SourceSystem,
    /// Name of the product where the error occurred. If empty, use the product
    /// variant of Chrome that is hosting the extension.
    pub product: Vec<u8>,
    /// Version of the product where the error occurred. If empty, use the
    /// version of Chrome that is hosting the extension.
    pub version: Vec<u8>,
    /// Line number where the error occurred. Not sent if not present.
    pub line_number: Option<i32>,
    /// Column number where the error occurred. Not sent if not present.
    pub column_number: Option<i32>,
    /// The stack trace for the error. Not sent if not present.
    pub stack_trace: Option<Vec<u8>>,
    /// The application locale. Not sent if not present.
    pub app_locale: Option<Vec<u8>>,
    /// URL of the page the user was on when the error occurred. Must include
    /// the protocol but not query, fragment, or other privacy-sensitive details.
    pub page_url: Option<Vec<u8>>,
    /// A debug_id used to tie the JavaScript back to a source map in the crash
    /// reporting backend. Matches the debug_id in the symbol upload system.
    pub debug_id: Option<Vec<u8>>,
    /// Uptime of the renderer process in milliseconds. 0 if the callee
    /// `web_contents` is null or the renderer process does not exist.
    pub renderer_process_uptime_ms: i32,
    /// The window type of the JS context that reported this error.
    pub window_type: Option<WindowType>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_report_has_no_optional_fields() {
        let report = JavaScriptErrorReport::default();
        assert!(report.message.is_empty());
        assert!(report.url.is_empty());
        assert_eq!(report.source_system, SourceSystem::Unknown);
        assert!(report.product.is_empty());
        assert!(report.version.is_empty());
        assert_eq!(report.line_number, None);
        assert_eq!(report.column_number, None);
        assert_eq!(report.stack_trace, None);
        assert_eq!(report.app_locale, None);
        assert_eq!(report.page_url, None);
        assert_eq!(report.debug_id, None);
        assert_eq!(report.renderer_process_uptime_ms, 0);
        assert_eq!(report.window_type, None);
    }

    #[test]
    fn copy_and_assign_keep_all_fields() {
        let report = JavaScriptErrorReport {
            message: b"boom".to_vec(),
            source_system: SourceSystem::WebUiObserver,
            line_number: Some(3),
            window_type: Some(WindowType::WebApp),
            ..Default::default()
        };
        let copied = report.clone();
        assert_eq!(copied, report);
        let mut assigned = JavaScriptErrorReport::default();
        assigned.clone_from(&report);
        assert_eq!(assigned, report);
    }
}
