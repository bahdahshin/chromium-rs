// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/scanner/scanner_metrics.h` and `.cc`: the histograms of the scanner.
//!
//! The C++ code records to the process-wide histogram system. Here each
//! function takes the [`Histograms`] to record to, and the current time where
//! the C++ code reads `base::TimeTicks::Now()`.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;

/// `ash::kScannerFeatureUserStateHistogramName`.
pub const SCANNER_FEATURE_USER_STATE_HISTOGRAM_NAME: &str = "Ash.ScannerFeature.UserState";

/// `ash::kOnDeviceTextDetection`.
pub const ON_DEVICE_TEXT_DETECTION: &str = "Ash.ScannerFeature.Timer.OnDeviceTextDetection";

/// `ash::kScannerFeatureTimerExecutePopulatedNewCalendarEventAction`.
pub const SCANNER_FEATURE_TIMER_EXECUTE_POPULATED_NEW_CALENDAR_EVENT_ACTION: &str =
    "Ash.ScannerFeature.Timer.ExecutePopulatedNewCalendarEventAction";

/// `ash::kScannerFeatureTimerExecutePopulatedNewContactAction`.
pub const SCANNER_FEATURE_TIMER_EXECUTE_POPULATED_NEW_CONTACT_ACTION: &str =
    "Ash.ScannerFeature.Timer.ExecutePopulatedNewContactAction";

/// `ash::kScannerFeatureTimerExecutePopulatedNewGoogleSheetAction`.
pub const SCANNER_FEATURE_TIMER_EXECUTE_POPULATED_NEW_GOOGLE_SHEET_ACTION: &str =
    "Ash.ScannerFeature.Timer.ExecutePopulatedNewGoogleSheetAction";

/// `ash::kScannerFeatureTimerExecutePopulatedNewGoogleDocAction`.
pub const SCANNER_FEATURE_TIMER_EXECUTE_POPULATED_NEW_GOOGLE_DOC_ACTION: &str =
    "Ash.ScannerFeature.Timer.ExecutePopulatedNewGoogleDocAction";

/// `ash::kScannerFeatureTimerExecutePopulatedNewCopyToClipboardAction`.
pub const SCANNER_FEATURE_TIMER_EXECUTE_POPULATED_NEW_COPY_TO_CLIPBOARD_ACTION: &str =
    "Ash.ScannerFeature.Timer.ExecutePopulatedNewCopyToClipboardAction";

/// `ash::kScannerFeatureTimerFetchActionsForImage`.
pub const SCANNER_FEATURE_TIMER_FETCH_ACTIONS_FOR_IMAGE: &str =
    "Ash.ScannerFeature.Timer.FetchActionsForImage";

/// `ash::kScannerFeatureTimerPopulateNewCalendarEventAction`.
pub const SCANNER_FEATURE_TIMER_POPULATE_NEW_CALENDAR_EVENT_ACTION: &str =
    "Ash.ScannerFeature.Timer.PopulateNewCalendarEventAction";

/// `ash::kScannerFeatureTimerPopulateNewContactAction`.
pub const SCANNER_FEATURE_TIMER_POPULATE_NEW_CONTACT_ACTION: &str =
    "Ash.ScannerFeature.Timer.PopulateNewContactAction";

/// `ash::kScannerFeatureTimerPopulateNewGoogleSheetAction`.
pub const SCANNER_FEATURE_TIMER_POPULATE_NEW_GOOGLE_SHEET_ACTION: &str =
    "Ash.ScannerFeature.Timer.PopulateNewGoogleSheetAction";

/// `ash::kScannerFeatureTimerPopulateNewGoogleDocAction`.
pub const SCANNER_FEATURE_TIMER_POPULATE_NEW_GOOGLE_DOC_ACTION: &str =
    "Ash.ScannerFeature.Timer.PopulateNewGoogleDocAction";

/// `ash::kScannerFeatureTimerPopulateNewCopyToClipboardAction`.
pub const SCANNER_FEATURE_TIMER_POPULATE_NEW_COPY_TO_CLIPBOARD_ACTION: &str =
    "Ash.ScannerFeature.Timer.PopulateNewCopyToClipboardAction";

/// `ash::ScannerFeatureUserState`. The values are those of the C++ enum, and
/// the histogram records them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ScannerFeatureUserState {
    ConsentDisclaimerAccepted = 0,
    ConsentDisclaimerRejected = 1,
    SunfishScreenEnteredViaShortcut = 2,
    DeprecatedSunfishScreenInitialScreenCaptureSentToScannerServer = 3,
    ScreenCaptureModeScannerButtonShown = 4,
    DeprecatedScreenCaptureModeInitialScreenCaptureSentToScannerServer = 5,
    NoActionsDetected = 6,
    NewCalendarEventActionDetected = 7,
    NewCalendarEventActionFinishedSuccessfully = 8,
    NewCalendarEventActionPopulationFailed = 9,
    NewContactActionDetected = 10,
    NewContactActionFinishedSuccessfully = 11,
    NewContactActionPopulationFailed = 12,
    NewGoogleSheetActionDetected = 13,
    NewGoogleSheetActionFinishedSuccessfully = 14,
    NewGoogleSheetActionPopulationFailed = 15,
    NewGoogleDocActionDetected = 16,
    NewGoogleDocActionFinishedSuccessfully = 17,
    NewGoogleDocActionPopulationFailed = 18,
    CopyToClipboardActionDetected = 19,
    CopyToClipboardActionFinishedSuccessfully = 20,
    CopyToClipboardActionPopulationFailed = 21,
    NewCalendarEventPopulatedActionExecutionFailed = 22,
    NewContactPopulatedActionExecutionFailed = 23,
    NewGoogleSheetPopulatedActionExecutionFailed = 24,
    NewGoogleDocPopulatedActionExecutionFailed = 25,
    CopyToClipboardPopulatedActionExecutionFailed = 26,
    CanShowUiReturnedFalse = 27,
    CanShowUiReturnedTrueWithoutConsent = 28,
    CanShowUiReturnedTrueWithConsent = 29,
    CanShowUiReturnedFalseDueToNoShellInstance = 30,
    CanShowUiReturnedFalseDueToNoControllerOnShell = 31,
    CanShowUiReturnedFalseDueToEnterprisePolicy = 32,
    CanShowUiReturnedFalseDueToNoProfileScopedDelegate = 33,
    CanShowUiReturnedFalseDueToSettingsToggle = 34,
    CanShowUiReturnedFalseDueToFeatureFlag = 35,
    CanShowUiReturnedFalseDueToFeatureManagement = 36,
    CanShowUiReturnedFalseDueToSecretKey = 37,
    CanShowUiReturnedFalseDueToAccountCapabilities = 38,
    CanShowUiReturnedFalseDueToCountry = 39,
    CanShowUiReturnedFalseDueToKioskMode = 40,
    LauncherShownWithoutSunfishSessionButton = 41,
    LauncherShownWithSunfishSessionButton = 42,
    SunfishSessionImageCapturedAndActionsNotFetched = 43,
    SunfishSessionImageCapturedAndActionsFetchStarted = 44,
    SmartActionsButtonImageCapturedAndActionsNotFetched = 45,
    SmartActionsButtonImageCapturedAndActionsFetchStarted = 46,
    SmartActionsButtonNotShownDueToFeatureChecks = 47,
    SmartActionsButtonNotShownDueToTextDetectionCancelled = 48,
    SmartActionsButtonNotShownDueToNoTextDetected = 49,
    SmartActionsButtonNotShownDueToCanShowUiFalse = 50,
    SmartActionsButtonNotShownDueToOffline = 51,
    SunfishSessionStartedFromDebugShortcut = 52,
    SunfishSessionStartedFromLauncherButton = 53,
    SunfishSessionStartedFromHomeButtonLongPress = 54,
    FeedbackFormOpened = 55,
    FeedbackSent = 56,
    CanShowUiReturnedFalseDueToPinnedMode = 57,
    SunfishSessionStartedFromKeyboardShortcut = 58,
}

/// `ash::RecordScannerFeatureUserState`.
pub fn record_scanner_feature_user_state(histograms: &Histograms, state: ScannerFeatureUserState) {
    histograms.record(SCANNER_FEATURE_USER_STATE_HISTOGRAM_NAME, state as i64);
}

/// `ash::RecordOnDeviceOcrTimerCompleted`: records the time from
/// `ocr_attempt_start_time` to `now`, in milliseconds, as
/// `base::UmaHistogramMediumTimes` does.
pub fn record_on_device_ocr_timer_completed(
    histograms: &Histograms,
    ocr_attempt_start_time: TimeTicks,
    now: TimeTicks,
) {
    histograms.record(
        ON_DEVICE_TEXT_DETECTION,
        (now - ocr_attempt_start_time).in_millis(),
    );
}

/// `ash::RecordSunfishSessionButtonVisibilityOnLauncherShown`.
pub fn record_sunfish_session_button_visibility_on_launcher_shown(
    histograms: &Histograms,
    is_visible: bool,
) {
    record_scanner_feature_user_state(
        histograms,
        if is_visible {
            ScannerFeatureUserState::LauncherShownWithSunfishSessionButton
        } else {
            ScannerFeatureUserState::LauncherShownWithoutSunfishSessionButton
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values that the parameterised test of scanner_metrics_unittest.cc
    /// records.
    const PARAMETERS: &[ScannerFeatureUserState] = &[
        ScannerFeatureUserState::ConsentDisclaimerAccepted,
        ScannerFeatureUserState::ConsentDisclaimerRejected,
        ScannerFeatureUserState::SunfishScreenEnteredViaShortcut,
        ScannerFeatureUserState::DeprecatedSunfishScreenInitialScreenCaptureSentToScannerServer,
        ScannerFeatureUserState::ScreenCaptureModeScannerButtonShown,
        ScannerFeatureUserState::DeprecatedScreenCaptureModeInitialScreenCaptureSentToScannerServer,
        ScannerFeatureUserState::NoActionsDetected,
        ScannerFeatureUserState::NewCalendarEventActionDetected,
        ScannerFeatureUserState::NewCalendarEventActionFinishedSuccessfully,
        ScannerFeatureUserState::NewCalendarEventActionPopulationFailed,
        ScannerFeatureUserState::NewContactActionDetected,
        ScannerFeatureUserState::NewContactActionFinishedSuccessfully,
        ScannerFeatureUserState::NewContactActionPopulationFailed,
        ScannerFeatureUserState::NewGoogleSheetActionDetected,
        ScannerFeatureUserState::NewGoogleSheetActionFinishedSuccessfully,
        ScannerFeatureUserState::NewGoogleSheetActionPopulationFailed,
        ScannerFeatureUserState::NewGoogleDocActionDetected,
        ScannerFeatureUserState::NewGoogleDocActionFinishedSuccessfully,
        ScannerFeatureUserState::NewGoogleDocActionPopulationFailed,
        ScannerFeatureUserState::CopyToClipboardActionDetected,
        ScannerFeatureUserState::CopyToClipboardActionFinishedSuccessfully,
        ScannerFeatureUserState::CopyToClipboardActionPopulationFailed,
        ScannerFeatureUserState::NewCalendarEventPopulatedActionExecutionFailed,
        ScannerFeatureUserState::NewContactPopulatedActionExecutionFailed,
        ScannerFeatureUserState::NewGoogleSheetPopulatedActionExecutionFailed,
        ScannerFeatureUserState::NewGoogleDocPopulatedActionExecutionFailed,
        ScannerFeatureUserState::CopyToClipboardPopulatedActionExecutionFailed,
        ScannerFeatureUserState::CanShowUiReturnedFalse,
        ScannerFeatureUserState::CanShowUiReturnedTrueWithoutConsent,
        ScannerFeatureUserState::CanShowUiReturnedTrueWithConsent,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToNoShellInstance,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToNoControllerOnShell,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToEnterprisePolicy,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToNoProfileScopedDelegate,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToSettingsToggle,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToFeatureFlag,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToFeatureManagement,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToSecretKey,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToAccountCapabilities,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToCountry,
        ScannerFeatureUserState::CanShowUiReturnedFalseDueToKioskMode,
        ScannerFeatureUserState::LauncherShownWithoutSunfishSessionButton,
        ScannerFeatureUserState::LauncherShownWithSunfishSessionButton,
        ScannerFeatureUserState::SunfishSessionImageCapturedAndActionsNotFetched,
        ScannerFeatureUserState::SunfishSessionImageCapturedAndActionsFetchStarted,
        ScannerFeatureUserState::SmartActionsButtonImageCapturedAndActionsNotFetched,
        ScannerFeatureUserState::SmartActionsButtonImageCapturedAndActionsFetchStarted,
        ScannerFeatureUserState::SmartActionsButtonNotShownDueToFeatureChecks,
        ScannerFeatureUserState::SmartActionsButtonNotShownDueToTextDetectionCancelled,
        ScannerFeatureUserState::SmartActionsButtonNotShownDueToNoTextDetected,
        ScannerFeatureUserState::SmartActionsButtonNotShownDueToCanShowUiFalse,
        ScannerFeatureUserState::SmartActionsButtonNotShownDueToOffline,
    ];

    #[test]
    fn record_each_state() {
        for &state in PARAMETERS {
            let histograms = Histograms::default();
            record_scanner_feature_user_state(&histograms, state);
            assert_eq!(
                histograms.count(SCANNER_FEATURE_USER_STATE_HISTOGRAM_NAME, state as i64),
                1,
                "{state:?}"
            );
        }
    }

    #[test]
    fn launcher_shown_without_sunfish_session_button() {
        let histograms = Histograms::default();
        record_sunfish_session_button_visibility_on_launcher_shown(&histograms, false);
        assert_eq!(
            histograms.count(
                SCANNER_FEATURE_USER_STATE_HISTOGRAM_NAME,
                ScannerFeatureUserState::LauncherShownWithoutSunfishSessionButton as i64
            ),
            1
        );
    }

    #[test]
    fn launcher_shown_with_sunfish_session_button() {
        let histograms = Histograms::default();
        record_sunfish_session_button_visibility_on_launcher_shown(&histograms, true);
        assert_eq!(
            histograms.count(
                SCANNER_FEATURE_USER_STATE_HISTOGRAM_NAME,
                ScannerFeatureUserState::LauncherShownWithSunfishSessionButton as i64
            ),
            1
        );
    }

    #[test]
    fn on_device_ocr_timer_records_milliseconds() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        let now = start + chromium_base::time::TimeDelta::from_millis(250);
        record_on_device_ocr_timer_completed(&histograms, start, now);
        assert_eq!(histograms.samples(ON_DEVICE_TEXT_DETECTION), vec![250]);
    }
}

#[cfg(test)]
mod launcher_fixture_tests {
    use super::*;

    /// Stands in for the app list, the search box and the home button of
    /// `ScannerMetricsTest`. The decisions that the histograms depend on are
    /// kept from the C++:
    /// - the launcher records its sunfish button visibility when it is shown
    ///   (`app_list_controller_impl.cc`), and the button is shown when
    ///   `CanShowSunfishOrScannerUi()` is true;
    /// - a click on the button starts a session only when that is true
    ///   (`search_box_view.cc`, which records the state after the check);
    /// - a long press on the home button starts a session only when that is
    ///   true, and records the state first (`home_button_controller.cc`).
    ///
    /// `CanShowSunfishOrScannerUi()` is a fake here: the fixture sets it to
    /// true when no feature access check fails, as `FeatureAccessFailureSet{}`
    /// does in the C++ fixture. The feature flags of the C++ fixture are not
    /// modelled. The clamshell and tablet tests use the same fake: both
    /// launchers record the same state, and only the way they are opened
    /// differs in the C++, which the fake does not model.
    struct FakeLauncher {
        histograms: Histograms,
        can_show_sunfish_or_scanner_ui: bool,
    }

    impl FakeLauncher {
        /// `ON_CALL(*delegate, CheckFeatureAccess)`: `failures` are the failed
        /// checks. No failure means the UI can be shown.
        fn new(failures: &[&str]) -> Self {
            Self {
                histograms: Histograms::default(),
                can_show_sunfish_or_scanner_ui: failures.is_empty(),
            }
        }

        /// Opens the launcher, and returns whether its sunfish button is visible.
        fn open(&self) -> bool {
            let visible = self.can_show_sunfish_or_scanner_ui;
            record_sunfish_session_button_visibility_on_launcher_shown(&self.histograms, visible);
            visible
        }

        /// A left click on the sunfish button of the launcher.
        fn click_sunfish_button(&self) {
            if !self.can_show_sunfish_or_scanner_ui {
                return;
            }
            record_scanner_feature_user_state(
                &self.histograms,
                ScannerFeatureUserState::SunfishSessionStartedFromLauncherButton,
            );
        }

        /// A long press on the home button.
        fn long_press_home_button(&self) {
            if !self.can_show_sunfish_or_scanner_ui {
                return;
            }
            record_scanner_feature_user_state(
                &self.histograms,
                ScannerFeatureUserState::SunfishSessionStartedFromHomeButtonLongPress,
            );
        }

        fn count(&self, state: ScannerFeatureUserState) -> usize {
            self.histograms
                .count(SCANNER_FEATURE_USER_STATE_HISTOGRAM_NAME, state as i64)
        }
    }

    fn launcher_shown_without_sunfish_session_button() {
        let launcher = FakeLauncher::new(&["kDisabledInSettings"]);
        assert!(!launcher.can_show_sunfish_or_scanner_ui);
        assert!(!launcher.open());
        assert_eq!(
            launcher.count(ScannerFeatureUserState::LauncherShownWithoutSunfishSessionButton),
            1
        );
    }

    fn launcher_shown_with_sunfish_session_button() {
        let launcher = FakeLauncher::new(&[]);
        assert!(launcher.can_show_sunfish_or_scanner_ui);
        assert!(launcher.open());
        assert_eq!(
            launcher.count(ScannerFeatureUserState::LauncherShownWithSunfishSessionButton),
            1
        );
    }

    fn launcher_button_clicked() {
        let launcher = FakeLauncher::new(&[]);
        assert!(launcher.can_show_sunfish_or_scanner_ui);
        assert!(launcher.open());
        launcher.click_sunfish_button();
        assert_eq!(
            launcher.count(ScannerFeatureUserState::SunfishSessionStartedFromLauncherButton),
            1
        );
    }

    #[test]
    fn clamshell_launcher_shown_without_sunfish_session_button() {
        launcher_shown_without_sunfish_session_button();
    }

    #[test]
    fn clamshell_launcher_shown_with_sunfish_session_button() {
        launcher_shown_with_sunfish_session_button();
    }

    #[test]
    fn clamshell_launcher_button_clicked() {
        launcher_button_clicked();
    }

    #[test]
    fn tablet_launcher_shown_without_sunfish_session_button() {
        launcher_shown_without_sunfish_session_button();
    }

    #[test]
    fn tablet_launcher_shown_with_sunfish_session_button() {
        launcher_shown_with_sunfish_session_button();
    }

    #[test]
    fn tablet_launcher_button_clicked() {
        launcher_button_clicked();
    }

    #[test]
    fn home_button_long_press() {
        let launcher = FakeLauncher::new(&[]);
        assert!(launcher.can_show_sunfish_or_scanner_ui);
        launcher.long_press_home_button();
        assert_eq!(
            launcher.count(ScannerFeatureUserState::SunfishSessionStartedFromHomeButtonLongPress),
            1
        );
    }
}
