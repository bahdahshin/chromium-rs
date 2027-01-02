// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/phonehub/phone_hub_metrics.{h,cc}`.
//!
//! The C++ writes to the UMA histograms of the process. Here the samples go to
//! a per-thread recorder, [`histograms`], which tests can read.

use chromeos_ash_s36::recent_apps_interaction_handler::RecentAppsUiState;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

thread_local! {
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The samples recorded on this thread. The clones share the same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

/// `base::UmaHistogramEnumeration`, `UmaHistogramCounts100` and the others
/// record one sample.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.record(name, sample));
}

/// `InterstitialScreenEvent`. Keep in sync with the enum in
/// `tools/metrics/histograms/metadata/phonehub/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum InterstitialScreenEvent {
    Shown = 0,
    LearnMore = 1,
    Dismiss = 2,
    Confirm = 3,
}

impl InterstitialScreenEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Confirm;
}

/// `Screen`. The values are persisted to logs, and are never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Screen {
    BluetoothOrWifiDisabled = 0,
    PhoneDisconnected = 1,
    // 2 and 3 are deprecated and must not be reused.
    OnboardingExistingMultideviceUser = 4,
    OnboardingNewMultideviceUser = 5,
    PhoneConnected = 6,
    OnboardingDismissPrompt = 7,
    Invalid = 8,
    PhoneConnecting = 9,
    TetherConnectionPending = 10,
    MiniLauncher = 11,
}

impl Screen {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MiniLauncher;
}

/// `QuickAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum QuickAction {
    ToggleHotspotOn = 0,
    ToggleHotspotOff = 1,
    ToggleQuietModeOn = 2,
    ToggleQuietModeOff = 3,
    ToggleLocatePhoneOn = 4,
    ToggleLocatePhoneOff = 5,
}

impl QuickAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ToggleLocatePhoneOff;
}

/// `NotificationInteraction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum NotificationInteraction {
    InlineReply = 0,
    Dismiss = 1,
}

impl NotificationInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Dismiss;
}

/// `CameraRollContentShown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CameraRollContentShown {
    ContentShown1 = 1,
    ContentShown2 = 2,
    ContentShown3 = 3,
    ContentShown4 = 4,
    ContentShownGte5 = 5,
}

impl CameraRollContentShown {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ContentShownGte5;
}

/// `CameraRollContentClicked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CameraRollContentClicked {
    ContentClicked1 = 11,
    ContentClicked2 = 21,
    ContentClicked3 = 31,
    ContentClicked4 = 41,
    ContentClickedGte5 = 51,
}

impl CameraRollContentClicked {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ContentClickedGte5;
}

/// `CameraRollContextMenuDownload`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CameraRollContextMenuDownload {
    Download1 = 111,
    Download2 = 211,
    Download3 = 311,
    Download4 = 411,
    DownloadGte5 = 511,
}

impl CameraRollContextMenuDownload {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DownloadGte5;
}

/// `MoreAppsButtonLoadingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MoreAppsButtonLoadingState {
    AnimationShown = 0,
    MoreAppsButtonLoaded = 1,
}

impl MoreAppsButtonLoadingState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MoreAppsButtonLoaded;
}

/// `RecentAppsViewUiState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RecentAppsViewUiState {
    Loading = 0,
    Error = 1,
    Apps = 2,
}

impl RecentAppsViewUiState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Apps;
}

/// `MultideviceSetupNudgeInteraction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MultideviceSetupNudgeInteraction {
    NudgeClicked = 0,
    PhoneHubIconClicked = 1,
}

impl MultideviceSetupNudgeInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PhoneHubIconClicked;
}

/// `CameraRollMediaType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CameraRollMediaType {
    Photo = 0,
    Video = 1,
}

impl CameraRollMediaType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Video;
}

/// The histogram name of an interstitial screen event. Empty for a screen
/// that has none.
fn get_interstitial_screen_event_histogram_name(screen: Screen) -> &'static str {
    match screen {
        Screen::PhoneDisconnected => "PhoneHub.InterstitialScreenEvent.PhoneDisconnected",
        Screen::BluetoothOrWifiDisabled => {
            "PhoneHub.InterstitialScreenEvent.BluetoothOrWifiDisabled"
        }
        Screen::PhoneConnecting => "PhoneHub.InterstitialScreenEvent.PhoneConnecting",
        Screen::TetherConnectionPending => {
            "PhoneHub.InterstitialScreenEvent.TetherConnectionPending"
        }
        Screen::OnboardingExistingMultideviceUser => {
            "PhoneHub.InterstitialScreenEvent.Onboarding.ExistingMultideviceUser2"
        }
        Screen::OnboardingNewMultideviceUser => {
            "PhoneHub.InterstitialScreenEvent.Onboarding.NewMultideviceUser2"
        }
        Screen::OnboardingDismissPrompt => {
            "PhoneHub.InterstitialScreenEvent.OnboardingDismissPrompt"
        }
        _ => {
            debug_assert!(false, "Invalid interstitial screen");
            ""
        }
    }
}

/// Logs an `event` occurring for the given `screen`.
pub fn log_interstitial_screen_event(screen: Screen, event: InterstitialScreenEvent) {
    let sample = event as i64;
    record(get_interstitial_screen_event_histogram_name(screen), sample);

    // The new- and existing-user metrics were previously reversed. For
    // continuity, the old metrics are still logged in reverse.
    // The new metrics "...Onboarding.NewMultideviceUser2" and
    // "...Onboarding.ExistingMultideviceUser2" are logged correctly.
    if screen == Screen::OnboardingExistingMultideviceUser {
        record(
            "PhoneHub.InterstitialScreenEvent.Onboarding.NewMultideviceUser",
            sample,
        );
    } else if screen == Screen::OnboardingNewMultideviceUser {
        record(
            "PhoneHub.InterstitialScreenEvent.Onboarding.ExistingMultideviceUser",
            sample,
        );
    }
}

/// Logs the `screen` when the PhoneHub bubble opens.
pub fn log_screen_on_bubble_open(screen: Screen) {
    record("PhoneHub.ScreenOnBubbleOpen", screen as i64);
}

/// Logs the `screen` when the PhoneHub bubble closes.
pub fn log_screen_on_bubble_close(screen: Screen) {
    record("PhoneHub.ScreenOnBubbleClose", screen as i64);
}

/// Logs the `screen` when the settings button is clicked.
pub fn log_screen_on_settings_button_clicked(screen: Screen) {
    record("PhoneHub.ScreenOnSettingsButtonClicked", screen as i64);
}

/// Logs the `tab_index` of the tab continuation chip that was clicked.
pub fn log_tab_continuation_chip_clicked(tab_index: i32) {
    record("PhoneHub.TabContinuationChipClicked", i64::from(tab_index));
}

/// Logs a given `action` click.
pub fn log_quick_action_click(action: QuickAction) {
    record("PhoneHub.QuickActionClicked", action as i64);
}

/// Logs the number of PhoneHub notifications after one is added or removed.
pub fn log_notification_count(count: i32) {
    record("PhoneHub.NotificationCount", i64::from(count));
}

/// Logs a given `interaction` with a PhoneHub notification.
pub fn log_notification_interaction(interaction: NotificationInteraction) {
    record("PhoneHub.NotificationInteraction", interaction as i64);
}

/// Logs the message length of a PhoneHub notification.
pub fn log_notification_message_length(length: i32) {
    record("PhoneHub.NotificationMessageLength", i64::from(length));
}

/// The name that the Camera Roll histograms add for a media type.
fn get_camera_roll_media_type_subcategory_name(media_type: CameraRollMediaType) -> &'static str {
    match media_type {
        CameraRollMediaType::Photo => ".Photo",
        CameraRollMediaType::Video => ".Video",
    }
}

/// Logs the display of a Camera Roll item at `index`.
pub fn log_camera_roll_content_shown(index: i32, media_type: CameraRollMediaType) {
    let subcategory = get_camera_roll_media_type_subcategory_name(media_type);
    let shown = match index {
        0 => CameraRollContentShown::ContentShown1,
        1 => CameraRollContentShown::ContentShown2,
        2 => CameraRollContentShown::ContentShown3,
        3 => CameraRollContentShown::ContentShown4,
        _ => CameraRollContentShown::ContentShownGte5,
    };
    record(
        &format!("PhoneHub.CameraRoll.Content.Shown{subcategory}"),
        shown as i64,
    );
}

/// Logs clicking a Camera Roll item at `index`.
pub fn log_camera_roll_content_clicked(index: i32, media_type: CameraRollMediaType) {
    let subcategory = get_camera_roll_media_type_subcategory_name(media_type);
    let clicked = match index {
        0 => CameraRollContentClicked::ContentClicked1,
        1 => CameraRollContentClicked::ContentClicked2,
        2 => CameraRollContentClicked::ContentClicked3,
        3 => CameraRollContentClicked::ContentClicked4,
        _ => CameraRollContentClicked::ContentClickedGte5,
    };
    record(
        &format!("PhoneHub.CameraRoll.Content.Clicked{subcategory}"),
        clicked as i64,
    );
}

/// Logs a download of the item at `index` from the Camera Roll context menu.
pub fn log_camera_roll_context_menu_download(index: i32, media_type: CameraRollMediaType) {
    let subcategory = get_camera_roll_media_type_subcategory_name(media_type);
    let download = match index {
        0 => CameraRollContextMenuDownload::Download1,
        1 => CameraRollContextMenuDownload::Download2,
        2 => CameraRollContextMenuDownload::Download3,
        3 => CameraRollContextMenuDownload::Download4,
        _ => CameraRollContextMenuDownload::DownloadGte5,
    };
    record(
        &format!("PhoneHub.CameraRoll.ContextMenu.Download{subcategory}"),
        download as i64,
    );
}

/// Logs the display of any Camera Roll item. Emits once per opening of the
/// bubble.
pub fn log_camera_roll_content_present() {
    record("PhoneHub.CameraRoll.Content.Present", 1);
}

/// Logs whether the glimmer animation was shown, or the more apps button was
/// shown instead, when PhoneHub is opened.
pub fn log_more_apps_button_animation_on_show(loading_state: MoreAppsButtonLoadingState) {
    record("PhoneHub.MoreAppsButton.LoadingState", loading_state as i64);
}

/// Logs the latency from initializing the More Apps button to receiving the
/// full apps list.
pub fn log_more_apps_button_full_apps_latency(latency: TimeDelta) {
    record(
        "PhoneHub.LauncherButton.Loading.Latency",
        latency.in_millis(),
    );
}

/// Logs the recent apps UI state when the PhoneHub bubble is opened. Hidden
/// and placeholder states are not logged.
pub fn log_recent_apps_state_on_bubble_opened(ui_state: RecentAppsUiState) {
    let view_state = match ui_state {
        RecentAppsUiState::Hidden | RecentAppsUiState::PlaceholderView => return,
        RecentAppsUiState::Loading => RecentAppsViewUiState::Loading,
        RecentAppsUiState::ConnectionFailed => RecentAppsViewUiState::Error,
        RecentAppsUiState::ItemsVisible => RecentAppsViewUiState::Apps,
    };
    record(
        "PhoneHub.RecentApps.State.OnBubbleOpened",
        view_state as i64,
    );
}

/// Logs the latency from showing the loading animation in the Recent Apps view
/// to the connection failed error button.
pub fn log_recent_apps_transition_to_failed_latency(latency: TimeDelta) {
    record(
        "PhoneHub.RecentApps.TransitionToFailed.Latency",
        latency.in_millis(),
    );
}

/// Logs the latency from showing the loading animation in the Recent Apps view
/// to showing the recent apps icons and the more apps button.
pub fn log_recent_apps_transition_to_success_latency(latency: TimeDelta) {
    record(
        "PhoneHub.RecentApps.TransitionToSuccess.Latency",
        latency.in_millis(),
    );
}

/// Logs the interaction with the Multidevice setup notification when it is
/// visible.
pub fn log_multi_device_setup_notification_interaction() {
    record("MultiDeviceSetup.NotificationInteracted", 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(name: &str) -> Option<i64> {
        histograms().samples(name).last().copied()
    }

    #[test]
    fn interstitial_event_is_logged_under_the_screen_name() {
        log_interstitial_screen_event(Screen::PhoneDisconnected, InterstitialScreenEvent::Shown);
        assert_eq!(
            last("PhoneHub.InterstitialScreenEvent.PhoneDisconnected"),
            Some(0)
        );
        log_interstitial_screen_event(Screen::PhoneConnecting, InterstitialScreenEvent::Confirm);
        assert_eq!(
            last("PhoneHub.InterstitialScreenEvent.PhoneConnecting"),
            Some(3)
        );
    }

    #[test]
    fn onboarding_events_are_logged_twice_with_the_old_names_reversed() {
        log_interstitial_screen_event(
            Screen::OnboardingExistingMultideviceUser,
            InterstitialScreenEvent::Dismiss,
        );
        assert_eq!(
            last("PhoneHub.InterstitialScreenEvent.Onboarding.ExistingMultideviceUser2"),
            Some(2)
        );
        assert_eq!(
            last("PhoneHub.InterstitialScreenEvent.Onboarding.NewMultideviceUser"),
            Some(2)
        );

        log_interstitial_screen_event(
            Screen::OnboardingNewMultideviceUser,
            InterstitialScreenEvent::LearnMore,
        );
        assert_eq!(
            last("PhoneHub.InterstitialScreenEvent.Onboarding.NewMultideviceUser2"),
            Some(1)
        );
        assert_eq!(
            last("PhoneHub.InterstitialScreenEvent.Onboarding.ExistingMultideviceUser"),
            Some(1)
        );
    }

    #[test]
    fn screen_values_are_logged() {
        log_screen_on_bubble_open(Screen::PhoneConnected);
        assert_eq!(last("PhoneHub.ScreenOnBubbleOpen"), Some(6));
        log_screen_on_bubble_close(Screen::MiniLauncher);
        assert_eq!(last("PhoneHub.ScreenOnBubbleClose"), Some(11));
        log_screen_on_settings_button_clicked(Screen::OnboardingDismissPrompt);
        assert_eq!(last("PhoneHub.ScreenOnSettingsButtonClicked"), Some(7));
    }

    #[test]
    fn counts_and_actions_are_logged() {
        log_tab_continuation_chip_clicked(4);
        assert_eq!(last("PhoneHub.TabContinuationChipClicked"), Some(4));
        log_quick_action_click(QuickAction::ToggleQuietModeOff);
        assert_eq!(last("PhoneHub.QuickActionClicked"), Some(3));
        log_notification_count(7);
        assert_eq!(last("PhoneHub.NotificationCount"), Some(7));
        log_notification_interaction(NotificationInteraction::Dismiss);
        assert_eq!(last("PhoneHub.NotificationInteraction"), Some(1));
        log_notification_message_length(250);
        assert_eq!(last("PhoneHub.NotificationMessageLength"), Some(250));
        log_multi_device_setup_notification_interaction();
        assert_eq!(last("MultiDeviceSetup.NotificationInteracted"), Some(1));
    }

    #[test]
    fn camera_roll_names_depend_on_the_media_type() {
        log_camera_roll_content_shown(0, CameraRollMediaType::Photo);
        assert_eq!(last("PhoneHub.CameraRoll.Content.Shown.Photo"), Some(1));
        log_camera_roll_content_shown(7, CameraRollMediaType::Video);
        assert_eq!(last("PhoneHub.CameraRoll.Content.Shown.Video"), Some(5));
        log_camera_roll_content_clicked(2, CameraRollMediaType::Photo);
        assert_eq!(last("PhoneHub.CameraRoll.Content.Clicked.Photo"), Some(31));
        log_camera_roll_content_clicked(-1, CameraRollMediaType::Video);
        assert_eq!(last("PhoneHub.CameraRoll.Content.Clicked.Video"), Some(51));
        log_camera_roll_context_menu_download(4, CameraRollMediaType::Video);
        assert_eq!(
            last("PhoneHub.CameraRoll.ContextMenu.Download.Video"),
            Some(511)
        );
        log_camera_roll_context_menu_download(1, CameraRollMediaType::Photo);
        assert_eq!(
            last("PhoneHub.CameraRoll.ContextMenu.Download.Photo"),
            Some(211)
        );
        log_camera_roll_content_present();
        assert_eq!(last("PhoneHub.CameraRoll.Content.Present"), Some(1));
    }

    #[test]
    fn more_apps_and_latencies() {
        log_more_apps_button_animation_on_show(MoreAppsButtonLoadingState::MoreAppsButtonLoaded);
        assert_eq!(last("PhoneHub.MoreAppsButton.LoadingState"), Some(1));
        log_more_apps_button_full_apps_latency(TimeDelta::from_millis(120));
        assert_eq!(last("PhoneHub.LauncherButton.Loading.Latency"), Some(120));
        log_recent_apps_transition_to_failed_latency(TimeDelta::from_millis(30));
        assert_eq!(
            last("PhoneHub.RecentApps.TransitionToFailed.Latency"),
            Some(30)
        );
        log_recent_apps_transition_to_success_latency(TimeDelta::from_millis(45));
        assert_eq!(
            last("PhoneHub.RecentApps.TransitionToSuccess.Latency"),
            Some(45)
        );
    }

    #[test]
    fn recent_apps_state_is_mapped_and_hidden_states_are_not_logged() {
        let before = histograms()
            .samples("PhoneHub.RecentApps.State.OnBubbleOpened")
            .len();
        log_recent_apps_state_on_bubble_opened(RecentAppsUiState::Hidden);
        log_recent_apps_state_on_bubble_opened(RecentAppsUiState::PlaceholderView);
        assert_eq!(
            histograms()
                .samples("PhoneHub.RecentApps.State.OnBubbleOpened")
                .len(),
            before
        );
        log_recent_apps_state_on_bubble_opened(RecentAppsUiState::ConnectionFailed);
        assert_eq!(
            last("PhoneHub.RecentApps.State.OnBubbleOpened"),
            Some(RecentAppsViewUiState::Error as i64)
        );
        log_recent_apps_state_on_bubble_opened(RecentAppsUiState::ItemsVisible);
        assert_eq!(
            last("PhoneHub.RecentApps.State.OnBubbleOpened"),
            Some(RecentAppsViewUiState::Apps as i64)
        );
        log_recent_apps_state_on_bubble_opened(RecentAppsUiState::Loading);
        assert_eq!(
            last("PhoneHub.RecentApps.State.OnBubbleOpened"),
            Some(RecentAppsViewUiState::Loading as i64)
        );
    }

    #[test]
    fn enum_maximums_match_the_last_entries() {
        assert_eq!(InterstitialScreenEvent::MAX_VALUE as i32, 3);
        assert_eq!(Screen::MAX_VALUE as i32, 11);
        assert_eq!(QuickAction::MAX_VALUE as i32, 5);
        assert_eq!(NotificationInteraction::MAX_VALUE as i32, 1);
        assert_eq!(CameraRollContentShown::MAX_VALUE as i32, 5);
        assert_eq!(CameraRollContentClicked::MAX_VALUE as i32, 51);
        assert_eq!(CameraRollContextMenuDownload::MAX_VALUE as i32, 511);
        assert_eq!(MoreAppsButtonLoadingState::MAX_VALUE as i32, 1);
        assert_eq!(RecentAppsViewUiState::MAX_VALUE as i32, 2);
        assert_eq!(MultideviceSetupNudgeInteraction::MAX_VALUE as i32, 1);
        assert_eq!(CameraRollMediaType::MAX_VALUE as i32, 1);
    }
}
