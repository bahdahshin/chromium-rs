// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Catalog names of notifications, nudges and toasts of
//! `ash/constants/notifier_catalogs.h`.

/// `ash::NotificationCatalogName`: the catalog of a notification.
///
/// The C++ marks some values as deprecated or removed. They are left
/// out, so the numbers 3, 4, 5, 6, 7, 8, 9, 10, 12, 44, 49, 56, 65, 67, 80, 81, 90, 98, 115, 116, 120, 155, 168, 173, 174 are not used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum NotificationCatalogName {
    None = 0,
    TestCatalogName = 1,
    ManagementTransition = 2,
    DeprecatedAccelerator = 11,
    DockedMagnifierEnabled = 13,
    HighContrastEnabled = 14,
    FullScreenMagnifierEnabled = 15,
    AccessibilityFeatureDisabled = 16,
    DisplayError = 17,
    DisplayChange = 18,
    DualRole = 19,
    Eol = 20,
    PendingEol = 21,
    Hats = 22,
    KerberosTicketExpiry = 23,
    MobileData = 24,
    MultiDevice = 25,
    NetworkOutOfCredits = 26,
    NetworkConnectionError = 27,
    NetworkVpnConnectionLost = 28,
    NetworkCellularActivated = 29,
    NetworkActivationError = 30,
    PasswordExpiry = 31,
    DeviceAccountSigninError = 32,
    SecondaryAccountSigninError = 33,
    SyncError = 34,
    TetherPotentialHotspot = 35,
    TetherSetupRequired = 36,
    TetherConnectionError = 37,
    ScreenTimeLimitUpdated = 38,
    BedtimeUpdated = 39,
    TimeLimitOverride = 40,
    ScreenTimeLimit = 41,
    BedtimeLimit = 42,
    TpmFirmwareUpdate = 43,
    ReleaseNotes = 45,
    Sms = 46,
    AssistantNotification = 47,
    FastPair = 48,
    BatteryNotifier = 50,
    MicrophoneMute = 51,
    Cast = 52,
    SessionLengthTimeout = 53,
    LocaleUpdate = 54,
    Tracing = 55,
    PcieLimitedPerformance = 57,
    PcieGuestMode = 58,
    PciePeripheralBlocked = 59,
    DetachableBaseRequiresUpdate = 60,
    DetachableBasePairingNotification = 61,
    FirmwareUpdate = 62,
    PeripheralBattery = 63,
    BluetoothPairingRequest = 64,
    CellularSetup = 66,
    WifiToggle = 68,
    UsbPeripheralInvalidDpCable = 69,
    UsbPeripheralInvalidUsb4ValidTbtCable = 70,
    UsbPeripheralInvalidUsb4Cable = 71,
    UsbPeripheralInvalidTbtCable = 72,
    UsbPeripheralSpeedLimitingCable = 73,
    GestureEducation = 74,
    Update = 75,
    ArcSnapshotReboot = 76,
    PhoneHubTetherFailed = 77,
    CapsLock = 78,
    NightLight = 79,
    It2MeConfirmation = 82,
    HpsNotify = 83,
    NearbyShare = 84,
    UpdateRequired = 85,
    FileSystemProvider = 86,
    EasyUnlockChromebookAdded = 87,
    EasyUnlockPairingChange = 88,
    EasyUnlockPairingChangeApplied = 89,
    SystemProxy = 91,
    DlpPolicy = 92,
    PacketCapture = 93,
    EcheAppRetryConnection = 94,
    EcheAppInactivity = 95,
    EcheAppFromWebWithoutButton = 96,
    EcheAppScreenLock = 97,
    Projector = 99,
    WebsiteApproval = 100,
    ArcMigrationGuide = 101,
    BorealisContext = 102,
    ArcProvision = 103,
    UsbPrinter = 104,
    CupsPrintJob = 105,
    ArcBootError = 106,
    DeviceCommandReset = 107,
    CrostiniLowDisk = 108,
    ScreenCapture = 109,
    LowDisk = 110,
    EventRewriterDeprecation = 111,
    VmCameraMic = 112,
    SecurityToken = 113,
    CrostiniExportImport = 114,
    NetworkPortalDetector = 117,
    CrostiniPackage = 118,
    CrostiniUpgradeAvailable = 119,
    AdbSideloadingDisallowed = 121,
    AdbSideloadingPowerwashPlanned = 122,
    AdbSideloadingPowerwashOnReboot = 123,
    AppTime = 124,
    CrosUsbDetector = 125,
    PowerwashRequest = 126,
    PowerwashRequestError = 127,
    CameraPrivacySwitch = 128,
    AutoLaunch = 129,
    PasswordChange = 130,
    AnnouncementNotification = 131,
    WebUsb = 132,
    BackgroundCrash = 133,
    DownloadNotification = 134,
    AdaptiveCharging = 135,
    ManagedSimLock = 136,
    SpokenFeedbackEnabled = 137,
    BrailleDisplayConnected = 138,
    SpokenFeedbackBrailleEnabled = 139,
    SwitchAccessEnabled = 140,
    SpeechRecognitionFilesDownloaded = 141,
    SpeechRecognitionFilesFailed = 142,
    LowPowerCharger = 143,
    LowPowerAdapter = 144,
    TpmAutoUpdatePlanned = 145,
    TpmAutoUpdateOnReboot = 146,
    PrivacyIndicators = 147,
    TailoredSecurityDisabled = 148,
    TailoredSecurityEnabled = 149,
    TailoredSecurityPromotion = 150,
    ArcLowDiskSpacePreStop = 151,
    ArcLowDiskSpacePostStop = 152,
    MultiCapture = 153,
    PrivacyHubCamera = 154,
    EcheAppNetworkSetting = 156,
    PrivacyHubMicAndCamera = 157,
    ArcVmDataMigration = 158,
    WebHid = 159,
    DoNotDisturb = 160,
    DictationAllDlcsDownloaded = 161,
    DictationNoDlcsDownloaded = 162,
    DicationOnlyPumpkinDownloaded = 163,
    DictationOnlySodaDownloaded = 164,
    IphGoogleOneOffer = 165,
    LockScreen = 166,
    WebAppSettings = 167,
    Hotspot = 169,
    GeolocationSwitch = 170,
    MultiCaptureOnLogin = 171,
    FloatingWorkspace = 172,
    SubAppsUninstall = 175,
    NetworkCarrierUnlock = 176,
    CoralFeature = 177,
    InputDeviceSettings = 178,
    DocumentScanning = 179,
    GrowthFramework = 180,
    AudioSelection = 181,
    ExtendedUpdatesAvailable = 182,
    OnDeviceAppControls = 183,
    FaceGazeAssetsDownloaded = 184,
    FaceGazeAssetsFailed = 185,
    DeviceRestrictionScheduleUpcomingLogout = 186,
    DeviceRestrictionSchedulePostLogout = 187,
    TouchpadDisabled = 188,
    OnTaskEnterLockedMode = 189,
    OnTaskSessionEnd = 190,
    OnTaskAddContentToBundle = 191,
    OnTaskRemoveContentFromBundle = 192,
    ScannerAction = 193,
    ChromeAppDeprecation = 194,
    DownloadImageFromLobster = 195,
    BocaSpotlightStarted = 196,
    FaceGazeActive = 197,
    UsbPeripheralDeviceOrEndpointLimit = 198,
    DemoMode = 199,
    ArcDlcInstall = 200,
    IncompatibleCharger = 201,
    CameraUpload = 202,
    FrozenUpdateNotification = 203,
    DeviceCommandGeolocation = 204,
    LocalAuthFactorsComplexity = 205,
    IsolatedWebAppUpdate = 206,
}

/// `ash::NudgeCatalogName`: the catalog of a nudge.
///
/// The C++ marks some values as deprecated or removed. They are left
/// out, so the numbers 2, 3, 5, 17, 18, 26, 27 are not used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum NudgeCatalogName {
    TestCatalogName = 0,
    Dictation = 1,
    Autozoom = 4,
    PhoneHub = 6,
    ClipboardHistoryZeroState = 7,
    ClipboardHistoryOnboarding = 8,
    DisableDiacritics = 9,
    ClipboardHistoryDuplicateCopy = 10,
    VideoConferenceTraySpeakOnMuteDetected = 11,
    VideoConferenceTrayMicrophoneUseWhileHwDisabled = 12,
    VideoConferenceTrayMicrophoneUseWhileSwDisabled = 13,
    VideoConferenceTrayCameraUseWhileHwDisabled = 14,
    VideoConferenceTrayCameraUseWhileSwDisabled = 15,
    VideoConferenceTraySpeakOnMuteOptIn = 16,
    VideoConferenceTrayCameraMicrophoneUseWhileDisabled = 19,
    MultitaskMenuClamshell = 20,
    MultitaskMenuTablet = 21,
    CaptureModeEducationShortcutNudge = 22,
    CaptureModeEducationShortcutTutorial = 23,
    CaptureModeEducationQuickSettingsNudge = 24,
    GameDashboardControlsNudge = 25,
    FocusModeEndingMomentNudge = 28,
    InformedRestoreEducationNudge = 29,
    GrowthCampaignNudge = 30,
    SearchTopRowKeyPressed = 31,
    SixPackRemappingPressed = 32,
    CapsLockShortcutPressed = 33,
    Mahi = 34,
    BirchPrivacy = 35,
    VideoConferenceTraySidetoneNotSupported = 36,
    VideoConferenceTraySidetoneEnabled = 37,
    GraduationAppEnabled = 38,
    SunfishLauncherNudge = 39,
    SunfishIncognitoNudge = 40,
}

/// `ash::ToastCatalogName`: the catalog of a toast.
///
/// The C++ marks some values as deprecated or removed. They are left
/// out, so the numbers 17, 18, 19, 20, 36, 37, 40, 41, 43, 53, 54 are not used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ToastCatalogName {
    VirtualDesksLimitMax = 0,
    VirtualDesksLimitMin = 1,
    AssistantError = 2,
    DebugCommand = 3,
    AssistantUnboundService = 4,
    StylusPrompt = 5,
    AppResizable = 6,
    KioskAppError = 7,
    BluetoothDevicePaired = 8,
    BluetoothDeviceDisconnected = 9,
    BluetoothDeviceConnected = 10,
    BluetoothAdapterDiscoverable = 11,
    EncourageUnlock = 12,
    NetworkAutoConnect = 13,
    AssistantLoading = 14,
    TestCatalogName = 15,
    MaximumDeskLaunchTemplate = 16,
    MoveVisibleOnAllDesksWindow = 21,
    AppCannotSnap = 22,
    CrostiniUnsupportedVirtualKeyboard = 23,
    CrostiniUnsupportedIme = 24,
    CopyToClipboardShareAction = 25,
    ClipboardBlockedAction = 26,
    ClipboardWarnOnPaste = 27,
    AppNotAvailable = 28,
    CameraPrivacySwitchOff = 29,
    CameraPrivacySwitchOn = 30,
    ExtensionInstallSuccess = 31,
    AccountRemoved = 32,
    DeskTemplateTooLarge = 33,
    UndoCloseAll = 34,
    EcheAppToast = 35,
    EcheTrayTabletModeNotSupported = 38,
    NotificationCenterTrayNoNotifications = 39,
    CopyGifToClipboardAction = 42,
    BatterySaverDisabled = 44,
    DictationNoFocusedTextField = 45,
    BatterySaverEnabled = 46,
    DictationMicMuted = 47,
    VideoConferenceTraySpeakOnMuteOptInConfirmation = 48,
    AppNotClosable = 49,
    GameDashboardEnterTablet = 50,
    InformedRestoreOnboarding = 51,
    TouchpadDisabled = 52,
    OnTaskUrlBlocked = 55,
    CopyImageToClipboardAction = 56,
    CaptureModeTextCopied = 57,
    CoralSavedGroupLimitMax = 58,
    ScannerActionSuccess = 59,
    ScannerActionFailure = 60,
    CameraNowAllowed = 61,
    CameraNowDisallowed = 62,
    CameraForceDisabled = 63,
    ClipboardHistoryDisabledByPolicy = 64,
}

impl NotificationCatalogName {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IsolatedWebAppUpdate;
}

impl NudgeCatalogName {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SunfishIncognitoNudge;
}

impl ToastCatalogName {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ClipboardHistoryDisabledByPolicy;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_max_values_match_the_cpp() {
        assert_eq!(NotificationCatalogName::None as i32, 0);
        assert_eq!(NotificationCatalogName::TestCatalogName as i32, 1);
        assert_eq!(
            NotificationCatalogName::MAX_VALUE,
            NotificationCatalogName::IsolatedWebAppUpdate
        );
        assert_eq!(NotificationCatalogName::MAX_VALUE as i32, 206);
        assert_eq!(NudgeCatalogName::TestCatalogName as i32, 0);
        assert_eq!(NudgeCatalogName::MAX_VALUE as i32, 40);
        assert_eq!(ToastCatalogName::KioskAppError as i32, 7);
        assert_eq!(ToastCatalogName::MAX_VALUE as i32, 64);
    }

    #[test]
    fn values_after_a_deprecated_gap_keep_their_number() {
        // Value 4 of NudgeCatalogName is kAutozoom, and value 5 was deprecated.
        assert_eq!(NudgeCatalogName::Autozoom as i32, 4);
        assert_eq!(NudgeCatalogName::PhoneHub as i32, 6);
    }
}
