// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/content/browser/error_reporting/js_error_report_processor.cc`.
//!
//! The C++ class holds a process-wide default processor. Here the default lives
//! in a per-thread slot, as the rules of this port require for global state.
//! The browser context is passed as `&dyn Any`, so that the embedder can
//! downcast it to its own type (the C++ passes `content::BrowserContext*`).

use std::any::Any;
use std::cell::RefCell;
use std::sync::Arc;

use crate::javascript_error_report::JavaScriptErrorReport;

/// Interface that exposes the `send_error_report()` function.
///
/// Several reports can be in flight at the same time, each on a different
/// sequence, so implementations are shared through `Arc` and must be
/// `Send + Sync`.
pub trait JsErrorReportProcessor: Send + Sync {
    /// Sends a report of an error in JavaScript (such as an unhandled
    /// exception) to the error collection service. Returns after the sending is
    /// started. `completion_callback` runs when the report send completes or
    /// fails.
    fn send_error_report(
        &self,
        error_report: JavaScriptErrorReport,
        completion_callback: Box<dyn FnOnce() + Send>,
        browser_context: Option<&dyn Any>,
    );
}

thread_local! {
    // The processor that `get()` returns. None until one is set.
    static DEFAULT_PROCESSOR: RefCell<Option<Arc<dyn JsErrorReportProcessor>>> =
        const { RefCell::new(None) };
}

/// Returns the current implementation of `JsErrorReportProcessor`, or `None`
/// if none was set. Callers should check for `None`.
pub fn get() -> Option<Arc<dyn JsErrorReportProcessor>> {
    DEFAULT_PROCESSOR.with(|slot| slot.borrow().clone())
}

/// Sets the processor that `get()` returns. The previous processor, if any, is
/// released after the slot is no longer borrowed, because dropping it can run
/// code.
pub fn set_default(processor: Option<Arc<dyn JsErrorReportProcessor>>) {
    let previous = DEFAULT_PROCESSOR.with(|slot| slot.replace(processor));
    drop(previous);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Recorder {
        sent: Mutex<Vec<Vec<u8>>>,
    }

    impl JsErrorReportProcessor for Recorder {
        fn send_error_report(
            &self,
            error_report: JavaScriptErrorReport,
            completion_callback: Box<dyn FnOnce() + Send>,
            _browser_context: Option<&dyn Any>,
        ) {
            if let Ok(mut sent) = self.sent.lock() {
                sent.push(error_report.message);
            }
            completion_callback();
        }
    }

    #[test]
    fn get_is_none_until_set() {
        set_default(None);
        assert!(get().is_none());
    }

    #[test]
    fn set_default_is_returned_by_get_and_used() {
        let recorder = Arc::new(Recorder {
            sent: Mutex::new(Vec::new()),
        });
        set_default(Some(recorder.clone()));
        let processor = get();
        assert!(processor.is_some());
        let done = Arc::new(Mutex::new(false));
        let done_clone = done.clone();
        if let Some(processor) = processor {
            processor.send_error_report(
                JavaScriptErrorReport {
                    message: b"oops".to_vec(),
                    ..Default::default()
                },
                Box::new(move || {
                    if let Ok(mut flag) = done_clone.lock() {
                        *flag = true;
                    }
                }),
                None,
            );
        }
        assert!(matches!(done.lock().map(|flag| *flag), Ok(true)));
        assert_eq!(
            recorder
                .sent
                .lock()
                .map(|sent| sent.clone())
                .unwrap_or_default(),
            vec![b"oops".to_vec()]
        );
        set_default(None);
        assert!(get().is_none());
    }
}
