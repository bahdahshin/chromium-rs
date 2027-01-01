// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enums of the permission metrics, `components/permissions/
//! permission_uma_constants.h`.
//!
//! Each enum keeps the values of the C++ `enum class`, as `i32`, since the
//! values are written to histograms. The C++ `kMaxValue` is the associated
//! constant `MAX_VALUE`, and the C++ `NUM` is the associated constant `NUM`.
//! The C++ names are kept in CamelCase: `kInUse` becomes `InUse`, and
//! `PERMISSION_CLIPBOARD_READ_WRITE` becomes `PermissionClipboardReadWrite`.

/// `permissions::PermissionAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionAction {
    /// `GRANTED`.
    Granted = 0,
    /// `DENIED`.
    Denied = 1,
    /// `DISMISSED`.
    Dismissed = 2,
    /// `IGNORED`.
    Ignored = 3,
    /// `REVOKED`.
    Revoked = 4,
    /// `GRANTED_ONCE`.
    GrantedOnce = 5,
}

impl PermissionAction {
    /// `kMaxValue`, the same as `GRANTED_ONCE`.
    pub const MAX_VALUE: Self = Self::GrantedOnce;
}

/// `permissions::ActivityIndicatorState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ActivityIndicatorState {
    /// `kInUse`.
    InUse = 0,
    /// `kBlockedOnSiteLevel`.
    BlockedOnSiteLevel = 1,
    /// `kBlockedOnSystemLevel`.
    BlockedOnSystemLevel = 2,
}

impl ActivityIndicatorState {
    /// `kMaxValue`, the same as `kBlockedOnSystemLevel`.
    pub const MAX_VALUE: Self = Self::BlockedOnSystemLevel;
}

/// `permissions::RequestTypeForUma`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RequestTypeForUma {
    /// `UNKNOWN`.
    Unknown = 0,
    /// `MULTIPLE_AUDIO_AND_VIDEO_CAPTURE`.
    MultipleAudioAndVideoCapture = 1,
    /// `QUOTA`.
    Quota = 3,
    /// `DOWNLOAD`.
    Download = 4,
    /// `REGISTER_PROTOCOL_HANDLER`.
    RegisterProtocolHandler = 6,
    /// `PERMISSION_GEOLOCATION`.
    PermissionGeolocation = 7,
    /// `PERMISSION_MIDI_SYSEX`.
    PermissionMidiSysex = 8,
    /// `PERMISSION_NOTIFICATIONS`.
    PermissionNotifications = 9,
    /// `PERMISSION_PROTECTED_MEDIA_IDENTIFIER`.
    PermissionProtectedMediaIdentifier = 10,
    /// `PERMISSION_MEDIASTREAM_MIC`.
    PermissionMediastreamMic = 13,
    /// `PERMISSION_MEDIASTREAM_CAMERA`.
    PermissionMediastreamCamera = 14,
    /// `PERMISSION_PAYMENT_HANDLER`.
    PermissionPaymentHandler = 18,
    /// `PERMISSION_NFC`.
    PermissionNfc = 19,
    /// `PERMISSION_CLIPBOARD_READ_WRITE`.
    PermissionClipboardReadWrite = 20,
    /// `PERMISSION_VR`.
    PermissionVr = 21,
    /// `PERMISSION_AR`.
    PermissionAr = 22,
    /// `PERMISSION_STORAGE_ACCESS`.
    PermissionStorageAccess = 23,
    /// `PERMISSION_CAMERA_PAN_TILT_ZOOM`.
    PermissionCameraPanTiltZoom = 24,
    /// `PERMISSION_WINDOW_MANAGEMENT`.
    PermissionWindowManagement = 25,
    /// `PERMISSION_LOCAL_FONTS`.
    PermissionLocalFonts = 26,
    /// `PERMISSION_IDLE_DETECTION`.
    PermissionIdleDetection = 27,
    /// `PERMISSION_FILE_SYSTEM_ACCESS`.
    PermissionFileSystemAccess = 32,
    /// `CAPTURED_SURFACE_CONTROL`.
    CapturedSurfaceControl = 33,
    /// `PERMISSION_SMART_CARD`.
    PermissionSmartCard = 34,
    /// `PERMISSION_WEB_PRINTING`.
    PermissionWebPrinting = 35,
    /// `PERMISSION_IDENTITY_PROVIDER`.
    PermissionIdentityProvider = 36,
    /// `PERMISSION_KEYBOARD_LOCK`.
    PermissionKeyboardLock = 37,
    /// `PERMISSION_POINTER_LOCK`.
    PermissionPointerLock = 38,
    /// `MULTIPLE_KEYBOARD_AND_POINTER_LOCK`.
    MultipleKeyboardAndPointerLock = 39,
    /// `PERMISSION_HAND_TRACKING`.
    PermissionHandTracking = 40,
    /// `PERMISSION_WEB_APP_INSTALLATION`.
    PermissionWebAppInstallation = 41,
    /// `PERMISSION_LOCAL_NETWORK`.
    PermissionLocalNetwork = 43,
    /// `PERMISSION_LOOPBACK_NETWORK`.
    PermissionLoopbackNetwork = 44,
    /// `PERMISSION_SENSORS`.
    PermissionSensors = 45,
    /// `PERMISSION_GEOLOCATION_APPROXIMATE_OR_PRECISE`.
    PermissionGeolocationApproximateOrPrecise = 46,
    /// `PERMISSION_GEOLOCATION_APPROXIMATE`.
    PermissionGeolocationApproximate = 47,
    /// `PERMISSION_GEOLOCATION_UPGRADE`.
    PermissionGeolocationUpgrade = 48,
    /// `PERMISSION_AMBIENT_LOGIN`.
    PermissionAmbientLogin = 49,
}

impl RequestTypeForUma {
    /// `NUM`: the number of values.
    pub const NUM: i32 = 50;
}

/// `permissions::PermissionSourceUI`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionSourceUI {
    /// `PROMPT`.
    Prompt = 0,
    /// `OIB`.
    Oib = 1,
    /// `SITE_SETTINGS`.
    SiteSettings = 2,
    /// `PAGE_ACTION`.
    PageAction = 3,
    /// `ANDROID_SETTINGS`.
    AndroidSettings = 4,
    /// `INLINE_SETTINGS`.
    InlineSettings = 5,
    /// `AUTO_REVOCATION`.
    AutoRevocation = 6,
    /// `SAFETY_HUB_AUTO_REVOCATION`.
    SafetyHubAutoRevocation = 7,
    /// `UNIDENTIFIED`.
    Unidentified = 8,
    /// `DISRUPTIVE_NOTIFICATION_REVOCATION`.
    DisruptiveNotificationRevocation = 9,
}

impl PermissionSourceUI {
    /// `kMaxValue`, the same as `DISRUPTIVE_NOTIFICATION_REVOCATION`.
    pub const MAX_VALUE: Self = Self::DisruptiveNotificationRevocation;
}

/// `permissions::PermissionEmbargoStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionEmbargoStatus {
    /// `NOT_EMBARGOED`.
    NotEmbargoed = 0,
    /// `REPEATED_DISMISSALS`.
    RepeatedDismissals = 2,
    /// `REPEATED_IGNORES`.
    RepeatedIgnores = 3,
    /// `RECENT_DISPLAY`.
    RecentDisplay = 4,
}

impl PermissionEmbargoStatus {
    /// `NUM`: the number of values.
    pub const NUM: i32 = 5;
}

/// `permissions::PermissionHeaderPolicyForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionHeaderPolicyForUMA {
    /// `HEADER_NOT_PRESENT_OR_INVALID`.
    HeaderNotPresentOrInvalid = 0,
    /// `FEATURE_NOT_PRESENT`.
    FeatureNotPresent = 1,
    /// `FEATURE_ALLOWLIST_EXPLICITLY_MATCHES_ORIGIN`.
    FeatureAllowlistExplicitlyMatchesOrigin = 2,
    /// `FEATURE_ALLOWLIST_IS_WILDCARD`.
    FeatureAllowlistIsWildcard = 3,
    /// `FEATURE_ALLOWLIST_IS_NONE`.
    FeatureAllowlistIsNone = 4,
    /// `FEATURE_ALLOWLIST_DOES_NOT_MATCH_ORIGIN`.
    FeatureAllowlistDoesNotMatchOrigin = 5,
}

impl PermissionHeaderPolicyForUMA {
    /// `NUM`: the number of values.
    pub const NUM: i32 = 6;
}

/// `permissions::PermissionPromptDisposition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionPromptDisposition {
    /// `NOT_APPLICABLE`.
    NotApplicable = 0,
    /// `ANCHORED_BUBBLE`.
    AnchoredBubble = 1,
    /// `LOCATION_BAR_RIGHT_STATIC_ICON`.
    LocationBarRightStaticIcon = 2,
    /// `LOCATION_BAR_RIGHT_ANIMATED_ICON`.
    LocationBarRightAnimatedIcon = 3,
    /// `MODAL_DIALOG`.
    ModalDialog = 4,
    /// `MINI_INFOBAR`.
    MiniInfobar = 5,
    /// `LOCATION_BAR_LEFT_CHIP`.
    LocationBarLeftChip = 6,
    /// `NONE_VISIBLE`.
    NoneVisible = 7,
    /// `CUSTOM_MODAL_DIALOG`.
    CustomModalDialog = 8,
    /// `LOCATION_BAR_LEFT_QUIET_CHIP`.
    LocationBarLeftQuietChip = 9,
    /// `MESSAGE_UI`.
    MessageUi = 10,
    /// `LOCATION_BAR_LEFT_QUIET_ABUSIVE_CHIP`.
    LocationBarLeftQuietAbusiveChip = 11,
    /// `LOCATION_BAR_LEFT_CHIP_AUTO_BUBBLE`.
    LocationBarLeftChipAutoBubble = 12,
    /// `ELEMENT_ANCHORED_BUBBLE`.
    ElementAnchoredBubble = 13,
    /// `MESSAGE_UI_LOUD`.
    MessageUiLoud = 15,
    /// `LOCATION_BAR_LEFT_QUIET_ICON`.
    LocationBarLeftQuietIcon = 16,
}

impl PermissionPromptDisposition {
    /// `kMaxValue`, the same as `LOCATION_BAR_LEFT_QUIET_ICON`.
    pub const MAX_VALUE: Self = Self::LocationBarLeftQuietIcon;
}

/// `permissions::PermissionPromptDispositionReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionPromptDispositionReason {
    /// `USER_PREFERENCE_IN_SETTINGS`.
    UserPreferenceInSettings = 0,
    /// `SAFE_BROWSING_VERDICT`.
    SafeBrowsingVerdict = 1,
    /// `PREDICTION_SERVICE`.
    PredictionService = 2,
    /// `DEFAULT_FALLBACK`.
    DefaultFallback = 3,
    /// `ON_DEVICE_PREDICTION_MODEL`.
    OnDevicePredictionModel = 4,
    /// `LACK_OF_GESTURE`.
    LackOfGesture = 5,
}

impl PermissionPromptDispositionReason {
    /// `kMaxValue`, the same as `LACK_OF_GESTURE`.
    pub const MAX_VALUE: Self = Self::LackOfGesture;
}

/// `permissions::AdaptiveTriggers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AdaptiveTriggers {
    /// `NONE`.
    None = 0,
    /// `THREE_CONSECUTIVE_DENIES`.
    ThreeConsecutiveDenies = 1,
}

/// `permissions::DismissedReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DismissedReason {
    /// `kDismissedXButton`.
    DismissedXButton = 0,
    /// `kDismissedScrim`.
    DismissedScrim = 1,
}

impl DismissedReason {
    /// `kMaxValue`, the same as `kDismissedScrim`.
    pub const MAX_VALUE: Self = Self::DismissedScrim;
}

/// `permissions::OsScreen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OsScreen {
    /// `kOsPrompt`.
    OsPrompt = 0,
    /// `kOsSystemSettings`.
    OsSystemSettings = 1,
}

impl OsScreen {
    /// `kMaxValue`, the same as `kOsSystemSettings`.
    pub const MAX_VALUE: Self = Self::OsSystemSettings;
}

/// `permissions::OsScreenAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OsScreenAction {
    /// `kSystemSettings`.
    SystemSettings = 0,
    /// `kDismissedXButton`.
    DismissedXButton = 1,
    /// `kDismissedScrim`.
    DismissedScrim = 2,
    /// `kOsPromptDenied`.
    OsPromptDenied = 3,
    /// `kOsPromptAllowed`.
    OsPromptAllowed = 4,
}

impl OsScreenAction {
    /// `kMaxValue`, the same as `kOsPromptAllowed`.
    pub const MAX_VALUE: Self = Self::OsPromptAllowed;
}

/// `permissions::OneTimePermissionEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OneTimePermissionEvent {
    /// `GRANTED_ONE_TIME`.
    GrantedOneTime = 0,
    /// `REVOKED_MANUALLY`.
    RevokedManually = 1,
    /// `ALL_TABS_CLOSED_OR_DISCARDED`.
    AllTabsClosedOrDiscarded = 2,
    /// `EXPIRED_IN_BACKGROUND`.
    ExpiredInBackground = 3,
    /// `EXPIRED_AFTER_MAXIMUM_LIFETIME`.
    ExpiredAfterMaximumLifetime = 4,
    /// `EXPIRED_ON_SUSPEND`.
    ExpiredOnSuspend = 5,
}

impl OneTimePermissionEvent {
    /// `kMaxValue`, the same as `EXPIRED_ON_SUSPEND`.
    pub const MAX_VALUE: Self = Self::ExpiredOnSuspend;
}

/// `permissions::ElementAnchoredBubbleVariant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ElementAnchoredBubbleVariant {
    /// `kUninitialized`.
    Uninitialized = 0,
    /// `kAdministratorGranted`.
    AdministratorGranted = 1,
    /// `kPreviouslyGranted`.
    PreviouslyGranted = 2,
    /// `kOsSystemSettings`.
    OsSystemSettings = 3,
    /// `kOsPrompt`.
    OsPrompt = 4,
    /// `kAsk`.
    Ask = 5,
    /// `kPreviouslyDenied`.
    PreviouslyDenied = 6,
    /// `kAdministratorDenied`.
    AdministratorDenied = 7,
}

impl ElementAnchoredBubbleVariant {
    /// `kMaxValue`, the same as `kAdministratorDenied`.
    pub const MAX_VALUE: Self = Self::AdministratorDenied;
}

/// `permissions::PermissionAutoRevocationHistory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionAutoRevocationHistory {
    /// `NONE`.
    None = 0,
    /// `PREVIOUSLY_AUTO_REVOKED`.
    PreviouslyAutoRevoked = 1,
}

impl PermissionAutoRevocationHistory {
    /// `kMaxValue`, the same as `PREVIOUSLY_AUTO_REVOKED`.
    pub const MAX_VALUE: Self = Self::PreviouslyAutoRevoked;
}

/// `permissions::PermissionChangeAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionChangeAction {
    /// `REVOKED`.
    Revoked = 0,
    /// `REALLOWED`.
    Reallowed = 1,
    /// `RESET_FROM_ALLOWED`.
    ResetFromAllowed = 2,
    /// `RESET_FROM_DENIED`.
    ResetFromDenied = 3,
    /// `REMEMBER_CHECKBOX_TOGGLED`.
    RememberCheckboxToggled = 4,
}

impl PermissionChangeAction {
    /// `kMaxValue`, the same as `REMEMBER_CHECKBOX_TOGGLED`.
    pub const MAX_VALUE: Self = Self::RememberCheckboxToggled;
}

/// `permissions::ElementAnchoredBubbleAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ElementAnchoredBubbleAction {
    /// `kGranted`.
    Granted = 0,
    /// `kGrantedOnce`.
    GrantedOnce = 1,
    /// `kDenied`.
    Denied = 2,
    /// `kOk`.
    Ok = 3,
    /// `kDismissedXButton`.
    DismissedXButton = 4,
    /// `kDismissedScrim`.
    DismissedScrim = 5,
    /// `kSystemSettings`.
    SystemSettings = 6,
}

impl ElementAnchoredBubbleAction {
    /// `kMaxValue`, the same as `kSystemSettings`.
    pub const MAX_VALUE: Self = Self::SystemSettings;
}

/// `permissions::PermissionIgnoredReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionIgnoredReason {
    /// `WINDOW_CLOSED`.
    WindowClosed = 0,
    /// `TAB_CLOSED`.
    TabClosed = 1,
    /// `NAVIGATION`.
    Navigation = 2,
    /// `UNKNOWN`.
    Unknown = 3,
}

impl PermissionIgnoredReason {
    /// `NUM`: the number of values.
    pub const NUM: i32 = 4;
}

/// `permissions::PermissionChangeInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PermissionChangeInfo {
    /// `kInfobarShownPageReloadPermissionUsed`.
    InfobarShownPageReloadPermissionUsed = 0,
    /// `kInfobarShownPageReloadPermissionNotUsed`.
    InfobarShownPageReloadPermissionNotUsed = 1,
    /// `kInfobarShownNoPageReloadPermissionUsed`.
    InfobarShownNoPageReloadPermissionUsed = 2,
    /// `kInfobarShownNoPageReloadPermissionNotUsed`.
    InfobarShownNoPageReloadPermissionNotUsed = 3,
    /// `kInfobarNotShownPageReloadPermissionUsed`.
    InfobarNotShownPageReloadPermissionUsed = 4,
    /// `kInfobarNotShownPageReloadPermissionNotUsed`.
    InfobarNotShownPageReloadPermissionNotUsed = 5,
    /// `kInfobarNotShownNoPageReloadPermissionUsed`.
    InfobarNotShownNoPageReloadPermissionUsed = 6,
    /// `kInfobarNotShownNoPageReloadPermissionNotUsed`.
    InfobarNotShownNoPageReloadPermissionNotUsed = 7,
}

impl PermissionChangeInfo {
    /// `kMaxValue`, the same as `kInfobarNotShownNoPageReloadPermissionNotUsed`.
    pub const MAX_VALUE: Self = Self::InfobarNotShownNoPageReloadPermissionNotUsed;
}

/// `permissions::DismissalType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DismissalType {
    /// `kUnspecified`.
    Unspecified = 0,
    /// `kNavigateBack`.
    NavigateBack = 1,
    /// `kTouchOutside`.
    TouchOutside = 2,
    /// `kAutodismissNoContext`.
    AutodismissNoContext = 3,
    /// `kAutodismissOsDenied`.
    AutodismissOsDenied = 4,
    /// `kAutodismissNoDialogManager`.
    AutodismissNoDialogManager = 5,
    /// `kCloseButtonClicked`.
    CloseButtonClicked = 6,
}

impl DismissalType {
    /// `kMaxValue`, the same as `kCloseButtonClicked`.
    pub const MAX_VALUE: Self = Self::CloseButtonClicked;
}

/// `permissions::UkmPermissionPromptOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum UkmPermissionPromptOptions {
    /// `APPROXIMATE_LOCATION`.
    ApproximateLocation = 1,
    /// `PRECISE_LOCATION`.
    PreciseLocation = 2,
}

impl UkmPermissionPromptOptions {
    /// `kMaxValue`, the same as `PRECISE_LOCATION`.
    pub const MAX_VALUE: Self = Self::PreciseLocation;
}

/// `permissions::GeolocationPromptType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum GeolocationPromptType {
    /// `kApproximateOrPrecise`.
    ApproximateOrPrecise = 0,
    /// `kApproximateOnly`.
    ApproximateOnly = 1,
    /// `kUpgradeToPrecise`.
    UpgradeToPrecise = 2,
}

impl GeolocationPromptType {
    /// `kMaxValue`, the same as `kUpgradeToPrecise`.
    pub const MAX_VALUE: Self = Self::UpgradeToPrecise;
}

/// `kQuietPromptDispositions`: the prompt dispositions that are quiet.
pub const QUIET_PROMPT_DISPOSITIONS: [PermissionPromptDisposition; 7] = [
    PermissionPromptDisposition::LocationBarRightStaticIcon,
    PermissionPromptDisposition::LocationBarRightAnimatedIcon,
    PermissionPromptDisposition::LocationBarLeftQuietChip,
    PermissionPromptDisposition::LocationBarLeftQuietAbusiveChip,
    PermissionPromptDisposition::MiniInfobar,
    PermissionPromptDisposition::MessageUi,
    PermissionPromptDisposition::LocationBarLeftQuietIcon,
];

/// `kLoudPromptDispositions`: the prompt dispositions that are loud.
pub const LOUD_PROMPT_DISPOSITIONS: [PermissionPromptDisposition; 7] = [
    PermissionPromptDisposition::AnchoredBubble,
    PermissionPromptDisposition::ElementAnchoredBubble,
    PermissionPromptDisposition::CustomModalDialog,
    PermissionPromptDisposition::ModalDialog,
    PermissionPromptDisposition::LocationBarLeftChip,
    PermissionPromptDisposition::LocationBarLeftChipAutoBubble,
    PermissionPromptDisposition::MessageUiLoud,
];

// The C++ static_assert: the loud and quiet sets together hold all the
// dispositions except `NotApplicable` and `NoneVisible`, which are in neither.
const _: () = assert!(
    LOUD_PROMPT_DISPOSITIONS.len() + QUIET_PROMPT_DISPOSITIONS.len()
        == PermissionPromptDisposition::MAX_VALUE as usize - 2
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_match_the_header() {
        assert_eq!(PermissionAction::Granted as i32, 0);
        assert_eq!(PermissionAction::GrantedOnce as i32, 5);
        assert_eq!(PermissionAction::MAX_VALUE, PermissionAction::GrantedOnce);
        assert_eq!(RequestTypeForUma::Unknown as i32, 0);
        assert_eq!(RequestTypeForUma::PermissionAmbientLogin as i32, 49);
        assert_eq!(RequestTypeForUma::NUM, 50);
        assert_eq!(AdaptiveTriggers::ThreeConsecutiveDenies as i32, 0x01);
        assert_eq!(PermissionEmbargoStatus::RecentDisplay as i32, 4);
        assert_eq!(PermissionEmbargoStatus::NUM, 5);
        assert_eq!(PermissionHeaderPolicyForUMA::NUM, 6);
        assert_eq!(PermissionIgnoredReason::NUM, 4);
        assert_eq!(PermissionPromptDisposition::MAX_VALUE as i32, 16);
        assert_eq!(PermissionPromptDisposition::MessageUiLoud as i32, 15);
        assert_eq!(DismissalType::NavigateBack as i32, 1);
        assert_eq!(GeolocationPromptType::MAX_VALUE as i32, 2);
        assert_eq!(UkmPermissionPromptOptions::PreciseLocation as i32, 2);
    }

    #[test]
    fn prompt_dispositions_split_into_quiet_and_loud() {
        assert_eq!(QUIET_PROMPT_DISPOSITIONS.len(), 7);
        assert_eq!(LOUD_PROMPT_DISPOSITIONS.len(), 7);
        assert!(QUIET_PROMPT_DISPOSITIONS.contains(&PermissionPromptDisposition::MessageUi));
        assert!(LOUD_PROMPT_DISPOSITIONS.contains(&PermissionPromptDisposition::MessageUiLoud));
        for quiet in QUIET_PROMPT_DISPOSITIONS {
            assert!(!LOUD_PROMPT_DISPOSITIONS.contains(&quiet));
        }
    }
}
