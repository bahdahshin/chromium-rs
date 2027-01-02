// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/os_feedback_ui/backend/feedback_service_provider.{h,cc}`: the
//! mojo service of the feedback app, and the timing metrics of the app.
//!
//! The metrics go to the [`Histograms`] handle that the constructor takes, and
//! the times come from the [`Clock`] it takes, instead of the process-wide UMA
//! system and `base::Time::Now()`.
//!
//! The `FeedbackServiceProvider` mojo interface is not in `chromium-mojom`, so
//! its methods are [`FeedbackServiceProviderInterface`]. The receiver is bound
//! to a small target that holds a `Weak` reference to the state, so that the
//! receiver does not keep the provider alive.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use ash_webui_s1::os_feedback_histogram_util::{
    emit_feedback_app_exit_path, emit_feedback_app_help_content_outcome,
    emit_feedback_app_help_content_search_result_count, emit_feedback_app_open_duration,
    emit_feedback_app_post_submit_action, emit_feedback_app_pre_submit_action,
    emit_feedback_app_time_on_confirmation_page, emit_feedback_app_time_on_search_page,
    emit_feedback_app_time_on_share_data_page, FeedbackAppExitPath, FeedbackAppHelpContentOutcome,
    FeedbackAppPostSubmitAction, FeedbackAppPreSubmitAction,
};
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use google_apis_gaia_s1::gaia_auth_util::is_google_internal_account_email;

use crate::os_feedback_delegate::{
    GetScreenshotPngCallback, OsFeedbackDelegate, SendReportCallback,
};
use crate::os_feedback_mojom::{FeedbackContext, Report};

/// `FeedbackServiceProvider::GetFeedbackContextCallback`.
pub type GetFeedbackContextCallback = Box<dyn FnOnce(FeedbackContext)>;

/// The mojo interface `os_feedback_ui.mojom.FeedbackServiceProvider`.
pub trait FeedbackServiceProviderInterface {
    /// `GetFeedbackContext() => (FeedbackContext feedback_context)`.
    fn get_feedback_context(&self, callback: GetFeedbackContextCallback);
    /// `GetScreenshotPng() => (array<uint8> png_data)`.
    fn get_screenshot_png(&self, callback: GetScreenshotPngCallback);
    /// `SendReport(Report report) => (SendReportStatus status)`.
    fn send_report(&self, report: Report, callback: SendReportCallback);
    fn open_diagnostics_app(&self);
    fn open_explore_app(&self);
    fn open_metrics_dialog(&self);
    fn open_system_info_dialog(&self, include_tab_info: bool);
    fn open_autofill_dialog(&self, autofill_metadata: &str);
    fn record_post_submit_action(&self, action: FeedbackAppPostSubmitAction);
    fn record_pre_submit_action(&self, action: FeedbackAppPreSubmitAction);
    fn record_exit_path(&self, exit_path: FeedbackAppExitPath);
    fn record_help_content_outcome(&self, outcome: FeedbackAppHelpContentOutcome);
    fn record_help_content_search_result_count(&self, count: i32);
}

/// `IsInternalAccount`: whether the email is a Google internal account.
pub fn is_internal_account(email: Option<&str>) -> bool {
    email.is_some_and(is_google_internal_account_email)
}

/// `EmitTimeOnEachPageMetrics`: the time on the search, share data and
/// confirmation pages. Nothing is recorded unless the feedback was sent.
pub fn emit_time_on_each_page_metrics(
    histograms: &Histograms,
    clock: &dyn Clock,
    feedback_sent: bool,
    app_open_timestamp: Time,
    share_data_page_open_timestamp: Time,
    share_data_page_close_timestamp: Time,
) {
    if feedback_sent {
        let search_page_open_duration = share_data_page_open_timestamp - app_open_timestamp;
        let share_data_page_open_duration =
            share_data_page_close_timestamp - share_data_page_open_timestamp;
        let confirmation_page_open_duration = clock.now() - share_data_page_close_timestamp;

        emit_feedback_app_time_on_search_page(histograms, search_page_open_duration);
        emit_feedback_app_time_on_share_data_page(histograms, share_data_page_open_duration);
        emit_feedback_app_time_on_confirmation_page(histograms, confirmation_page_open_duration);
    }
}

/// The state that the mojo calls reach through a `Weak` reference.
struct Inner {
    feedback_delegate: Box<dyn OsFeedbackDelegate>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// Timestamp of when the app was opened. Used to calculate a duration for
    /// metrics.
    app_open_timestamp: Cell<Time>,
    share_data_page_open_timestamp: Cell<Time>,
    share_data_page_close_timestamp: Cell<Time>,
    feedback_sent: Cell<bool>,
}

impl Inner {
    fn get_feedback_context(&self, callback: GetFeedbackContextCallback) {
        // The delegate is asked in the order of the C++: page url, email, Wifi
        // debug logs.
        let page_url = self.feedback_delegate.get_last_active_page_url();
        let email = self.feedback_delegate.get_signed_in_user_email();
        let wifi_debug_logs_allowed = self.feedback_delegate.is_wifi_debug_logs_allowed();
        let feedback_context = FeedbackContext {
            is_internal_account: is_internal_account(email.as_deref()),
            email,
            wifi_debug_logs_allowed,
            page_url,
            ..FeedbackContext::default()
        };
        callback(feedback_context);
    }

    fn send_report(&self, mut report: Report, callback: SendReportCallback) {
        report.feedback_context.is_internal_account =
            is_internal_account(self.feedback_delegate.get_signed_in_user_email().as_deref());
        self.feedback_delegate.send_report(report, callback);
        self.share_data_page_close_timestamp.set(self.clock.now());
        self.feedback_sent.set(true);
    }

    fn record_post_submit_action(&self, action: FeedbackAppPostSubmitAction) {
        if action == FeedbackAppPostSubmitAction::SendNewReport {
            emit_time_on_each_page_metrics(
                &self.histograms,
                self.clock.as_ref(),
                self.feedback_sent.get(),
                self.app_open_timestamp.get(),
                self.share_data_page_open_timestamp.get(),
                self.share_data_page_close_timestamp.get(),
            );
            self.feedback_sent.set(false);
            self.app_open_timestamp.set(self.clock.now());
        }
        emit_feedback_app_post_submit_action(&self.histograms, action);
    }

    fn record_help_content_outcome(&self, outcome: FeedbackAppHelpContentOutcome) {
        if outcome == FeedbackAppHelpContentOutcome::ContinueHelpContentClicked
            || outcome == FeedbackAppHelpContentOutcome::ContinueNoHelpContentClicked
        {
            self.share_data_page_open_timestamp.set(self.clock.now());
        }
        emit_feedback_app_help_content_outcome(&self.histograms, outcome);
    }
}

impl FeedbackServiceProviderInterface for Inner {
    fn get_feedback_context(&self, callback: GetFeedbackContextCallback) {
        Inner::get_feedback_context(self, callback);
    }

    fn get_screenshot_png(&self, callback: GetScreenshotPngCallback) {
        self.feedback_delegate.get_screenshot_png(callback);
    }

    fn send_report(&self, report: Report, callback: SendReportCallback) {
        Inner::send_report(self, report, callback);
    }

    fn open_diagnostics_app(&self) {
        self.feedback_delegate.open_diagnostics_app();
    }

    fn open_explore_app(&self) {
        self.feedback_delegate.open_explore_app();
    }

    fn open_metrics_dialog(&self) {
        self.feedback_delegate.open_metrics_dialog();
    }

    fn open_system_info_dialog(&self, include_tab_info: bool) {
        self.feedback_delegate
            .open_system_info_dialog(include_tab_info);
    }

    fn open_autofill_dialog(&self, autofill_metadata: &str) {
        self.feedback_delegate
            .open_autofill_metadata_dialog(autofill_metadata);
    }

    fn record_post_submit_action(&self, action: FeedbackAppPostSubmitAction) {
        Inner::record_post_submit_action(self, action);
    }

    fn record_pre_submit_action(&self, action: FeedbackAppPreSubmitAction) {
        emit_feedback_app_pre_submit_action(&self.histograms, action);
    }

    fn record_exit_path(&self, exit_path: FeedbackAppExitPath) {
        emit_feedback_app_exit_path(&self.histograms, exit_path);
    }

    fn record_help_content_outcome(&self, outcome: FeedbackAppHelpContentOutcome) {
        Inner::record_help_content_outcome(self, outcome);
    }

    fn record_help_content_search_result_count(&self, count: i32) {
        emit_feedback_app_help_content_search_result_count(&self.histograms, count);
    }
}

/// The target of the mojo receiver. It holds a `Weak` reference, so that the
/// receiver, which the provider owns, does not keep the provider alive.
struct ReceiverTarget {
    inner: Weak<Inner>,
}

/// Forwards each call to the provider while it is alive.
impl FeedbackServiceProviderInterface for ReceiverTarget {
    fn get_feedback_context(&self, callback: GetFeedbackContextCallback) {
        if let Some(inner) = self.inner.upgrade() {
            FeedbackServiceProviderInterface::get_feedback_context(inner.as_ref(), callback);
        }
    }

    fn get_screenshot_png(&self, callback: GetScreenshotPngCallback) {
        if let Some(inner) = self.inner.upgrade() {
            FeedbackServiceProviderInterface::get_screenshot_png(inner.as_ref(), callback);
        }
    }

    fn send_report(&self, report: Report, callback: SendReportCallback) {
        if let Some(inner) = self.inner.upgrade() {
            FeedbackServiceProviderInterface::send_report(inner.as_ref(), report, callback);
        }
    }

    fn open_diagnostics_app(&self) {
        if let Some(inner) = self.inner.upgrade() {
            inner.open_diagnostics_app();
        }
    }

    fn open_explore_app(&self) {
        if let Some(inner) = self.inner.upgrade() {
            inner.open_explore_app();
        }
    }

    fn open_metrics_dialog(&self) {
        if let Some(inner) = self.inner.upgrade() {
            inner.open_metrics_dialog();
        }
    }

    fn open_system_info_dialog(&self, include_tab_info: bool) {
        if let Some(inner) = self.inner.upgrade() {
            inner.open_system_info_dialog(include_tab_info);
        }
    }

    fn open_autofill_dialog(&self, autofill_metadata: &str) {
        if let Some(inner) = self.inner.upgrade() {
            inner.open_autofill_dialog(autofill_metadata);
        }
    }

    fn record_post_submit_action(&self, action: FeedbackAppPostSubmitAction) {
        if let Some(inner) = self.inner.upgrade() {
            Inner::record_post_submit_action(inner.as_ref(), action);
        }
    }

    fn record_pre_submit_action(&self, action: FeedbackAppPreSubmitAction) {
        if let Some(inner) = self.inner.upgrade() {
            inner.record_pre_submit_action(action);
        }
    }

    fn record_exit_path(&self, exit_path: FeedbackAppExitPath) {
        if let Some(inner) = self.inner.upgrade() {
            inner.record_exit_path(exit_path);
        }
    }

    fn record_help_content_outcome(&self, outcome: FeedbackAppHelpContentOutcome) {
        if let Some(inner) = self.inner.upgrade() {
            Inner::record_help_content_outcome(inner.as_ref(), outcome);
        }
    }

    fn record_help_content_search_result_count(&self, count: i32) {
        if let Some(inner) = self.inner.upgrade() {
            inner.record_help_content_search_result_count(count);
        }
    }
}

/// `FeedbackServiceProvider`: answers the feedback app and records its metrics.
pub struct FeedbackServiceProvider {
    inner: Rc<Inner>,
    receiver: RefCell<Option<Receiver<dyn FeedbackServiceProviderInterface>>>,
}

impl FeedbackServiceProvider {
    /// Creates the provider. The app is open from now on, as in C++.
    pub fn new(
        feedback_delegate: Box<dyn OsFeedbackDelegate>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        let app_open_timestamp = clock.now();
        Self {
            inner: Rc::new(Inner {
                feedback_delegate,
                clock,
                histograms,
                app_open_timestamp: Cell::new(app_open_timestamp),
                share_data_page_open_timestamp: Cell::new(Time::default()),
                share_data_page_close_timestamp: Cell::new(Time::default()),
                feedback_sent: Cell::new(false),
            }),
            receiver: RefCell::new(None),
        }
    }

    /// `BindInterface`: binds `receiver`. A receiver bound before is reset
    /// first.
    pub fn bind_interface(&self, receiver: PendingReceiver<dyn FeedbackServiceProviderInterface>) {
        // The old receiver is reset before the new one is bound.
        let old = self.receiver.borrow_mut().take();
        drop(old);
        let target: Rc<dyn FeedbackServiceProviderInterface> = Rc::new(ReceiverTarget {
            inner: Rc::downgrade(&self.inner),
        });
        let bound = receiver.bind(target);
        *self.receiver.borrow_mut() = Some(bound);
    }

    /// Whether a receiver is bound.
    pub fn has_receiver(&self) -> bool {
        self.receiver.borrow().is_some()
    }
}

impl FeedbackServiceProviderInterface for FeedbackServiceProvider {
    fn get_feedback_context(&self, callback: GetFeedbackContextCallback) {
        Inner::get_feedback_context(self.inner.as_ref(), callback);
    }

    fn get_screenshot_png(&self, callback: GetScreenshotPngCallback) {
        FeedbackServiceProviderInterface::get_screenshot_png(self.inner.as_ref(), callback);
    }

    fn send_report(&self, report: Report, callback: SendReportCallback) {
        Inner::send_report(self.inner.as_ref(), report, callback);
    }

    fn open_diagnostics_app(&self) {
        self.inner.open_diagnostics_app();
    }

    fn open_explore_app(&self) {
        self.inner.open_explore_app();
    }

    fn open_metrics_dialog(&self) {
        self.inner.open_metrics_dialog();
    }

    fn open_system_info_dialog(&self, include_tab_info: bool) {
        self.inner.open_system_info_dialog(include_tab_info);
    }

    fn open_autofill_dialog(&self, autofill_metadata: &str) {
        self.inner.open_autofill_dialog(autofill_metadata);
    }

    fn record_post_submit_action(&self, action: FeedbackAppPostSubmitAction) {
        Inner::record_post_submit_action(self.inner.as_ref(), action);
    }

    fn record_pre_submit_action(&self, action: FeedbackAppPreSubmitAction) {
        self.inner.record_pre_submit_action(action);
    }

    fn record_exit_path(&self, exit_path: FeedbackAppExitPath) {
        self.inner.record_exit_path(exit_path);
    }

    fn record_help_content_outcome(&self, outcome: FeedbackAppHelpContentOutcome) {
        Inner::record_help_content_outcome(self.inner.as_ref(), outcome);
    }

    fn record_help_content_search_result_count(&self, count: i32) {
        self.inner.record_help_content_search_result_count(count);
    }
}

/// `~FeedbackServiceProvider`: records the time the app was open, and the time
/// on each page if the feedback was sent.
impl Drop for FeedbackServiceProvider {
    fn drop(&mut self) {
        let inner = &self.inner;
        let app_open_duration = inner.clock.now() - inner.app_open_timestamp.get();
        emit_feedback_app_open_duration(&inner.histograms, app_open_duration);

        emit_time_on_each_page_metrics(
            &inner.histograms,
            inner.clock.as_ref(),
            inner.feedback_sent.get(),
            inner.app_open_timestamp.get(),
            inner.share_data_page_open_timestamp.get(),
            inner.share_data_page_close_timestamp.get(),
        );
    }
}

#[cfg(test)]
mod tests;
