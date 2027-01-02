// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/os_feedback_ui/backend/histogram_util.{h,cc}`.
//!
//! The `mojom::FeedbackApp*` enums come from `os_feedback_ui.mojom`, which no
//! crate has yet. They are written here with the values that the mojom gives
//! them (0, 1, ... in order). Each function takes the [`Histograms`] to record
//! into, as the `UmaHistogram*` calls do in C++.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `kFeedbackAppOpenDuration`.
pub const FEEDBACK_APP_OPEN_DURATION: &str = "Feedback.ChromeOSApp.OpenDuration";
/// `kFeedbackAppPostSubmitAction`.
pub const FEEDBACK_APP_POST_SUBMIT_ACTION: &str = "Feedback.ChromeOSApp.PostSubmitAction";
/// `kFeedbackAppIncludedScreenshot`.
pub const FEEDBACK_APP_INCLUDED_SCREENSHOT: &str = "Feedback.ChromeOSApp.IncludedScreenshot";
/// `kFeedbackAppViewedScreenshot`.
pub const FEEDBACK_APP_VIEWED_SCREENSHOT: &str = "Feedback.ChromeOSApp.ViewedScreenshot";
/// `kFeedbackAppViewedImage`.
pub const FEEDBACK_APP_VIEWED_IMAGE: &str = "Feedback.ChromeOSApp.ViewedImage";
/// `kFeedbackAppViewedMetrics`.
pub const FEEDBACK_APP_VIEWED_METRICS: &str = "Feedback.ChromeOSApp.ViewedMetrics";
/// `kFeedbackAppViewedSystemAndAppInfo`.
pub const FEEDBACK_APP_VIEWED_SYSTEM_AND_APP_INFO: &str =
    "Feedback.ChromeOSApp.ViewedSystemAndAppInfo";
/// `kFeedbackAppViewedAutofillMetadata`.
pub const FEEDBACK_APP_VIEWED_AUTOFILL_METADATA: &str =
    "Feedback.ChromeOSApp.ViewedAutofillMetadata";
/// `kFeedbackAppViewedHelpContent`.
pub const FEEDBACK_APP_VIEWED_HELP_CONTENT: &str = "Feedback.ChromeOSApp.ViewedHelpContent";
/// `kFeedbackAppCanContactUser`.
pub const FEEDBACK_APP_CAN_CONTACT_USER: &str = "Feedback.ChromeOSApp.CanContactUser";
/// `kFeedbackAppIncludedFile`.
pub const FEEDBACK_APP_INCLUDED_FILE: &str = "Feedback.ChromeOSApp.IncludedFile";
/// `kFeedbackAppIncludedEmail`.
pub const FEEDBACK_APP_INCLUDED_EMAIL: &str = "Feedback.ChromeOSApp.IncludedEmail";
/// `kFeedbackAppIncludedUrl`.
pub const FEEDBACK_APP_INCLUDED_URL: &str = "Feedback.ChromeOSApp.IncludedUrl";
/// `kFeedbackAppIncludedSystemInfo`.
pub const FEEDBACK_APP_INCLUDED_SYSTEM_INFO: &str = "Feedback.ChromeOSApp.IncludedSystemInfo";
/// `kFeedbackAppScreenshotAndTabInfo`.
pub const FEEDBACK_APP_SCREENSHOT_AND_TAB_INFO: &str = "Feedback.ChromeOSApp.ScreenshotAndTabInfo";
/// `kFeedbackAppDescriptionLength`.
pub const FEEDBACK_APP_DESCRIPTION_LENGTH: &str = "Feedback.ChromeOSApp.DescriptionLength";
/// `kFeedbackAppExitPath`.
pub const FEEDBACK_APP_EXIT_PATH: &str = "Feedback.ChromeOSApp.ExitPath";
/// `kFeedbackAppHelpContentOutcome`.
pub const FEEDBACK_APP_HELP_CONTENT_OUTCOME: &str = "Feedback.ChromeOSApp.HelpContentOutcome";
/// `kFeedbackAppTimeOnPageSearchPage`.
pub const FEEDBACK_APP_TIME_ON_PAGE_SEARCH_PAGE: &str =
    "Feedback.ChromeOSApp.TimeOnPage.SearchPage";
/// `kFeedbackAppTimeOnPageShareDataPage`.
pub const FEEDBACK_APP_TIME_ON_PAGE_SHARE_DATA_PAGE: &str =
    "Feedback.ChromeOSApp.TimeOnPage.ShareDataPage";
/// `kFeedbackAppTimeOnPageConfirmationPage`.
pub const FEEDBACK_APP_TIME_ON_PAGE_CONFIRMATION_PAGE: &str =
    "Feedback.ChromeOSApp.TimeOnPage.ConfirmationPage";
/// `kFeedbackAppHelpContentSearchResultCount`.
pub const FEEDBACK_APP_HELP_CONTENT_SEARCH_RESULT_COUNT: &str =
    "Feedback.ChromeOSApp.HelpContentSearchResultCount";

/// `FeedbackAppContactUserConsentType`: these values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAppContactUserConsentType {
    NoEmail = 0,
    Yes = 1,
    No = 2,
}

/// `FeedbackAppScreenshotAndTabInfo`: whether a sent report included the
/// screenshot and the open-tab info. These values persist to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAppScreenshotAndTabInfo {
    NoScreenshotAvailable = 0,
    /// The user left the screenshot checkbox unchecked.
    ScreenshotAvailableButNotIncluded = 1,
    /// The system info wasn't included, so the open-tab info wasn't sent.
    ScreenshotIncludedButNoTabInfo = 2,
    ScreenshotAndTabInfoIncluded = 3,
}

/// `mojom::FeedbackAppPostSubmitAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAppPostSubmitAction {
    SendNewReport = 0,
    ClickDoneButton = 1,
    OpenExploreApp = 2,
    OpenDiagnosticsApp = 3,
    OpenChromebookCommunity = 4,
    CloseFeedbackApp = 5,
}

/// `mojom::FeedbackAppPreSubmitAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAppPreSubmitAction {
    ViewedHelpContent = 0,
    ViewedScreenshot = 1,
    ViewedImage = 2,
    ViewedSystemAndAppInfo = 3,
    ViewedAutofillMetadata = 4,
    ViewedMetrics = 5,
}

/// `mojom::FeedbackAppExitPath`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAppExitPath {
    QuitSearchPageHelpContentClicked = 0,
    QuitSearchPageNoHelpContentClicked = 1,
    QuitNoHelpContentDisplayed = 2,
    QuitShareDataPageHelpContentClicked = 3,
    QuitShareDataPageNoHelpContentClicked = 4,
    SuccessHelpContentClicked = 5,
    SuccessNoHelpContentClicked = 6,
}

/// `mojom::FeedbackAppHelpContentOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAppHelpContentOutcome {
    ContinueHelpContentClicked = 0,
    ContinueNoHelpContentClicked = 1,
    ContinueNoHelpContentDisplayed = 2,
    QuitHelpContentClicked = 3,
    QuitNoHelpContentClicked = 4,
    QuitNoHelpContentDisplayed = 5,
}

/// `UmaHistogramBoolean`.
fn record_boolean(histograms: &Histograms, name: &str, value: bool) {
    histograms.record(name, i64::from(value));
}

/// `UmaHistogramEnumeration`.
fn record_enumeration(histograms: &Histograms, name: &str, value: i64) {
    histograms.record(name, value);
}

/// `UmaHistogramLongTimes100`: the time is recorded in milliseconds.
fn record_long_times(histograms: &Histograms, name: &str, time_elapsed: TimeDelta) {
    histograms.record(name, time_elapsed.in_millis());
}

/// `EmitFeedbackAppOpenDuration`.
pub fn emit_feedback_app_open_duration(histograms: &Histograms, time_elapsed: TimeDelta) {
    record_long_times(histograms, FEEDBACK_APP_OPEN_DURATION, time_elapsed);
}

/// `EmitFeedbackAppTimeOnSearchPage`.
pub fn emit_feedback_app_time_on_search_page(histograms: &Histograms, time_elapsed: TimeDelta) {
    record_long_times(
        histograms,
        FEEDBACK_APP_TIME_ON_PAGE_SEARCH_PAGE,
        time_elapsed,
    );
}

/// `EmitFeedbackAppTimeOnShareDataPage`.
pub fn emit_feedback_app_time_on_share_data_page(histograms: &Histograms, time_elapsed: TimeDelta) {
    record_long_times(
        histograms,
        FEEDBACK_APP_TIME_ON_PAGE_SHARE_DATA_PAGE,
        time_elapsed,
    );
}

/// `EmitFeedbackAppTimeOnConfirmationPage`.
pub fn emit_feedback_app_time_on_confirmation_page(
    histograms: &Histograms,
    time_elapsed: TimeDelta,
) {
    record_long_times(
        histograms,
        FEEDBACK_APP_TIME_ON_PAGE_CONFIRMATION_PAGE,
        time_elapsed,
    );
}

/// `EmitFeedbackAppPostSubmitAction`.
pub fn emit_feedback_app_post_submit_action(
    histograms: &Histograms,
    action: FeedbackAppPostSubmitAction,
) {
    record_enumeration(histograms, FEEDBACK_APP_POST_SUBMIT_ACTION, action as i64);
}

/// `EmitFeedbackAppPreSubmitAction`: records `true` in the histogram of the
/// action.
pub fn emit_feedback_app_pre_submit_action(
    histograms: &Histograms,
    action: FeedbackAppPreSubmitAction,
) {
    let name = match action {
        FeedbackAppPreSubmitAction::ViewedScreenshot => FEEDBACK_APP_VIEWED_SCREENSHOT,
        FeedbackAppPreSubmitAction::ViewedImage => FEEDBACK_APP_VIEWED_IMAGE,
        FeedbackAppPreSubmitAction::ViewedSystemAndAppInfo => {
            FEEDBACK_APP_VIEWED_SYSTEM_AND_APP_INFO
        }
        FeedbackAppPreSubmitAction::ViewedAutofillMetadata => FEEDBACK_APP_VIEWED_AUTOFILL_METADATA,
        FeedbackAppPreSubmitAction::ViewedMetrics => FEEDBACK_APP_VIEWED_METRICS,
        FeedbackAppPreSubmitAction::ViewedHelpContent => FEEDBACK_APP_VIEWED_HELP_CONTENT,
    };
    record_boolean(histograms, name, true);
}

/// `EmitFeedbackAppIncludedScreenshot`.
pub fn emit_feedback_app_included_screenshot(histograms: &Histograms, included_screenshot: bool) {
    record_boolean(
        histograms,
        FEEDBACK_APP_INCLUDED_SCREENSHOT,
        included_screenshot,
    );
}

/// `EmitFeedbackAppCanContactUser`.
pub fn emit_feedback_app_can_contact_user(
    histograms: &Histograms,
    contact_user_consent: FeedbackAppContactUserConsentType,
) {
    record_enumeration(
        histograms,
        FEEDBACK_APP_CAN_CONTACT_USER,
        contact_user_consent as i64,
    );
}

/// `EmitFeedbackAppIncludedFile`.
pub fn emit_feedback_app_included_file(histograms: &Histograms, included_file: bool) {
    record_boolean(histograms, FEEDBACK_APP_INCLUDED_FILE, included_file);
}

/// `EmitFeedbackAppIncludedEmail`.
pub fn emit_feedback_app_included_email(histograms: &Histograms, included_email: bool) {
    record_boolean(histograms, FEEDBACK_APP_INCLUDED_EMAIL, included_email);
}

/// `EmitFeedbackAppIncludedUrl`.
pub fn emit_feedback_app_included_url(histograms: &Histograms, included_url: bool) {
    record_boolean(histograms, FEEDBACK_APP_INCLUDED_URL, included_url);
}

/// `EmitFeedbackAppIncludedSystemInfo`.
pub fn emit_feedback_app_included_system_info(histograms: &Histograms, included_system_info: bool) {
    record_boolean(
        histograms,
        FEEDBACK_APP_INCLUDED_SYSTEM_INFO,
        included_system_info,
    );
}

/// `EmitFeedbackAppScreenshotAndTabInfo`.
pub fn emit_feedback_app_screenshot_and_tab_info(
    histograms: &Histograms,
    screenshot_and_tab_info: FeedbackAppScreenshotAndTabInfo,
) {
    record_enumeration(
        histograms,
        FEEDBACK_APP_SCREENSHOT_AND_TAB_INFO,
        screenshot_and_tab_info as i64,
    );
}

/// `EmitFeedbackAppDescriptionLength`: `UmaHistogramCounts1000`.
pub fn emit_feedback_app_description_length(histograms: &Histograms, length: i32) {
    histograms.record(FEEDBACK_APP_DESCRIPTION_LENGTH, i64::from(length));
}

/// `EmitFeedbackAppExitPath`.
pub fn emit_feedback_app_exit_path(histograms: &Histograms, exit_path: FeedbackAppExitPath) {
    record_enumeration(histograms, FEEDBACK_APP_EXIT_PATH, exit_path as i64);
}

/// `EmitFeedbackAppHelpContentOutcome`.
pub fn emit_feedback_app_help_content_outcome(
    histograms: &Histograms,
    outcome: FeedbackAppHelpContentOutcome,
) {
    record_enumeration(
        histograms,
        FEEDBACK_APP_HELP_CONTENT_OUTCOME,
        outcome as i64,
    );
}

/// `EmitFeedbackAppHelpContentSearchResultCount`: `UmaHistogramCounts100`.
pub fn emit_feedback_app_help_content_search_result_count(histograms: &Histograms, count: i32) {
    histograms.record(
        FEEDBACK_APP_HELP_CONTENT_SEARCH_RESULT_COUNT,
        i64::from(count),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_submit_actions_record_true_in_their_histogram() {
        let histograms = Histograms::default();
        emit_feedback_app_pre_submit_action(&histograms, FeedbackAppPreSubmitAction::ViewedImage);
        emit_feedback_app_pre_submit_action(&histograms, FeedbackAppPreSubmitAction::ViewedMetrics);
        assert_eq!(vec![1], histograms.samples(FEEDBACK_APP_VIEWED_IMAGE));
        assert_eq!(vec![1], histograms.samples(FEEDBACK_APP_VIEWED_METRICS));
        assert_eq!(0, histograms.total(FEEDBACK_APP_VIEWED_SCREENSHOT));
    }

    #[test]
    fn booleans_and_enumerations_record_their_values() {
        let histograms = Histograms::default();
        emit_feedback_app_included_file(&histograms, false);
        emit_feedback_app_included_email(&histograms, true);
        emit_feedback_app_can_contact_user(&histograms, FeedbackAppContactUserConsentType::No);
        emit_feedback_app_exit_path(
            &histograms,
            FeedbackAppExitPath::SuccessNoHelpContentClicked,
        );
        emit_feedback_app_post_submit_action(
            &histograms,
            FeedbackAppPostSubmitAction::CloseFeedbackApp,
        );
        emit_feedback_app_screenshot_and_tab_info(
            &histograms,
            FeedbackAppScreenshotAndTabInfo::ScreenshotAndTabInfoIncluded,
        );
        assert_eq!(vec![0], histograms.samples(FEEDBACK_APP_INCLUDED_FILE));
        assert_eq!(vec![1], histograms.samples(FEEDBACK_APP_INCLUDED_EMAIL));
        assert_eq!(vec![2], histograms.samples(FEEDBACK_APP_CAN_CONTACT_USER));
        assert_eq!(vec![6], histograms.samples(FEEDBACK_APP_EXIT_PATH));
        assert_eq!(vec![5], histograms.samples(FEEDBACK_APP_POST_SUBMIT_ACTION));
        assert_eq!(
            vec![3],
            histograms.samples(FEEDBACK_APP_SCREENSHOT_AND_TAB_INFO)
        );
    }

    #[test]
    fn times_are_recorded_in_milliseconds() {
        let histograms = Histograms::default();
        emit_feedback_app_open_duration(&histograms, TimeDelta::from_millis(1500));
        emit_feedback_app_time_on_search_page(&histograms, TimeDelta::from_millis(20));
        assert_eq!(vec![1500], histograms.samples(FEEDBACK_APP_OPEN_DURATION));
        assert_eq!(
            vec![20],
            histograms.samples(FEEDBACK_APP_TIME_ON_PAGE_SEARCH_PAGE)
        );
    }

    #[test]
    fn counts_are_recorded_as_given() {
        let histograms = Histograms::default();
        emit_feedback_app_description_length(&histograms, 42);
        emit_feedback_app_help_content_search_result_count(&histograms, 3);
        assert_eq!(
            vec![42],
            histograms.samples(FEEDBACK_APP_DESCRIPTION_LENGTH)
        );
        assert_eq!(
            vec![3],
            histograms.samples(FEEDBACK_APP_HELP_CONTENT_SEARCH_RESULT_COUNT)
        );
    }
}
