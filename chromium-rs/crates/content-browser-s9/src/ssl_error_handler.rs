// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/ssl/ssl_error_handler.h` and `.cc`.
//!
//! The handler holds one SSL error of a request, and passes the decision of
//! the user on to the delegate: cancel, deny, or continue. The delegate is
//! held through a weak pointer, as the C++ `base::WeakPtr<Delegate>` is.
//!
//! The C++ `CHECK_CURRENTLY_ON(BrowserThread::UI)` calls are made through the
//! [`BrowserThreadRuntime`] that the caller passes in. The handler holds
//! `Rc`-based delegates and is `!Send`.

use std::rc::{Rc, Weak};

use content_public_s1::browser_thread::{
    check_currently_on, BrowserThreadId, BrowserThreadRuntime,
};
use net_base_s2::net_error_list::{Error, ERR_ABORTED};
use net_ssl_s1::ssl_info::SSLInfo;
use url_s2::gurl::GURL;

/// `SSLErrorHandler::Delegate`.
pub trait SSLErrorHandlerDelegate {
    /// `CancelSSLRequest`: called when the handler decides to cancel the
    /// request because of the SSL error.
    fn cancel_ssl_request(&self, error: Error, ssl_info: &SSLInfo);

    /// `ContinueSSLRequest`: called when the handler decides to continue the
    /// request despite the SSL error.
    fn continue_ssl_request(&self);
}

/// `SSLErrorHandler`.
///
/// `W` is the WebContents type. The handler keeps only the reference, so it
/// takes any `W` and does not need the associated types of the WebContents
/// trait.
pub struct SSLErrorHandler<'a, W: ?Sized> {
    /// `delegate_`. `None` if the C++ weak pointer is null.
    delegate: Option<Weak<dyn SSLErrorHandlerDelegate>>,
    /// The URL for the request that generated the error.
    request_url: GURL,
    /// Whether this request is for the primary main frame's html.
    is_primary_main_frame_request: bool,
    /// The SSL info associated with the request that generated the error.
    ssl_info: SSLInfo,
    /// A net error code describing the error that occurred.
    cert_error: Error,
    /// True if the error is from a host requiring certificate errors to be
    /// fatal.
    fatal: bool,
    /// The WebContents associated with the request that generated the error.
    /// `None` if the C++ pointer is null.
    web_contents: Option<&'a W>,
    /// The thread state, for the `CHECK_CURRENTLY_ON(BrowserThread::UI)` calls.
    runtime: &'a dyn BrowserThreadRuntime,
}

impl<'a, W: ?Sized> SSLErrorHandler<'a, W> {
    /// The constructor. `delegate` is `None` for a null weak pointer.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        runtime: &'a dyn BrowserThreadRuntime,
        web_contents: Option<&'a W>,
        delegate: Option<Weak<dyn SSLErrorHandlerDelegate>>,
        is_primary_main_frame_request: bool,
        url: GURL,
        net_error: Error,
        ssl_info: SSLInfo,
        fatal: bool,
    ) -> Self {
        check_currently_on(runtime, BrowserThreadId::Ui);
        SSLErrorHandler {
            delegate,
            request_url: url,
            is_primary_main_frame_request,
            ssl_info,
            cert_error: net_error,
            fatal,
            web_contents,
            runtime,
        }
    }

    /// `ssl_info()`.
    pub fn ssl_info(&self) -> &SSLInfo {
        &self.ssl_info
    }

    /// `request_url()`.
    pub fn request_url(&self) -> &GURL {
        &self.request_url
    }

    /// `is_primary_main_frame_request()`.
    pub fn is_primary_main_frame_request(&self) -> bool {
        self.is_primary_main_frame_request
    }

    /// `web_contents()`: `None` if the C++ pointer is null.
    pub fn web_contents(&self) -> Option<&'a W> {
        self.web_contents
    }

    /// `cert_error()`.
    pub fn cert_error(&self) -> Error {
        self.cert_error
    }

    /// `fatal()`.
    pub fn fatal(&self) -> bool {
        self.fatal
    }

    /// The delegate, if the weak pointer is set and the delegate is alive.
    fn delegate(&self) -> Option<Rc<dyn SSLErrorHandlerDelegate>> {
        self.delegate.as_ref().and_then(Weak::upgrade)
    }

    /// `CancelRequest()`: cancels the associated request.
    pub fn cancel_request(&self) {
        check_currently_on(self.runtime, BrowserThreadId::Ui);
        if let Some(delegate) = self.delegate() {
            delegate.cancel_ssl_request(ERR_ABORTED, self.ssl_info());
        }
    }

    /// `ContinueRequest()`: continues the request ignoring any previous errors.
    /// Some errors cannot be ignored, in which case the request is canceled.
    pub fn continue_request(&self) {
        check_currently_on(self.runtime, BrowserThreadId::Ui);
        if let Some(delegate) = self.delegate() {
            delegate.continue_ssl_request();
        }
    }

    /// `DenyRequest()`: cancels the request and marks it as denied, with the
    /// error of the handler.
    pub fn deny_request(&self) {
        check_currently_on(self.runtime, BrowserThreadId::Ui);
        if let Some(delegate) = self.delegate() {
            delegate.cancel_ssl_request(self.cert_error, self.ssl_info());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::{ERR_CERT_AUTHORITY_INVALID, OK};
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// A thread state whose current thread is the UI thread while `on_ui` is set.
    struct FakeRuntime {
        on_ui: AtomicBool,
    }

    impl BrowserThreadRuntime for FakeRuntime {
        fn is_thread_initialized(&self, _identifier: BrowserThreadId) -> bool {
            true
        }
        fn currently_on(&self, identifier: BrowserThreadId) -> bool {
            identifier == BrowserThreadId::Ui && self.on_ui.load(Ordering::SeqCst)
        }
        fn get_current_thread_identifier(&self) -> Option<BrowserThreadId> {
            self.on_ui
                .load(Ordering::SeqCst)
                .then_some(BrowserThreadId::Ui)
        }
        fn delete_soon(&self, _identifier: BrowserThreadId, _task: Box<dyn FnOnce()>) -> bool {
            false
        }
        fn run_all_pending_tasks_on_thread_for_testing(&self, _identifier: BrowserThreadId) {}
    }

    /// The UI thread. Its state is never changed.
    static UI_RUNTIME: FakeRuntime = FakeRuntime {
        on_ui: AtomicBool::new(true),
    };

    /// A thread that is not the UI thread. Its state is never changed.
    static OFF_UI_RUNTIME: FakeRuntime = FakeRuntime {
        on_ui: AtomicBool::new(false),
    };

    /// Records the calls of the handler.
    #[derive(Default)]
    struct RecordingDelegate {
        calls: RefCell<Vec<(&'static str, Error)>>,
    }

    impl SSLErrorHandlerDelegate for RecordingDelegate {
        fn cancel_ssl_request(&self, error: Error, _ssl_info: &SSLInfo) {
            self.calls.borrow_mut().push(("cancel", error));
        }

        fn continue_ssl_request(&self) {
            self.calls.borrow_mut().push(("continue", OK));
        }
    }

    fn handler<'a>(delegate: &Rc<RecordingDelegate>, fatal: bool) -> SSLErrorHandler<'a, ()> {
        let weak: Weak<dyn SSLErrorHandlerDelegate> = Rc::downgrade(delegate) as _;
        SSLErrorHandler::new(
            &UI_RUNTIME,
            None,
            Some(weak),
            true,
            url_parse_s1::gurl("https://example.com/"),
            ERR_CERT_AUTHORITY_INVALID,
            SSLInfo::default(),
            fatal,
        )
    }

    #[test]
    fn accessors_return_the_constructor_arguments() {
        let delegate = Rc::new(RecordingDelegate::default());
        let handler = handler(&delegate, true);
        assert_eq!(
            handler.request_url(),
            &url_parse_s1::gurl("https://example.com/")
        );
        assert!(handler.is_primary_main_frame_request());
        assert_eq!(handler.cert_error(), ERR_CERT_AUTHORITY_INVALID);
        assert!(handler.fatal());
        assert!(handler.web_contents().is_none());
    }

    #[test]
    fn cancel_request_cancels_with_err_aborted() {
        let delegate = Rc::new(RecordingDelegate::default());
        handler(&delegate, false).cancel_request();
        assert_eq!(*delegate.calls.borrow(), vec![("cancel", ERR_ABORTED)]);
    }

    #[test]
    fn deny_request_cancels_with_the_cert_error() {
        let delegate = Rc::new(RecordingDelegate::default());
        handler(&delegate, false).deny_request();
        assert_eq!(
            *delegate.calls.borrow(),
            vec![("cancel", ERR_CERT_AUTHORITY_INVALID)]
        );
    }

    #[test]
    fn continue_request_continues() {
        let delegate = Rc::new(RecordingDelegate::default());
        handler(&delegate, false).continue_request();
        assert_eq!(*delegate.calls.borrow(), vec![("continue", OK)]);
    }

    #[test]
    fn no_call_reaches_a_dropped_delegate() {
        let delegate = Rc::new(RecordingDelegate::default());
        let handler = handler(&delegate, false);
        drop(delegate);
        handler.cancel_request();
        handler.deny_request();
        handler.continue_request();
    }

    #[test]
    fn a_null_delegate_does_nothing() {
        let handler = SSLErrorHandler::<()>::new(
            &UI_RUNTIME,
            None,
            None,
            false,
            url_parse_s1::gurl("https://example.com/"),
            ERR_CERT_AUTHORITY_INVALID,
            SSLInfo::default(),
            false,
        );
        handler.cancel_request();
        handler.deny_request();
        handler.continue_request();
    }
    #[test]
    #[should_panic(expected = "CHECK_CURRENTLY_ON failed")]
    fn the_constructor_checks_the_ui_thread() {
        let _ = SSLErrorHandler::<()>::new(
            &OFF_UI_RUNTIME,
            None,
            None,
            false,
            url_parse_s1::gurl("https://example.com/"),
            ERR_CERT_AUTHORITY_INVALID,
            SSLInfo::default(),
            false,
        );
    }

    #[test]
    #[should_panic(expected = "CHECK_CURRENTLY_ON failed")]
    fn the_requests_check_the_ui_thread() {
        let runtime = FakeRuntime {
            on_ui: AtomicBool::new(true),
        };
        let delegate = Rc::new(RecordingDelegate::default());
        let weak: Weak<dyn SSLErrorHandlerDelegate> = Rc::downgrade(&delegate) as _;
        let handler = SSLErrorHandler::<()>::new(
            &runtime,
            None,
            Some(weak),
            false,
            url_parse_s1::gurl("https://example.com/"),
            ERR_CERT_AUTHORITY_INVALID,
            SSLInfo::default(),
            false,
        );
        runtime.on_ui.store(false, Ordering::SeqCst);
        handler.continue_request();
    }
}
