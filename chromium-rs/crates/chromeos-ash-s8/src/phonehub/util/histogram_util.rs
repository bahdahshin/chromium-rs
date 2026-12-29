// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/util/histogram_util.h` and `.cc`.
//!
//! The enum values are recorded in histograms. They are only ever added.

use chromeos_ash_s1::pa_log;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::MessageType;

use crate::uma::{uma_histogram_boolean, uma_histogram_enumeration};

/// Opt-in entry points of the Phone Hub feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptInEntryPoint {
    SetupFlow = 0,
    OnboardingFlow = 1,
    Settings = 2,
}

impl OptInEntryPoint {
    pub const MAX_VALUE: Self = Self::Settings;
}

/// Opt-in entry points of the Phone Hub Camera Roll feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraRollOptInEntryPoint {
    SetupFlow = 0,
    OnboardingDialog = 1,
    Settings = 2,
}

impl CameraRollOptInEntryPoint {
    pub const MAX_VALUE: Self = Self::Settings;
}

/// Results of attempting to download a file from the Camera Roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraRollDownloadResult {
    /// The download was successful.
    Success = 0,
    /// The download was canceled, likely because the connection was lost.
    TransferCanceled = 1,
    /// Transferring the file from the phone failed.
    TransferFailed = 2,
    /// The file is no longer available on the phone.
    FileNotAvailable = 3,
    /// The file name was invalid.
    InvalidFileName = 4,
    /// The file was already being downloaded in a previous attempt.
    PayloadAlreadyExists = 5,
    /// There was not enough free disk space for the item.
    InsufficientDiskSpace = 6,
    /// A file already exists at the target path.
    NotUniqueFilePath = 7,
    /// The destination path could not be opened for I/O.
    TargetFileNotAccessible = 8,
}

impl CameraRollDownloadResult {
    pub const MAX_VALUE: Self = Self::TargetFileNotAccessible;
}

/// Results of a tethering connection attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TetherConnectionResult {
    AttemptConnection = 0,
    Success = 1,
}

impl TetherConnectionResult {
    pub const MAX_VALUE: Self = Self::Success;
}

/// Results of a request message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneHubMessageResult {
    RequestAttempted = 0,
    ResponseReceived = 1,
}

impl PhoneHubMessageResult {
    pub const MAX_VALUE: Self = Self::ResponseReceived;
}

/// Set-up modes of the permissions onboarding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionsOnboardingSetUpMode {
    None = 0,
    Notification = 1,
    MessagingApps = 2,
    CameraRoll = 3,
    NotificationAndMessagingApps = 4,
    NotificationAndCameraRoll = 5,
    MessagingAppsAndCameraRoll = 6,
    AllPermissions = 7,
}

impl PermissionsOnboardingSetUpMode {
    pub const MAX_VALUE: Self = Self::AllPermissions;
}

/// Screens of the permissions onboarding dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionsOnboardingStep {
    Unknown = 0,
    DialogIntroAction = 1,
    DialogFinishOnPhoneAction = 2,
    DialogConnectingAction = 3,
    DialogConnectionErrorAction = 4,
    DialogConnectionTimeOutAction = 5,
    DialogSetupFinished = 6,
    DialogSetAPinOrPassword = 7,
}

/// Events on the permissions onboarding screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionsOnboardingScreenEvent {
    Unknown = 0,
    Shown = 1,
    LearnMore = 2,
    DismissOrCancel = 3,
    SetUpOrDone = 4,
    NextOrTryAgain = 5,
}

impl PermissionsOnboardingScreenEvent {
    pub const MAX_VALUE: Self = Self::NextOrTryAgain;
}

/// Entry points of the MultiDevice setup dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiDeviceSetupDialogEntrypoint {
    SettingsPage = 0,
    SetupNotification = 1,
    PhoneHubBubble = 2,
    PhoneHubBubbleAferNudge = 3,
}

impl MultiDeviceSetupDialogEntrypoint {
    pub const MAX_VALUE: Self = Self::PhoneHubBubbleAferNudge;
}

/// The histogram of the result of a message, or `None` for the message types that
/// are not logged as part of these metrics.
fn get_message_result_histogram_name(message_type: MessageType) -> Option<&'static str> {
    match message_type {
        MessageType::DISMISS_NOTIFICATION_REQUEST | MessageType::DISMISS_NOTIFICATION_RESPONSE => {
            Some("PhoneHub.TaskCompletion.NotificationDismissal.Result")
        }
        MessageType::NOTIFICATION_INLINE_REPLY_REQUEST
        | MessageType::NOTIFICATION_INLINE_REPLY_RESPONSE => {
            Some("PhoneHub.TaskCompletion.NotificationInlineReply.Result")
        }
        MessageType::UPDATE_NOTIFICATION_MODE_REQUEST
        | MessageType::UPDATE_NOTIFICATION_MODE_RESPONSE => {
            Some("PhoneHub.TaskCompletion.SilencePhone.Result")
        }
        MessageType::RING_DEVICE_REQUEST | MessageType::RING_DEVICE_RESPONSE => {
            Some("PhoneHub.TaskCompletion.LocatePhone.Result")
        }
        MessageType::SHOW_NOTIFICATION_ACCESS_SETUP_REQUEST
        | MessageType::SHOW_NOTIFICATION_ACCESS_SETUP_RESPONSE => {
            Some("PhoneHub.TaskCompletion.ShowNotificationAccessSetup.Result")
        }
        MessageType::UPDATE_BATTERY_MODE_REQUEST | MessageType::UPDATE_BATTERY_MODE_RESPONSE => {
            Some("PhoneHub.TaskCompletion.UpdateBatteryMode.Result")
        }
        MessageType::FETCH_CAMERA_ROLL_ITEMS_REQUEST
        | MessageType::FETCH_CAMERA_ROLL_ITEMS_RESPONSE => {
            Some("PhoneHub.TaskCompletion.FetchCameraRollItems.Result")
        }
        MessageType::FETCH_CAMERA_ROLL_ITEM_DATA_REQUEST
        | MessageType::FETCH_CAMERA_ROLL_ITEM_DATA_RESPONSE => {
            Some("PhoneHub.TaskCompletion.FetchCameraRollItemData.Result")
        }
        MessageType::INITIATE_CAMERA_ROLL_ITEM_TRANSFER_REQUEST => {
            Some("PhoneHub.TaskCompletion.InitiateCameraRollItemTransfer.Result")
        }
        MessageType::FEATURE_SETUP_REQUEST | MessageType::FEATURE_SETUP_RESPONSE => {
            Some("PhoneHub.TaskCompletion.FeatureSetup.Result")
        }
        MessageType::APP_STREAM_UPDATE => Some("PhoneHub.TaskCompletion.AppStreamUpdate.Result"),
        // PROVIDE_CROS_STATE, PHONE_STATUS_SNAPSHOT and PHONE_STATUS_UPDATE are not
        // logged here, and neither are the other types.
        _ => None,
    }
}

/// Logs an opt-in entry point of the Phone Hub feature.
pub fn log_feature_opt_in_entry_point(entry_point: OptInEntryPoint) {
    uma_histogram_enumeration("PhoneHub.OptInEntryPoint", entry_point as i64);
}

/// Logs an opt-in entry point of the Camera Roll feature.
pub fn log_camera_roll_feature_opt_in_entry_point(entry_point: CameraRollOptInEntryPoint) {
    uma_histogram_enumeration("PhoneHub.CameraRoll.OptInEntryPoint", entry_point as i64);
}

/// Logs the result of a tethering connection attempt.
pub fn log_tether_connection_result(result: TetherConnectionResult) {
    uma_histogram_enumeration(
        "PhoneHub.TaskCompletion.TetherConnection.Result",
        result as i64,
    );
}

/// Logs the result of a request message. Message types without a histogram are
/// not logged.
pub fn log_message_result(message_type: MessageType, result: PhoneHubMessageResult) {
    if let Some(histogram_name) = get_message_result_histogram_name(message_type) {
        uma_histogram_enumeration(histogram_name, result as i64);
    }
}

/// Logs whether the Android component has storage access permission. If not, the
/// Camera Roll is hidden.
pub fn log_camera_roll_android_has_storage_access_permission(has_permission: bool) {
    uma_histogram_boolean(
        "PhoneHub.CameraRoll.AndroidHasStoragePermission",
        has_permission,
    );
}

/// Logs the result of a file download from the Camera Roll.
pub fn log_camera_roll_download_result(result: CameraRollDownloadResult) {
    uma_histogram_enumeration("PhoneHub.CameraRoll.DownloadItem.Result", result as i64);
}

/// Logs that the permissions onboarding promotion was shown in the Phone Hub tray.
pub fn log_permission_onboarding_promo_shown(mode: PermissionsOnboardingSetUpMode) {
    uma_histogram_enumeration(
        "PhoneHub.PermissionsOnboarding.SetUpMode.OnPromoShown",
        mode as i64,
    );
}

/// Logs a user action on the permissions onboarding promotion.
pub fn log_permission_onboarding_promo_action(event: PermissionsOnboardingScreenEvent) {
    uma_histogram_enumeration(
        "PhoneHub.PermissionsOnboarding.DialogScreenEvents.PromoScreen",
        event as i64,
    );
}

/// Logs a click on [Setup] in the MultiDevice settings page.
pub fn log_permission_onboarding_settings_clicked(mode: PermissionsOnboardingSetUpMode) {
    uma_histogram_enumeration(
        "PhoneHub.PermissionsOnboarding.SetUpMode.OnSettingsClicked",
        mode as i64,
    );
}

/// Logs a user action in the permissions onboarding dialog.
pub fn log_permission_onboarding_dialog_action(
    step: PermissionsOnboardingStep,
    event: PermissionsOnboardingScreenEvent,
) {
    let histogram_name = match step {
        PermissionsOnboardingStep::DialogIntroAction => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.IntroScreen"
        }
        PermissionsOnboardingStep::DialogFinishOnPhoneAction => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.FinishSetupOnYourPhoneScreen"
        }
        PermissionsOnboardingStep::DialogConnectingAction => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.ConnectingToPhoneScreen"
        }
        PermissionsOnboardingStep::DialogConnectionErrorAction => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.CouldNotEstablishConnectionScreen"
        }
        PermissionsOnboardingStep::DialogConnectionTimeOutAction => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.ConnectionLostScreen"
        }
        PermissionsOnboardingStep::DialogSetupFinished => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.SetUpFinishedScreen"
        }
        PermissionsOnboardingStep::DialogSetAPinOrPassword => {
            "PhoneHub.PermissionsOnboarding.DialogScreenEvents.SetAPinOrPasswordScreen"
        }
        PermissionsOnboardingStep::Unknown => {
            pa_log!(
                Error,
                "Tried to emit event on invalid permissions onboarding dialog screen."
            );
            return;
        }
    };
    uma_histogram_enumeration(histogram_name, event as i64);
}

/// Logs the set-up mode when the permissions set-up dialog is displayed.
pub fn log_permission_onboarding_setup_mode(mode: PermissionsOnboardingSetUpMode) {
    uma_histogram_enumeration(
        "PhoneHub.PermissionsOnboarding.SetUpMode.IntroScreenShown",
        mode as i64,
    );
}

/// Logs the set-up result when the permissions set-up dialog is finished.
pub fn log_permission_onboarding_setup_result(mode: PermissionsOnboardingSetUpMode) {
    uma_histogram_enumeration(
        "PhoneHub.PermissionsOnboarding.SetUpMode.SetUpFinishedScreenShown",
        mode as i64,
    );
}

/// Logs the entry point of the MultiDevice setup dialog.
pub fn log_multi_device_setup_dialog_entry_point(entry_point: MultiDeviceSetupDialogEntrypoint) {
    uma_histogram_enumeration("MultiDeviceSetup.SetupDialogEntryPoint", entry_point as i64);
}
