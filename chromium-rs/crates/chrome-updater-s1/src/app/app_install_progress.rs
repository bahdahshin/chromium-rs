// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/app/app_install_progress.h`.
//!
//! The strings of `std::u16string` are kept as Rust `String`s. Unpaired
//! surrogates in the C++ text are not representable and are replaced by
//! U+FFFD when the text is converted.

use chromium_base::time::{Time, TimeDelta};
use components_update_client_s1::version::Version;
use url_s2::gurl::GURL;

/// `updater::CompletionCodes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CompletionCodes {
    #[default]
    CompletionCodeSuccess = 1,
    CompletionCodeExitSilently = 2,
    CompletionCodeError = 3,
    CompletionCodeRestartAllBrowsers = 4,
    CompletionCodeReboot = 5,
    CompletionCodeRestartBrowser = 6,
    CompletionCodeRestartAllBrowsersNoticeOnly = 7,
    CompletionCodeRebootNoticeOnly = 8,
    CompletionCodeRestartBrowserNoticeOnly = 9,
    CompletionCodeLaunchCommand = 10,
    CompletionCodeExitSilentlyOnLaunchCommand = 11,
    CompletionCodeInstallFinishedBeforeCancel = 12,
}

/// `IsCompletionCodeSuccess`: every code except the error is a success.
pub fn is_completion_code_success(completion_code: CompletionCodes) -> bool {
    completion_code != CompletionCodes::CompletionCodeError
}

/// `updater::AppCompletionInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct AppCompletionInfo {
    pub app_id: String,
    pub display_name: String,
    pub completion_message: String,
    pub completion_code: CompletionCodes,
    pub error_code: i32,
    pub extra_code1: i32,
    pub installer_result_code: u32,
    pub is_canceled: bool,
    /// The `noupdate` response from the server.
    pub is_noupdate: bool,
    pub post_install_launch_command_line: String,
    pub post_install_url: GURL,
}

impl Default for AppCompletionInfo {
    fn default() -> Self {
        Self {
            app_id: String::new(),
            display_name: String::new(),
            completion_message: String::new(),
            completion_code: CompletionCodes::CompletionCodeSuccess,
            error_code: 0,
            extra_code1: 0,
            installer_result_code: 0,
            is_canceled: false,
            is_noupdate: false,
            post_install_launch_command_line: String::new(),
            post_install_url: GURL::default(),
        }
    }
}

/// `updater::ObserverCompletionInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObserverCompletionInfo {
    pub completion_code: CompletionCodes,
    pub completion_text: String,
    pub help_url: GURL,
    pub apps_info: Vec<AppCompletionInfo>,
}

/// `updater::AppInstallProgress`: the observer of an installation.
pub trait AppInstallProgress {
    fn on_checking_for_update(&mut self);
    fn on_update_available(&mut self, app_id: &str, app_name: &str, version: &Version);
    fn on_waiting_to_download(&mut self, app_id: &str, app_name: &str);
    fn on_downloading(
        &mut self,
        app_id: &str,
        app_name: &str,
        time_remaining: Option<TimeDelta>,
        pos: i32,
    );
    fn on_waiting_retry_download(&mut self, app_id: &str, app_name: &str, next_retry_time: Time);
    fn on_waiting_to_install(&mut self, app_id: &str, app_name: &str);
    fn on_installing(
        &mut self,
        app_id: &str,
        app_name: &str,
        time_remaining: Option<TimeDelta>,
        pos: i32,
    );
    fn on_pause(&mut self);
    fn on_complete(&mut self, observer_info: &ObserverCompletionInfo);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_error_is_not_success() {
        assert!(is_completion_code_success(
            CompletionCodes::CompletionCodeSuccess
        ));
        assert!(is_completion_code_success(
            CompletionCodes::CompletionCodeExitSilently
        ));
        assert!(!is_completion_code_success(
            CompletionCodes::CompletionCodeError
        ));
        assert!(is_completion_code_success(
            CompletionCodes::CompletionCodeInstallFinishedBeforeCancel
        ));
    }

    #[test]
    fn completion_code_values() {
        assert_eq!(CompletionCodes::CompletionCodeSuccess as i32, 1);
        assert_eq!(CompletionCodes::CompletionCodeExitSilently as i32, 2);
        assert_eq!(CompletionCodes::CompletionCodeError as i32, 3);
        assert_eq!(CompletionCodes::CompletionCodeRestartAllBrowsers as i32, 4);
        assert_eq!(
            CompletionCodes::CompletionCodeInstallFinishedBeforeCancel as i32,
            12
        );
    }
}
