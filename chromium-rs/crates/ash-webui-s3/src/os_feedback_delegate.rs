// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/os_feedback_ui/backend/os_feedback_delegate.h`: the services that
//! the feedback app takes from the browser, as a trait.

use url_s2::gurl::GURL;

use crate::os_feedback_mojom::{Report, SendReportStatus};

/// `GetScreenshotPngCallback`: receives the PNG bytes of the screenshot.
pub type GetScreenshotPngCallback = Box<dyn FnOnce(&[u8])>;

/// `SendReportCallback`: receives the status of the report.
pub type SendReportCallback = Box<dyn FnOnce(SendReportStatus)>;

/// `ash::OsFeedbackDelegate`. The methods that the C++ declares non-const take
/// `&self` here, and an implementation keeps its state in cells.
pub trait OsFeedbackDelegate {
    /// Returns the last active page url before the feedback tool is opened if
    /// any.
    fn get_last_active_page_url(&self) -> Option<GURL>;
    /// Returns the normalized email address of the signed-in user associated
    /// with the browser context, if any.
    fn get_signed_in_user_email(&self) -> Option<String>;
    /// Returns whether Wifi debug logs are allowed for the user.
    fn is_wifi_debug_logs_allowed(&self) -> bool;
    /// Gives the screenshot of the primary display in PNG format. It was taken
    /// right before the feedback tool is launched.
    fn get_screenshot_png(&self, callback: GetScreenshotPngCallback);
    /// Collects data and sends the report to Google.
    fn send_report(&self, report: Report, callback: SendReportCallback);
    /// Opens Diagnostics app.
    fn open_diagnostics_app(&self);
    /// Opens Explore app.
    fn open_explore_app(&self);
    /// Opens metrics dialog (which displays chrome://histograms).
    fn open_metrics_dialog(&self);
    /// Opens system info dialog (which displays the system logs to be sent
    /// with the report if the user has opted in). Open-tab info is only shown
    /// when `include_tab_info` is true.
    fn open_system_info_dialog(&self, include_tab_info: bool);
    /// Opens autofill metadata dialog (which displays the autofill logs to be
    /// sent with the report if the user has opted in).
    fn open_autofill_metadata_dialog(&self, autofill_metadata: &str);
    /// Gets the isChild to check if the account is a unicorn account.
    fn is_child_account(&self) -> bool;
}
