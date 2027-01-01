// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `feedback_service_provider_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ash_webui_s1::os_feedback_histogram_util::FeedbackAppPostSubmitAction;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock};
use chromium_mojom::bindings::{pipe, Remote};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::{FeedbackServiceProvider, FeedbackServiceProviderInterface};
use crate::os_feedback_delegate::{
    GetScreenshotPngCallback, OsFeedbackDelegate, SendReportCallback,
};
use crate::os_feedback_mojom::{FeedbackContext, Report, SendReportStatus};

const PAGE_URL: &str = "https://www.google.com/";
const SIGNED_IN_USER_EMAIL: &str = "test_user_email@test.com";
const SIGNED_IN_INTERNAL_USER_EMAIL: &str = "test_user_email@google.com";
const FEEDBACK_APP_POST_SUBMIT_ACTION: &str = "Feedback.ChromeOSApp.PostSubmitAction";
const FAKE_PNG_DATA: [u8; 8] = [42, 22, 26, 13, 7, 16, 8, 2];

/// The C++ `TestOsFeedbackDelegate`. Its global `kUseInternalUserEmail` is the
/// shared `use_internal_user_email` flag here.
struct TestOsFeedbackDelegate {
    use_internal_user_email: Rc<Cell<bool>>,
}

impl OsFeedbackDelegate for TestOsFeedbackDelegate {
    fn is_child_account(&self) -> bool {
        false
    }

    fn get_last_active_page_url(&self) -> Option<GURL> {
        Some(gurl(PAGE_URL))
    }

    fn get_signed_in_user_email(&self) -> Option<String> {
        Some(
            if self.use_internal_user_email.get() {
                SIGNED_IN_INTERNAL_USER_EMAIL
            } else {
                SIGNED_IN_USER_EMAIL
            }
            .to_string(),
        )
    }

    fn is_wifi_debug_logs_allowed(&self) -> bool {
        false
    }

    fn get_screenshot_png(&self, callback: GetScreenshotPngCallback) {
        callback(&FAKE_PNG_DATA);
    }

    fn send_report(&self, _report: Report, callback: SendReportCallback) {
        callback(SendReportStatus::Success);
    }

    fn open_diagnostics_app(&self) {}

    fn open_explore_app(&self) {}

    fn open_metrics_dialog(&self) {}

    fn open_system_info_dialog(&self, _include_tab_info: bool) {}

    fn open_autofill_metadata_dialog(&self, _autofill_metadata: &str) {}
}

/// The test fixture: a provider bound to a mojo pipe, and a remote for it.
struct Fixture {
    queue: TaskQueue,
    use_internal_user_email: Rc<Cell<bool>>,
    histograms: Histograms,
    provider: FeedbackServiceProvider,
    provider_remote: Remote<dyn FeedbackServiceProviderInterface>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let use_internal_user_email = Rc::new(Cell::new(false));
        let histograms = Histograms::default();
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        let provider = FeedbackServiceProvider::new(
            Box::new(TestOsFeedbackDelegate {
                use_internal_user_email: use_internal_user_email.clone(),
            }),
            clock,
            histograms.clone(),
        );
        let (pending_remote, pending_receiver) = pipe(&queue);
        provider.bind_interface(pending_receiver);
        let provider_remote = pending_remote.bind();
        Self {
            queue,
            use_internal_user_email,
            histograms,
            provider,
            provider_remote,
        }
    }

    /// Calls `GetFeedbackContext` through the remote and runs the queue.
    fn get_feedback_context_and_wait(&self) -> FeedbackContext {
        let slot = Rc::new(RefCell::new(None));
        let reply = slot.clone();
        self.provider_remote.call(move |provider| {
            provider.get_feedback_context(Box::new(move |context| {
                *reply.borrow_mut() = Some(context);
            }));
        });
        self.queue.run_until_idle();
        let context = slot.borrow_mut().take();
        context.expect("GetFeedbackContext replied")
    }

    /// Calls `GetScreenshotPng` through the remote and runs the queue.
    fn get_screenshot_png_and_wait(&self) -> Vec<u8> {
        let slot = Rc::new(RefCell::new(None));
        let reply = slot.clone();
        self.provider_remote.call(move |provider| {
            provider.get_screenshot_png(Box::new(move |png| {
                *reply.borrow_mut() = Some(png.to_vec());
            }));
        });
        self.queue.run_until_idle();
        let png = slot.borrow_mut().take();
        png.expect("GetScreenshotPng replied")
    }

    /// Calls `SendReport` through the remote and runs the queue.
    fn send_report_and_wait(&self, report: Report) -> SendReportStatus {
        let slot = Rc::new(RefCell::new(None));
        let reply = slot.clone();
        self.provider_remote.call(move |provider| {
            provider.send_report(
                report,
                Box::new(move |status| {
                    *reply.borrow_mut() = Some(status);
                }),
            );
        });
        self.queue.run_until_idle();
        let status = slot.borrow_mut().take();
        status.expect("SendReport replied")
    }
}

#[test]
fn get_feedback_context() {
    let fixture = Fixture::new();
    fixture.use_internal_user_email.set(true);
    let internal_feedback_context = fixture.get_feedback_context_and_wait();

    assert_eq!(
        Some(SIGNED_IN_INTERNAL_USER_EMAIL),
        internal_feedback_context.email.as_deref()
    );
    assert_eq!(
        Some(PAGE_URL.as_bytes()),
        internal_feedback_context.page_url.as_ref().map(GURL::spec)
    );
    assert!(internal_feedback_context.is_internal_account);

    fixture.use_internal_user_email.set(false);
    let feedback_context = fixture.get_feedback_context_and_wait();

    assert_eq!(
        Some(SIGNED_IN_USER_EMAIL),
        feedback_context.email.as_deref()
    );
    assert_eq!(
        Some(PAGE_URL.as_bytes()),
        feedback_context.page_url.as_ref().map(GURL::spec)
    );
    assert!(!feedback_context.is_internal_account);
    assert!(!feedback_context.wifi_debug_logs_allowed);
}

#[test]
fn get_screenshot_png() {
    let fixture = Fixture::new();
    let png_data = fixture.get_screenshot_png_and_wait();
    assert_eq!(FAKE_PNG_DATA.to_vec(), png_data);
}

#[test]
fn send_report_success() {
    let fixture = Fixture::new();
    let report = Report {
        feedback_context: FeedbackContext::default(),
        ..Report::default()
    };
    let status = fixture.send_report_and_wait(report);
    assert_eq!(status, SendReportStatus::Success);
}

#[test]
fn record_post_submit_action() {
    let fixture = Fixture::new();
    let click_done_button = FeedbackAppPostSubmitAction::ClickDoneButton as i64;
    assert_eq!(
        0,
        fixture
            .histograms
            .count(FEEDBACK_APP_POST_SUBMIT_ACTION, click_done_button)
    );
    fixture
        .provider
        .record_post_submit_action(FeedbackAppPostSubmitAction::ClickDoneButton);
    assert_eq!(
        1,
        fixture
            .histograms
            .count(FEEDBACK_APP_POST_SUBMIT_ACTION, click_done_button)
    );
}

#[test]
fn reset_receiver_on_bind_interface() {
    // A second instance of the app binds a new receiver. The receiver is reset
    // before the new one is bound.
    let queue = TaskQueue::default();
    let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
    let provider = FeedbackServiceProvider::new(
        Box::new(TestOsFeedbackDelegate {
            use_internal_user_email: Rc::new(Cell::new(false)),
        }),
        clock,
        Histograms::default(),
    );
    let (pending_remote, pending_receiver) = pipe(&queue);
    provider.bind_interface(pending_receiver);
    // Reset the binding done in the setup.
    drop(pending_remote.bind());
    queue.run_until_idle();

    let (pending_remote, pending_receiver) = pipe(&queue);
    provider.bind_interface(pending_receiver);
    queue.run_until_idle();
    assert!(provider.has_receiver());
    let _remote = pending_remote.bind();
}
