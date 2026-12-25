//! Feature flags from `ash/constants/ash_features.h` and `ash_features.cc`.
//!
//! The C++ reads the global `base::FeatureList`. Here the list is passed in,
//! and a feature that is not set uses its default, as in C++ before the list
//! is initialized. Functions that read a command switch also take the
//! [`CommandLine`], because the C++ reads the global process command line.

use std::borrow::Cow;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::TimeDelta;

use crate::ash_switches as switches;

/// Whether the build is the Google Chrome branding. The open-source Chromium
/// build this port follows is not branded, so the branded code paths are off.
const GOOGLE_CHROME_BRANDING: bool = false;

/// `base::FeatureParam<T>`: a parameter of a feature, with its default.
///
/// `parse` gives `None` for a value it does not understand, and then the
/// default is used. As in C++, a disabled feature gives the default.
pub struct FeatureParam<T> {
    pub feature: Feature,
    pub name: &'static str,
    pub default: T,
    pub parse: fn(&str) -> Option<T>,
}

impl<T: Clone> FeatureParam<T> {
    /// The value of the parameter in `features`.
    pub fn get(&self, features: &FeatureList) -> T {
        features
            .param(&self.feature, self.name)
            .and_then(self.parse)
            .unwrap_or_else(|| self.default.clone())
    }
}

fn parse_i32(value: &str) -> Option<i32> {
    string_to_i32(value)
}

fn parse_f64(value: &str) -> Option<f64> {
    string_to_f64(value)
}

/// `base::IsAsciiWhitespace()`: tab, line feed, vertical tab, form feed,
/// carriage return and space.
fn is_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | b' ')
}

/// `base::StringToInt()` for an `int`.
///
/// Leading ASCII whitespace is skipped, but only before a positive number, so
/// `" 12"` and `"+12"` give 12 and `" -12"` gives nothing. The rest must be
/// decimal digits with no sign after the first one, and must fit in an `i32`.
pub(crate) fn string_to_i32(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let start = bytes
        .iter()
        .position(|&byte| !is_ascii_whitespace(byte))
        .unwrap_or(bytes.len());
    let (negative, digits) = match bytes.get(start) {
        Some(b'-') if start == 0 => (true, &bytes[start + 1..]),
        // A `-` after whitespace is not a sign in C++.
        Some(b'-') => return None,
        Some(b'+') => (false, &bytes[start + 1..]),
        _ => (false, &bytes[start..]),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    // `i64` holds every `i32` magnitude, and digits past that are an overflow.
    let magnitude = digits.iter().try_fold(0_i64, |value, &digit| {
        value.checked_mul(10)?.checked_add(i64::from(digit - b'0'))
    })?;
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).ok()
}

/// `base::StringToDouble()`.
///
/// The text must be a plain decimal number with an optional sign and exponent.
/// Leading whitespace, `inf`, `nan` and hex are not accepted, and a value that
/// overflows to infinity is rejected.
pub(crate) fn string_to_f64(text: &str) -> Option<f64> {
    let plain = !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E'));
    if !plain {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    value.is_finite().then_some(value)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_time_delta(value: &str) -> Option<TimeDelta> {
    time_delta_from_string(value)
}

fn parse_string(value: &str) -> Option<Cow<'static, str>> {
    Some(Cow::Owned(value.to_owned()))
}

/// `base::TimeDeltaFromString()`. chromium-base has no such parser, so it is
/// written here. Accepts "-" or "+", "0", "inf", and one or more pairs of a
/// decimal number and a unit (ns, us, ms, s, m, h, d).
pub fn time_delta_from_string(duration: &str) -> Option<TimeDelta> {
    let (sign, rest) = match duration.strip_prefix('-') {
        Some(rest) => (-1_i64, rest),
        None => (1_i64, duration.strip_prefix('+').unwrap_or(duration)),
    };
    if rest.is_empty() {
        return None;
    }
    if rest == "0" {
        return Some(TimeDelta::ZERO);
    }
    if rest == "inf" {
        return Some(if sign == 1 {
            TimeDelta::MAX
        } else {
            TimeDelta::MIN
        });
    }
    let mut delta = TimeDelta::ZERO;
    let mut rest = rest;
    while !rest.is_empty() {
        let (number, after_number) = consume_duration_number(rest)?;
        let (unit, after_unit) = consume_duration_unit(after_number)?;
        rest = after_unit;
        if number.int_part != 0 {
            delta += unit.mul(sign * number.int_part);
        }
        if number.frac_part != 0 {
            let fraction = (sign as f64) * (number.frac_part as f64) / (number.frac_scale as f64);
            delta += TimeDelta::from_micros((unit.in_micros() as f64 * fraction) as i64);
        }
    }
    Some(delta)
}

struct ParsedDecimal {
    int_part: i64,
    frac_part: i64,
    frac_scale: i64,
}

fn digit_at(bytes: &[u8], index: usize) -> Option<i64> {
    match bytes.get(index) {
        Some(b) if b.is_ascii_digit() => Some(i64::from(b - b'0')),
        _ => None,
    }
}

fn consume_duration_number(text: &str) -> Option<(ParsedDecimal, &str)> {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut int_part: i64 = 0;
    while let Some(d) = digit_at(bytes, index) {
        if int_part > i64::MAX / 10 {
            return None;
        }
        int_part *= 10;
        if int_part > i64::MAX - d {
            return None;
        }
        int_part += d;
        index += 1;
    }
    let int_part_empty = index == 0;
    let mut frac_part: i64 = 0;
    let mut frac_scale: i64 = 1;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        while let Some(d) = digit_at(bytes, index) {
            if frac_scale <= i64::MAX / 10 {
                // The fraction stays below the scale, so this cannot overflow.
                frac_part = frac_part * 10 + d;
                frac_scale *= 10;
            }
            index += 1;
        }
        if int_part_empty && frac_scale == 1 {
            return None;
        }
    } else if int_part_empty {
        return None;
    }
    let parsed = ParsedDecimal {
        int_part,
        frac_part,
        frac_scale,
    };
    Some((parsed, text.get(index..)?))
}

fn consume_duration_unit(text: &str) -> Option<(TimeDelta, &str)> {
    // "ms" must come before "m", so that milliseconds are not minutes.
    const UNITS: [(&str, i64); 7] = [
        ("ns", 0),
        ("us", 1),
        ("ms", 1_000),
        ("s", 1_000_000),
        ("m", 60_000_000),
        ("h", 3_600_000_000),
        ("d", 86_400_000_000),
    ];
    for (prefix, micros) in UNITS {
        if let Some(rest) = text.strip_prefix(prefix) {
            return Some((TimeDelta::from_micros(micros), rest));
        }
    }
    None
}

// Enums of the feature parameters.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatterySaverNotificationBehavior {
    BSMAutoEnable,
    BSMOptIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorealisZinkGlDriverParam {
    ZinkEnableRecommended,
    ZinkEnableAll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MantisModel {
    V1,
    V2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemShortcutBehaviorParam {
    NormalShortcutBehavior,
    IgnoreCommonVdiShortcutList,
    IgnoreCommonVdiShortcutListFullscreenOnly,
    AllowSearchBasedPassthrough,
    AllowSearchBasedPassthroughFullscreenOnly,
}

fn parse_battery_saver_notification_behavior(
    value: &str,
) -> Option<BatterySaverNotificationBehavior> {
    match value {
        "kBSMAutoEnable" => Some(BatterySaverNotificationBehavior::BSMAutoEnable),
        "kBSMOptIn" => Some(BatterySaverNotificationBehavior::BSMOptIn),
        _ => None,
    }
}

fn parse_borealis_zink_gl_driver_param(value: &str) -> Option<BorealisZinkGlDriverParam> {
    match value {
        "ZinkEnableRecommended" => Some(BorealisZinkGlDriverParam::ZinkEnableRecommended),
        "ZinkEnableAll" => Some(BorealisZinkGlDriverParam::ZinkEnableAll),
        _ => None,
    }
}

fn parse_mantis_model(value: &str) -> Option<MantisModel> {
    match value {
        "v1" => Some(MantisModel::V1),
        "v2" => Some(MantisModel::V2),
        _ => None,
    }
}

fn parse_system_shortcut_behavior_param(value: &str) -> Option<SystemShortcutBehaviorParam> {
    match value {
        "ignore_common_vdi_shortcuts" => {
            Some(SystemShortcutBehaviorParam::IgnoreCommonVdiShortcutList)
        }
        "ignore_common_vdi_shortcut_fullscreen_only" => {
            Some(SystemShortcutBehaviorParam::IgnoreCommonVdiShortcutListFullscreenOnly)
        }
        "allow_search_based_passthrough" => {
            Some(SystemShortcutBehaviorParam::AllowSearchBasedPassthrough)
        }
        "allow_search_based_passthrough_fullscreen_only" => {
            Some(SystemShortcutBehaviorParam::AllowSearchBasedPassthroughFullscreenOnly)
        }
        _ => None,
    }
}

// Features. Names are the C++ names without the leading `k`.
pub const ON_DEVICE_APP_CONTROLS: Feature = Feature {
    name: "OnDeviceAppControls",
    enabled_by_default: true,
};
pub const ALLOW_AMBIENT_EQ: Feature = Feature {
    name: "AllowAmbientEQ",
    enabled_by_default: false,
};
pub const ALLOW_CROSS_DEVICE_FEATURE_SUITE: Feature = Feature {
    name: "AllowCrossDeviceFeatureSuite",
    enabled_by_default: true,
};
pub const ALWAYS_REINSTALL_SYSTEM_WEB_APPS: Feature = Feature {
    name: "ReinstallSystemWebApps",
    enabled_by_default: false,
};
pub const AMBIENT_EQ_DEFAULT_OFF: Feature = Feature {
    name: "AmbientEQDefaultOff",
    enabled_by_default: false,
};
pub const AMBIENT_MODE_DEV_USE_PROD_FEATURE: Feature = Feature {
    name: "ChromeOSAmbientModeDevChannelUseProdServer",
    enabled_by_default: false,
};
pub const APPLY_MANAGED_PROXY_BYPASS_LIST_VERBATIM: Feature = Feature {
    name: "ApplyManagedProxyBypassListVerbatim",
    enabled_by_default: true,
};
pub const ARC_ADB_SIDELOADING_FEATURE: Feature = Feature {
    name: "ArcAdbSideloading",
    enabled_by_default: false,
};
pub const ASH_SESSION_RESTORE_DEFER_OCCLUDED_ACTIVE_TAB_LOAD: Feature = Feature {
    name: "AshSessionRestoreDeferOccludedActiveTabLoad",
    enabled_by_default: true,
};
pub const AUDIO_SELECTION_IMPROVEMENT: Feature = Feature {
    name: "AudioSelectionImprovement",
    enabled_by_default: false,
};
pub const AUDIO_FOCUS_SETTING: Feature = Feature {
    name: "AudioFocusSetting",
    enabled_by_default: false,
};
pub const AUTO_NIGHT_LIGHT: Feature = Feature {
    name: "AutoNightLight",
    enabled_by_default: false,
};
pub const AUTO_SCREEN_BRIGHTNESS: Feature = Feature {
    name: "AutoScreenBrightness",
    enabled_by_default: true,
};
pub const AUTO_SIGN_OUT: Feature = Feature {
    name: "AutoSignOut",
    enabled_by_default: true,
};
pub const AUTOZOOM_NUDGE_SESSION_RESET: Feature = Feature {
    name: "AutozoomNudgeSessionReset",
    enabled_by_default: false,
};
pub const BATTERY_SAVER: Feature = Feature {
    name: "CrosBatterySaver",
    enabled_by_default: true,
};
pub const BABEL_ORCA: Feature = Feature {
    name: "BabelOrca",
    enabled_by_default: true,
};
pub const BATTERY_SAVER_ALWAYS_ON: Feature = Feature {
    name: "CrosBatterySaverAlwaysOn",
    enabled_by_default: false,
};
pub const BLUETOOTH_QUALITY_REPORT: Feature = Feature {
    name: "BluetoothQualityReport",
    enabled_by_default: false,
};
pub const BOCA_UBER: Feature = Feature {
    name: "BocaUber",
    enabled_by_default: true,
};
pub const BOCA: Feature = Feature {
    name: "Boca",
    enabled_by_default: false,
};
pub const BOCA_CONSUMER: Feature = Feature {
    name: "BocaConsumer",
    enabled_by_default: false,
};
pub const BOCA_CUSTOM_POLLING: Feature = Feature {
    name: "BocaCustomPolling",
    enabled_by_default: true,
};
pub const ON_TASK_STATUS_CHECK: Feature = Feature {
    name: "OnTaskStatusCheck",
    enabled_by_default: true,
};
pub const BOCA_ON_TASK_POD: Feature = Feature {
    name: "BocaOnTaskPod",
    enabled_by_default: true,
};
pub const BOCA_ON_TASK_UNMUTE_BROWSER_TABS_ON_UNLOCK: Feature = Feature {
    name: "BocaOnTaskUnmuteBrowserTabsOnUnlock",
    enabled_by_default: true,
};
pub const BOCA_LOCKED_MODE_CUSTOM_COUNTDOWN_DURATION: Feature = Feature {
    name: "BocaLockedModeCustomCountdownDuration",
    enabled_by_default: true,
};
pub const BOCA_STUDENT_HEARTBEAT: Feature = Feature {
    name: "BocaStudentHeartbeat",
    enabled_by_default: true,
};
pub const BOCA_STUDENT_HEARTBEAT_CUSTOM_INTERVAL: Feature = Feature {
    name: "BocaStudentHeartbeatCustomInterval",
    enabled_by_default: false,
};
pub const BOCA_SPOTLIGHT: Feature = Feature {
    name: "BocaSpotlight",
    enabled_by_default: true,
};
pub const BOCA_GEMINI_INTEGRATION: Feature = Feature {
    name: "BocaGeminiIntegration",
    enabled_by_default: true,
};
pub const BOCA_NETWORK_RESTRICTION: Feature = Feature {
    name: "BocaNetworkRestriction",
    enabled_by_default: false,
};
pub const BOCA_CLIENT_TYPE_FOR_SPEECH_RECOGNITION: Feature = Feature {
    name: "BocaClientTypeForSpeechRecognition",
    enabled_by_default: true,
};
pub const BOCA_ADJUST_CAPTION_BUBBLE_ON_EXPAND: Feature = Feature {
    name: "BocaAdjustCaptionBubbleOnExpand",
    enabled_by_default: true,
};
pub const BOCA_KEEP_SWA_OPEN_ON_SESSION_ENDED: Feature = Feature {
    name: "BocaKeepSWAOpenOnSessionEnded",
    enabled_by_default: true,
};
pub const BOCA_MATERIAL_TYPE_UI_INDICATOR: Feature = Feature {
    name: "BocaMaterialTypeUiIndicator",
    enabled_by_default: true,
};
pub const BOCA_SEQUENTIAL_SESSION_LOAD: Feature = Feature {
    name: "BocaSequentialSessionLoad",
    enabled_by_default: true,
};
pub const BOCA_LOCK_PAUSE_UPDATE: Feature = Feature {
    name: "BocaLockPauseUpdate",
    enabled_by_default: true,
};
pub const BOCA_NAV_SETTINGS_DIALOG: Feature = Feature {
    name: "BocaNavSettingsDialog",
    enabled_by_default: true,
};
pub const BOCA_CAPTION_TOGGLE: Feature = Feature {
    name: "BocaCaptionToggle",
    enabled_by_default: false,
};
pub const BOCA_SPOTLIGHT_ROBOT_REQUESTER: Feature = Feature {
    name: "BocaSpotlightRobotRequester",
    enabled_by_default: true,
};
pub const BOCA_SEQUENTIAL_INSERT_ACTIVITY: Feature = Feature {
    name: "BocaSequentialInsertActivity",
    enabled_by_default: true,
};
pub const BOCA_TRANSLATE_TOGGLE: Feature = Feature {
    name: "BocaTranslateToggle",
    enabled_by_default: true,
};
pub const BOCA_MIGRATE_SPEECH_RECONGNIZER_CLIENT: Feature = Feature {
    name: "BocaMigrateSpeechRecongnizerClient",
    enabled_by_default: true,
};
pub const BOCA_RECEIVER_APP: Feature = Feature {
    name: "BocaReceiverApp",
    enabled_by_default: true,
};
pub const BOCA_CONFIGURE_MAX_STUDENTS: Feature = Feature {
    name: "BocaConfigureMaxStudents",
    enabled_by_default: false,
};
pub const BOCA_SCREEN_SHARING_TEACHER: Feature = Feature {
    name: "BocaScreenSharingTeacher",
    enabled_by_default: true,
};
pub const BOCA_SCREEN_SHARING_STUDENT: Feature = Feature {
    name: "BocaScreenSharingStudent",
    enabled_by_default: true,
};
pub const BOCA_USE_MOJOM_FOR_TABS_AND_WINDOWS: Feature = Feature {
    name: "BocaUseMojomForTabsAndWindows",
    enabled_by_default: false,
};
pub const CAMERA_CLOUD_STORAGE: Feature = Feature {
    name: "CameraCloudStorage",
    enabled_by_default: true,
};
pub const CAMERA_SUPER_RES_SUPPORTED: Feature = Feature {
    name: "CameraSuperResSupported",
    enabled_by_default: false,
};
pub const BOREALIS: Feature = Feature {
    name: "Borealis",
    enabled_by_default: false,
};
pub const BOREALIS_BIG_GL: Feature = Feature {
    name: "BorealisBigGl",
    enabled_by_default: true,
};
pub const BOREALIS_DGPU: Feature = Feature {
    name: "BorealisDGPU",
    enabled_by_default: true,
};
pub const BOREALIS_ENABLE_UNSUPPORTED_HARDWARE: Feature = Feature {
    name: "BorealisEnableUnsupportedHardware",
    enabled_by_default: false,
};
pub const BOREALIS_FORCE_BETA_CLIENT: Feature = Feature {
    name: "BorealisForceBetaClient",
    enabled_by_default: false,
};
pub const BOREALIS_FORCE_DOUBLE_SCALE: Feature = Feature {
    name: "BorealisForceDoubleScale",
    enabled_by_default: false,
};
pub const BOREALIS_LINUX_MODE: Feature = Feature {
    name: "BorealisLinuxMode",
    enabled_by_default: false,
};
pub const BOREALIS_PERMITTED: Feature = Feature {
    name: "BorealisPermitted",
    enabled_by_default: true,
};
pub const BOREALIS_PROVISION: Feature = Feature {
    name: "BorealisProvision",
    enabled_by_default: false,
};
pub const BOREALIS_SCALE_CLIENT_BY_DPI: Feature = Feature {
    name: "BorealisScaleClientByDPI",
    enabled_by_default: true,
};
pub const BOREALIS_ZINK_GL_DRIVER: Feature = Feature {
    name: "BorealisZinkGlDriver",
    enabled_by_default: true,
};
pub const CAPTURE_MODE_ON_DEVICE_OCR: Feature = Feature {
    name: "CaptureModeOnDeviceOcr",
    enabled_by_default: true,
};
pub const CELLULAR_BYPASS_E_SIM_INSTALLATION_CONNECTIVITY_CHECK: Feature = Feature {
    name: "CellularBypassESimInstallationConnectivityCheck",
    enabled_by_default: false,
};
pub const CELLULAR_USE_SECOND_EUICC: Feature = Feature {
    name: "CellularUseSecondEuicc",
    enabled_by_default: false,
};
pub const CLIPBOARD_HISTORY_POLICY: Feature = Feature {
    name: "ClipboardHistoryPolicy",
    enabled_by_default: true,
};
pub const CLOUD_UPLOAD_FOR_MGS: Feature = Feature {
    name: "CloudUploadForMgs",
    enabled_by_default: false,
};
pub const CONCH: Feature = Feature {
    name: "Conch",
    enabled_by_default: false,
};
pub const CONCH_EXPAND_TRANSCRIPTION_LANGUAGE: Feature = Feature {
    name: "ConchExpandTranscriptionLanguage",
    enabled_by_default: true,
};
pub const CONCH_GEN_AI: Feature = Feature {
    name: "ConchGenAi",
    enabled_by_default: true,
};
pub const CONCH_LARGE_MODEL: Feature = Feature {
    name: "ConchLargeModel",
    enabled_by_default: false,
};
pub const CONCH_SYSTEM_AUDIO_FROM_MIC: Feature = Feature {
    name: "ConchSystemAudioFromMic",
    enabled_by_default: false,
};
pub const CORAL_FEATURE: Feature = Feature {
    name: "CoralFeature",
    enabled_by_default: false,
};
pub const CORAL_FEATURE_ALLOWED: Feature = Feature {
    name: "CoralFeatureAllowed",
    enabled_by_default: true,
};
pub const CORAL_FEATURE_MULTI_LANGUAGE: Feature = Feature {
    name: "CoralFeatureMultiLanguage",
    enabled_by_default: false,
};
pub const COPY_CLIENT_KEYS_CERTS_TO_CHAPS: Feature = Feature {
    name: "CopyClientKeysCertsToChaps",
    enabled_by_default: true,
};
pub const CROS_PRIVACY_HUB: Feature = Feature {
    name: "CrosPrivacyHub",
    enabled_by_default: true,
};
pub const CROS_SAFETY_SERVICE: Feature = Feature {
    name: "CrosSafetyService",
    enabled_by_default: false,
};
pub const CROS_SODA_REGIONAL_LANGUAGE_CODE: Feature = Feature {
    name: "CrosSodaRegionalLanguageCode",
    enabled_by_default: true,
};
pub const CROSS_FADE_BOUNDS_CHANGE_ANIMATION: Feature = Feature {
    name: "CrossFadeBoundsChangeAnimation",
    enabled_by_default: true,
};
pub const CRYPTAUTH_ATTESTATION_SYNCING: Feature = Feature {
    name: "CryptauthAttestationSyncing",
    enabled_by_default: false,
};
pub const CROSTINI: Feature = Feature {
    name: "Crostini",
    enabled_by_default: false,
};
pub const CROSTINI_CONTAINERLESS: Feature = Feature {
    name: "CrostiniContainerless",
    enabled_by_default: true,
};
pub const CROSTINI_GPU_SUPPORT: Feature = Feature {
    name: "CrostiniGpuSupport",
    enabled_by_default: false,
};
pub const CROSTINI_RESET_LXD_DB: Feature = Feature {
    name: "CrostiniResetLxdDb",
    enabled_by_default: false,
};
pub const CROSTINI_QT_IME_SUPPORT: Feature = Feature {
    name: "CrostiniQtImeSupport",
    enabled_by_default: false,
};
pub const CROSTINI_VIRTUAL_KEYBOARD_SUPPORT: Feature = Feature {
    name: "CrostiniVirtualKeyboardSupport",
    enabled_by_default: false,
};
pub const CRYPT_AUTH_V2_DEVICE_ACTIVITY_STATUS: Feature = Feature {
    name: "CryptAuthV2DeviceActivityStatus",
    enabled_by_default: true,
};
pub const CRYPT_AUTH_V2_DEVICE_ACTIVITY_STATUS_USE_CONNECTIVITY: Feature = Feature {
    name: "CryptAuthV2DeviceActivityStatusUseConnectivity",
    enabled_by_default: false,
};
pub const DISABLE_GOOGLE_ONE_OFFER_FILES_BANNER: Feature = Feature {
    name: "DisableGoogleOneOfferFilesBanner",
    enabled_by_default: false,
};
pub const CRYPTOHOME_RECOVERY_BY_DEFAULT_FOR_CONSUMERS: Feature = Feature {
    name: "CryptohomeRecoveryByDefaultForConsumers",
    enabled_by_default: true,
};
pub const CRYPTOHOME_RECOVERY_BY_DEFAULT_FOR_ENTERPRISE: Feature = Feature {
    name: "CryptohomeRecoveryByDefaultForEnterprise",
    enabled_by_default: false,
};
pub const DEMO_MODE_APP_RESET_WINDOW_CONTAINER: Feature = Feature {
    name: "DemoModeAppResetWindowContainer",
    enabled_by_default: true,
};
pub const DEMO_MODE_SIGN_IN: Feature = Feature {
    name: "DemoModeSignIn",
    enabled_by_default: true,
};
pub const DEMO_MODE_WALLPAPER_UPDATE: Feature = Feature {
    name: "DemoModeWallpaperUpdate",
    enabled_by_default: true,
};
pub const DEMO_MODE_SIGN_IN_FILE_CLEANUP: Feature = Feature {
    name: "DemoModeSignInFileCleanup",
    enabled_by_default: true,
};
pub const DEPRECATE_QUICK_OFFICE: Feature = Feature {
    name: "DeprecateQuickOffice",
    enabled_by_default: false,
};
pub const DO_NOT_DISTURB_SHORTCUT: Feature = Feature {
    name: "DoNotDisturbShortcut",
    enabled_by_default: true,
};
pub const DESK_TEMPLATE_SYNC: Feature = Feature {
    name: "DeskTemplateSync",
    enabled_by_default: true,
};
pub const DESKS_TEMPLATES: Feature = Feature {
    name: "DesksTemplates",
    enabled_by_default: false,
};
pub const DIACRITICS_ON_PHYSICAL_KEYBOARD_LONGPRESS_DEFAULT_ON: Feature = Feature {
    name: "DiacriticsOnPhysicalKeyboardLongpressDefaultOn",
    enabled_by_default: false,
};
pub const DISABLE_BRUSCHETTA_INSTALL_CHECKS: Feature = Feature {
    name: "DisableBruschettaInstallChecks",
    enabled_by_default: false,
};
pub const DRIVE_FS: Feature = Feature {
    name: "DriveFS",
    enabled_by_default: true,
};
pub const DRIVE_FS_BULK_PINNING_EXPERIMENT: Feature = Feature {
    name: "DriveFsBulkPinningExperiment",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_DRIVE_FS_BULK_PINNING: Feature = Feature {
    name: "FeatureManagementDriveFsBulkPinning",
    enabled_by_default: false,
};
pub const EAP_GTC_WIFI_AUTHENTICATION: Feature = Feature {
    name: "EapGtcWifiAuthentication",
    enabled_by_default: false,
};
pub const ECHE_SWA_DEBUG_MODE: Feature = Feature {
    name: "EcheSWADebugMode",
    enabled_by_default: false,
};
pub const ECHE_SWA_MEASURE_LATENCY: Feature = Feature {
    name: "EcheSWAMeasureLatency",
    enabled_by_default: false,
};
pub const ECHE_SWA_DISABLE_STUN_SERVER: Feature = Feature {
    name: "EcheSWADisableStunServer",
    enabled_by_default: false,
};
pub const ENABLE_EXTERNAL_KEYBOARDS_IN_DIAGNOSTICS: Feature = Feature {
    name: "EnableExternalKeyboardsInDiagnosticsApp",
    enabled_by_default: false,
};
pub const ENABLE_RFC8925: Feature = Feature {
    name: "EnableRFC8925",
    enabled_by_default: true,
};
pub const ENABLE_TOUCHSCREEN_MAPPING_EXPERIENCE: Feature = Feature {
    name: "EnableTouchscreenMappingExperience",
    enabled_by_default: true,
};
pub const ENABLE_TOUCHPADS_IN_DIAGNOSTICS_APP: Feature = Feature {
    name: "EnableTouchpadsInDiagnosticsApp",
    enabled_by_default: false,
};
pub const ENABLE_TOUCHSCREEN_CALIBRATION: Feature = Feature {
    name: "EnableTouchscreenCalibration",
    enabled_by_default: true,
};
pub const ENABLE_NSS_DB_CLIENT_CERTS_ROLLBACK: Feature = Feature {
    name: "EnableNssDbClientCertsRollback",
    enabled_by_default: false,
};
pub const ENTER_OVERVIEW_FROM_WALLPAPER: Feature = Feature {
    name: "EnterOverviewFromWallpaper",
    enabled_by_default: false,
};
pub const ENTERPRISE_REPORTING_UI: Feature = Feature {
    name: "EnterpriseReportingUI",
    enabled_by_default: false,
};
pub const EPHEMERAL_NETWORK_POLICIES: Feature = Feature {
    name: "kEphemeralNetworkPolicies",
    enabled_by_default: false,
};
pub const E_SIM_EMPTY_ACTIVATION_CODE_SUPPORTED: Feature = Feature {
    name: "ESimEmptyActivationCodeSupported",
    enabled_by_default: false,
};
pub const EXIT_AT_SHUTDOWN_DONE: Feature = Feature {
    name: "ExitAtShutdownDone",
    enabled_by_default: true,
};
pub const EXO_ORDINAL_MOTION: Feature = Feature {
    name: "ExoOrdinalMotion",
    enabled_by_default: false,
};
pub const EXTENDED_UPDATES_OPT_IN_FEATURE: Feature = Feature {
    name: "ExtendedUpdatesOptInFeature",
    enabled_by_default: true,
};
pub const FAST_PAIR: Feature = Feature {
    name: "FastPair",
    enabled_by_default: true,
};
pub const FAST_PAIR_ADVERTISING_FORMAT2025: Feature = Feature {
    name: "FastPairAdvertisingFormat2025",
    enabled_by_default: true,
};
pub const FAST_PAIR_BLE_ROTATION: Feature = Feature {
    name: "FastPairBleRotation",
    enabled_by_default: true,
};
pub const FAST_PAIR_DEBUG_METADATA: Feature = Feature {
    name: "FastPairDebugMetadata",
    enabled_by_default: false,
};
pub const FAST_PAIR_PWA_COMPANION: Feature = Feature {
    name: "FastPairPwaCompanion",
    enabled_by_default: true,
};
pub const FAST_PAIR_SAVED_DEVICES: Feature = Feature {
    name: "FastPairSavedDevices",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT16_DESKS: Feature = Feature {
    name: "FeatureManagement16Desks",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_BOREALIS: Feature = Feature {
    name: "FeatureManagementBorealis",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_CONCH_GEN_AI: Feature = Feature {
    name: "FeatureManagementConchGenAi",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_SHOWOFF: Feature = Feature {
    name: "FeatureManagementShowoff",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_TIME_OF_DAY_SCREEN_SAVER: Feature = Feature {
    name: "FeatureManagementTimeOfDayScreenSaver",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_TIME_OF_DAY_WALLPAPER: Feature = Feature {
    name: "FeatureManagementTimeOfDayWallpaper",
    enabled_by_default: false,
};
pub const FEDERATED_SERVICE: Feature = Feature {
    name: "FederatedService",
    enabled_by_default: true,
};
pub const FEDERATED_LAUNCHER_QUERY_ANALYTICS_VERSION2_TASK: Feature = Feature {
    name: "FederatedLauncherQueryAnalyticsVersion2Task",
    enabled_by_default: false,
};
pub const FILES_LOCAL_IMAGE_SEARCH: Feature = Feature {
    name: "FilesLocalImageSearch",
    enabled_by_default: false,
};
pub const FILES_MATERIALIZED_VIEWS: Feature = Feature {
    name: "FilesMaterializedViews",
    enabled_by_default: false,
};
pub const FILES_TRASH_AUTO_CLEANUP: Feature = Feature {
    name: "FilesTrashAutoCleanup",
    enabled_by_default: false,
};
pub const FJORD_OOBE: Feature = Feature {
    name: "FjordOobe",
    enabled_by_default: true,
};
pub const FJORD_OOBE_FOR_SQUID: Feature = Feature {
    name: "FjordOobeForSquid",
    enabled_by_default: true,
};
pub const FJORD_OOBE_FORCE_ENABLED: Feature = Feature {
    name: "FjordOobeForceEnabled",
    enabled_by_default: false,
};
pub const FJORD_OOBE_IMAGE_SWITCH: Feature = Feature {
    name: "FjordOobeImageSwitch",
    enabled_by_default: true,
};
pub const FLEX_AUTO_ENROLLMENT: Feature = Feature {
    name: "FlexAutoEnrollment",
    enabled_by_default: false,
};
pub const FLOATING_SSO: Feature = Feature {
    name: "FloatingSso",
    enabled_by_default: true,
};
pub const FORCE_ENABLE_SERVER_SIDE_SPEECH_RECOGNITION: Feature = Feature {
    name: "ForceEnableServerSideSpeechRecognition",
    enabled_by_default: false,
};
pub const FORCE_ON_DEVICE_APP_CONTROLS_FOR_ALL_REGIONS: Feature = Feature {
    name: "ForceOnDeviceAppControlsForAllRegions",
    enabled_by_default: false,
};
pub const FOREST_FEATURE: Feature = Feature {
    name: "ForestFeature",
    enabled_by_default: true,
};
pub const BLOCK_FWUPD_CLIENT: Feature = Feature {
    name: "BlockFwupdClient",
    enabled_by_default: false,
};
pub const GLANCEABLES_TIME_MANAGEMENT_CLASSROOM_STUDENT_VIEW: Feature = Feature {
    name: "GlanceablesTimeManagementClassroomStudentView",
    enabled_by_default: true,
};
pub const GLANCEABLES_TIME_MANAGEMENT_TASKS_VIEW: Feature = Feature {
    name: "GlanceablesTimeManagementTasksView",
    enabled_by_default: true,
};
pub const GLANCEABLES_TIME_MANAGEMENT_TASKS_VIEW_ASSIGNED_TASKS: Feature = Feature {
    name: "GlanceablesTimeManagementTasksViewAssignedTasks",
    enabled_by_default: true,
};
pub const GAIA_RECORD_ACCOUNT_CREATION: Feature = Feature {
    name: "GaiaRecordAccountCreation",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_GAME_DASHBOARD_RECORD_GAME: Feature = Feature {
    name: "FeatureManagementGameDashboardRecordGame",
    enabled_by_default: false,
};
pub const GESTURE_PROPERTIES_D_BUS_SERVICE: Feature = Feature {
    name: "GesturePropertiesDBusService",
    enabled_by_default: false,
};
pub const GRADUATION: Feature = Feature {
    name: "Graduation",
    enabled_by_default: true,
};
pub const GRADUATION_USE_EMBEDDED_TRANSFER_ENDPOINT: Feature = Feature {
    name: "GraduationUseEmbeddedTransferEndpoint",
    enabled_by_default: true,
};
pub const GOOGLE_ONE_OFFER_FILES_BANNER: Feature = Feature {
    name: "GoogleOneOfferFilesBanner",
    enabled_by_default: false,
};
pub const GOOGLE_SERVICES_CONNECTIVITY_ROUTINE: Feature = Feature {
    name: "GoogleServicesConnectivityRoutine",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_GROWTH_FRAMEWORK: Feature = Feature {
    name: "FeatureManagementGrowthFramework",
    enabled_by_default: false,
};
pub const GROWTH_FRAMEWORK: Feature = Feature {
    name: "GrowthFramework",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_NUDGE_PARENT_TO_APP_WINDOW: Feature = Feature {
    name: "GrowthCampaignsNudgeParentToAppWindow",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_CR_OS_EVENTS: Feature = Feature {
    name: "GrowthCampaignsCrOSEvents",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_DEMO_MODE_SIGN_IN: Feature = Feature {
    name: "GrowthCampaignsDemoModeSignIn",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT_TAG_TARGETING: Feature = Feature {
    name: "GrowthCampaignsExperimentTagTargeting",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT1: Feature = Feature {
    name: "GrowthCampaignsExperiment1",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT2: Feature = Feature {
    name: "GrowthCampaignsExperiment2",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT3: Feature = Feature {
    name: "GrowthCampaignsExperiment3",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT4: Feature = Feature {
    name: "GrowthCampaignsExperiment4",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT5: Feature = Feature {
    name: "GrowthCampaignsExperiment5",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT6: Feature = Feature {
    name: "GrowthCampaignsExperiment6",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT7: Feature = Feature {
    name: "GrowthCampaignsExperiment7",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT8: Feature = Feature {
    name: "GrowthCampaignsExperiment8",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT9: Feature = Feature {
    name: "GrowthCampaignsExperiment9",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT10: Feature = Feature {
    name: "GrowthCampaignsExperiment10",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT11: Feature = Feature {
    name: "GrowthCampaignsExperiment11",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT12: Feature = Feature {
    name: "GrowthCampaignsExperiment12",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT13: Feature = Feature {
    name: "GrowthCampaignsExperiment13",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT14: Feature = Feature {
    name: "GrowthCampaignsExperiment14",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT15: Feature = Feature {
    name: "GrowthCampaignsExperiment15",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT16: Feature = Feature {
    name: "GrowthCampaignsExperiment16",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT17: Feature = Feature {
    name: "GrowthCampaignsExperiment17",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT18: Feature = Feature {
    name: "GrowthCampaignsExperiment18",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT19: Feature = Feature {
    name: "GrowthCampaignsExperiment19",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT20: Feature = Feature {
    name: "GrowthCampaignsExperiment20",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT_FILE_APP_GAMGEE: Feature = Feature {
    name: "GrowthCampaignsExperimentFileAppGamgee",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_EXPERIMENT_G1_NUDGE: Feature = Feature {
    name: "GrowthCampaignsExperimentG1Nudge",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_IN_CONSUMER_SESSION: Feature = Feature {
    name: "GrowthCampaignsInConsumerSession",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_IN_DEMO_MODE: Feature = Feature {
    name: "GrowthCampaignsInDemoMode",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_SHOW_NUDGE_INSIDE_WINDOW_BOUNDS: Feature = Feature {
    name: "GrowthCampaignsShowNudgeInsideWindowBounds",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_TRIGGER_AT_LOAD_COMPLETE: Feature = Feature {
    name: "GrowthCampaignsTriggerAtLoadComplete",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_TRIGGER_BY_APP_OPEN: Feature = Feature {
    name: "GrowthCampaignsTriggerByAppOpen",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_TRIGGER_BY_BROWSER: Feature = Feature {
    name: "GrowthCampaignsTriggerByBrowser",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_TRIGGER_BY_EVENT: Feature = Feature {
    name: "GrowthCampaignsTriggerByEvent",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_TRIGGER_BY_RECORD_EVENT: Feature = Feature {
    name: "GrowthCampaignsTriggerByRecordEvent",
    enabled_by_default: true,
};
pub const GROWTH_CAMPAIGNS_OBSERVE_TRIGGERING_WIDGET_CHANGE: Feature = Feature {
    name: "GrowthCampaignsObserveTriggeringWidgetChange",
    enabled_by_default: false,
};
pub const GROWTH_INTERNALS: Feature = Feature {
    name: "GrowthInternals",
    enabled_by_default: false,
};
pub const HEALTHD_INTERNALS_TABS: Feature = Feature {
    name: "HealthdInternalsTabs",
    enabled_by_default: true,
};
pub const HELIUM_ARCVM_KIOSK: Feature = Feature {
    name: "HeliumArcvmKiosk",
    enabled_by_default: false,
};
pub const HELIUM_ARCVM_KIOSK_DEV_MODE: Feature = Feature {
    name: "HeliumArcvmKioskDevMode",
    enabled_by_default: false,
};
pub const HIDDEN_NETWORK_WARNING: Feature = Feature {
    name: "HiddenNetworkWarning",
    enabled_by_default: false,
};
pub const HIDE_SHELF_CONTROLS_IN_TABLET_MODE: Feature = Feature {
    name: "HideShelfControlsInTabletMode",
    enabled_by_default: true,
};
pub const HINDI_INSCRIPT_LAYOUT: Feature = Feature {
    name: "HindiInscriptLayout",
    enabled_by_default: false,
};
pub const SANITIZE: Feature = Feature {
    name: "CrosSanitize",
    enabled_by_default: true,
};
pub const SANITIZE_V1: Feature = Feature {
    name: "CrosSanitizeV1",
    enabled_by_default: true,
};
pub const SMB_SERVICE_IS_CREATED_ON_USER_SESSION_START_UP_TASK_COMPLETED: Feature = Feature {
    name: "SmbServiceIsCreatedOnUserSessionStartUpTaskCompleted",
    enabled_by_default: true,
};
pub const SMBPROVIDERD_ON_DEMAND: Feature = Feature {
    name: "SmbproviderdOnDemand",
    enabled_by_default: true,
};
pub const SNOOPING_PROTECTION: Feature = Feature {
    name: "SnoopingProtection",
    enabled_by_default: true,
};
pub const SPLIT_KEYBOARD_REFACTOR: Feature = Feature {
    name: "SplitKeyboardRefactor",
    enabled_by_default: false,
};
pub const IME_DOWNLOADER_EXPERIMENT: Feature = Feature {
    name: "ImeDownloaderExperiment",
    enabled_by_default: false,
};
pub const IME_SERVICE_PROTO: Feature = Feature {
    name: "ImeServiceProto",
    enabled_by_default: false,
};
pub const IME_SYSTEM_EMOJI_PICKER_VARIANT_GROUPING: Feature = Feature {
    name: "SystemEmojiPickerVariantGrouping",
    enabled_by_default: false,
};
pub const IMPROVED_MANAGEMENT_DISCLOSURE: Feature = Feature {
    name: "ImprovedManagementDisclosure",
    enabled_by_default: true,
};
pub const INLINE_LOGIN_VERIFY_ID_TOKEN_GAIA_ID: Feature = Feature {
    name: "InlineLoginVerifyIdTokenGaiaId",
    enabled_by_default: false,
};
pub const INSTANT_HOTSPOT_ON_NEARBY: Feature = Feature {
    name: "InstantHotspotOnNearby",
    enabled_by_default: false,
};
pub const INSTANT_TETHERING: Feature = Feature {
    name: "InstantTethering",
    enabled_by_default: true,
};
pub const ISOLATED_WEB_APP_INLINE_UPDATE: Feature = Feature {
    name: "IsolatedWebAppInlineUpdate",
    enabled_by_default: true,
};
pub const INTERNAL_SERVER_SIDE_SPEECH_RECOGNITION_BY_FINCH: Feature = Feature {
    name: "InternalServerSideSpeechRecognitionByFinch",
    enabled_by_default: false,
};
pub const INTERNAL_SERVER_SIDE_SPEECH_RECOGNITION_USM_MODEL_FINCH: Feature = Feature {
    name: "InternalServerSideSpeechRecognitionUSMModelFinch",
    enabled_by_default: true,
};
pub const IPP_FIRST_SETUP_FOR_USB_PRINTERS: Feature = Feature {
    name: "IppFirstSetupForUsbPrinters",
    enabled_by_default: false,
};
pub const JAPANESE_INPUT_MODE_SWITCH_IN_VK: Feature = Feature {
    name: "JapaneseInputModeSwitchInVK",
    enabled_by_default: true,
};
pub const KEEP_USER_SECURE_DNS_OUT_OF_LOCAL_STATE: Feature = Feature {
    name: "KeepUserSecureDnsOutOfLocalState",
    enabled_by_default: true,
};
pub const KIOSK_APP_LAUNCH_WATCHDOG: Feature = Feature {
    name: "KioskAppLaunchWatchdog",
    enabled_by_default: false,
};
pub const LANGUAGE_PACKS_FONTS: Feature = Feature {
    name: "LanguagePacksFonts",
    enabled_by_default: true,
};
pub const LAUNCHER_NUDGE_SHORT_INTERVAL: Feature = Feature {
    name: "LauncherNudgeShortInterval",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_LOCAL_IMAGE_SEARCH: Feature = Feature {
    name: "FeatureManagementLocalImageSearch",
    enabled_by_default: false,
};
pub const LOBSTER_ALWAYS_SHOW_DISCLAIMER_FOR_TESTING: Feature = Feature {
    name: "LobsterAlwaysShowDisclaimerForTesting",
    enabled_by_default: false,
};
pub const LOBSTER_DOGFOOD: Feature = Feature {
    name: "LobsterDogfood",
    enabled_by_default: false,
};
pub const LOBSTER_DISABLED_BY_INVALID_IME: Feature = Feature {
    name: "LobsterDisabledByInvalidIME",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_LOBSTER: Feature = Feature {
    name: "FeatureManagementLobster",
    enabled_by_default: false,
};
pub const LOCAL_FACTORS_PASSWORD_COMPLEXITY: Feature = Feature {
    name: "LocalFactorsPasswordComplexity",
    enabled_by_default: true,
};
pub const LOCAL_AUTHENTICATION_WITH_PIN: Feature = Feature {
    name: "LocalAuthenticationWithPin",
    enabled_by_default: true,
};
pub const LOGIN_SCREEN_PROXY_CLIENT_CERT_AUTH: Feature = Feature {
    name: "LoginScreenProxyClientCertAuth",
    enabled_by_default: true,
};
pub const MAC_ADDRESS_RANDOMIZATION: Feature = Feature {
    name: "MacAddressRandomization",
    enabled_by_default: false,
};
pub const MANAGED_LOCAL_PIN_AND_PASSWORD: Feature = Feature {
    name: "ManagedLocalPinAndPassword",
    enabled_by_default: true,
};
pub const MEDIA_APP_IMAGE_MANTIS: Feature = Feature {
    name: "MediaAppImageMantis",
    enabled_by_default: false,
};
pub const MEDIA_APP_IMAGE_MANTIS_ERASE: Feature = Feature {
    name: "MediaAppImageMantisErase",
    enabled_by_default: true,
};
pub const MEDIA_APP_IMAGE_MANTIS_EXPAND_BACKGROUND: Feature = Feature {
    name: "MediaAppImageMantisExpandBackground",
    enabled_by_default: true,
};
pub const MEDIA_APP_IMAGE_MANTIS_MAKE_A_STICKER: Feature = Feature {
    name: "MediaAppImageMantisMakeASticker",
    enabled_by_default: true,
};
pub const MEDIA_APP_IMAGE_MANTIS_MODEL: Feature = Feature {
    name: "MediaAppImageMantisModel",
    enabled_by_default: true,
};
pub const MEDIA_APP_IMAGE_MANTIS_REIMAGINE: Feature = Feature {
    name: "MediaAppImageMantisReimagine",
    enabled_by_default: false,
};
pub const MEDIA_APP_IMAGE_MANTIS_REMOVE_BACKGROUND: Feature = Feature {
    name: "MediaAppImageMantisRemoveBackground",
    enabled_by_default: true,
};
pub const MODIFIER_SPLIT: Feature = Feature {
    name: "ModifierSplit",
    enabled_by_default: true,
};
pub const MOUSE_IMPOSTER_CHECK: Feature = Feature {
    name: "MouseImposterCheck",
    enabled_by_default: true,
};
pub const ECHE_SHORTER_SCANNING_DUTY_CYCLE: Feature = Feature {
    name: "EcheShorterScanningDutyCycle",
    enabled_by_default: true,
};
pub const NOTIFICATION_LIMIT: Feature = Feature {
    name: "NotificationLimit",
    enabled_by_default: true,
};
pub const ON_DEVICE_GRAMMAR_CHECK: Feature = Feature {
    name: "OnDeviceGrammarCheck",
    enabled_by_default: true,
};
pub const ON_DEVICE_SPEECH_RECOGNITION: Feature = Feature {
    name: "OnDeviceSpeechRecognition",
    enabled_by_default: false,
};
pub const OS_SYNC_ACCESSIBILITY_SETTINGS_BATCH1: Feature = Feature {
    name: "OsSyncAccessibilitySettingsBatch1",
    enabled_by_default: true,
};
pub const OS_SYNC_ACCESSIBILITY_SETTINGS_BATCH2: Feature = Feature {
    name: "OsSyncAccessibilitySettingsBatch2",
    enabled_by_default: true,
};
pub const OS_SYNC_ACCESSIBILITY_SETTINGS_BATCH3: Feature = Feature {
    name: "OsSyncAccessibilitySettingsBatch3",
    enabled_by_default: true,
};
pub const ONE_DRIVE_UPLOAD_IMMEDIATE_REAUTH: Feature = Feature {
    name: "OneDriveUploadImmediateReauth",
    enabled_by_default: true,
};
pub const OOBE_CHOOBE: Feature = Feature {
    name: "OobeChoobe",
    enabled_by_default: true,
};
pub const OOBE_CROS_EVENTS: Feature = Feature {
    name: "OobeCrosEvents",
    enabled_by_default: true,
};
pub const OOBE_PERSONALIZED_ONBOARDING: Feature = Feature {
    name: "OobePersonalizedOnboarding",
    enabled_by_default: true,
};
pub const OOBE_PRE_CONSENT_METRICS: Feature = Feature {
    name: "OobePreConsentMetrics",
    enabled_by_default: true,
};
pub const OOBE_SKIP_ARC_APPS_ON4_GB_DEVICES: Feature = Feature {
    name: "OobeSkipArcAppsOn4GbDevices",
    enabled_by_default: false,
};
pub const OOBE_SOFTWARE_UPDATE: Feature = Feature {
    name: "OobeSoftwareUpdate",
    enabled_by_default: true,
};
pub const OOBE_TOUCHPAD_SCROLL: Feature = Feature {
    name: "OobeTouchpadScrollDirection",
    enabled_by_default: true,
};
pub const OOBE_DISPLAY_SIZE: Feature = Feature {
    name: "OobeDisplaySize",
    enabled_by_default: true,
};
pub const OOBE_INPUT_METHODS: Feature = Feature {
    name: "OobeInputMethods",
    enabled_by_default: false,
};
pub const OOBE_SPLIT_MODIFIER_KEYBOARD_INFO: Feature = Feature {
    name: "OobeSplitModifierKeyboardInfo",
    enabled_by_default: true,
};
pub const OOBE_PERKS_DISCOVERY: Feature = Feature {
    name: "OobePerksDiscovery",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_OOBE_AI_INTRO: Feature = Feature {
    name: "FeatureManagementOobeAiIntro",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_OOBE_GEMINI_INTRO: Feature = Feature {
    name: "FeatureManagementOobeGeminiIntro",
    enabled_by_default: false,
};
pub const FEATURE_MANAGEMENT_OOBE_SIMON: Feature = Feature {
    name: "FeatureManagementOobeSimon",
    enabled_by_default: false,
};
pub const OOBE_QUICK_START_ON_LOGIN_SCREEN: Feature = Feature {
    name: "OobeQuickStartOnLoginScreen",
    enabled_by_default: false,
};
pub const OOBE_AUTO_ENROLLMENT_CHECK_FORCED: Feature = Feature {
    name: "OobeAutoEnrollmentCheckForced",
    enabled_by_default: true,
};
pub const ORCA_FOR_MANAGED_USERS: Feature = Feature {
    name: "kOrcaForManagedUsers",
    enabled_by_default: true,
};
pub const ORCA_USE_ACCOUNT_CAPABILITIES: Feature = Feature {
    name: "OrcaUseAccountCapabilities",
    enabled_by_default: true,
};
pub const ORCA_SERVICE_PROTO: Feature = Feature {
    name: "OrcaServiceProto",
    enabled_by_default: false,
};
pub const ORCA_RESIZING_SUPPORT: Feature = Feature {
    name: "OrcaResizingSupport",
    enabled_by_default: false,
};
pub const PASSWORD_LOCKOUT_RECOVERY_ROUTING: Feature = Feature {
    name: "PasswordLockoutRecoveryRouting",
    enabled_by_default: true,
};
pub const PER_DESK_SHELF: Feature = Feature {
    name: "PerDeskShelf",
    enabled_by_default: false,
};
pub const PHONE_HUB: Feature = Feature {
    name: "PhoneHub",
    enabled_by_default: true,
};
pub const PHONE_HUB_CALL_NOTIFICATION: Feature = Feature {
    name: "PhoneHubCallNotification",
    enabled_by_default: false,
};
pub const PHONE_HUB_MONOCHROME_NOTIFICATION_ICONS: Feature = Feature {
    name: "PhoneHubMonochromeNotificationIcons",
    enabled_by_default: true,
};
pub const PHONE_HUB_SHORT_QUICK_ACTION_PODS_TITLES: Feature = Feature {
    name: "PhoneHubShortQuickActionPodsTitles",
    enabled_by_default: true,
};
pub const PIP_AUTO_LAYOUT_TOGGLE: Feature = Feature {
    name: "PipAutoLayoutToggle",
    enabled_by_default: true,
};
pub const PREFER_CONSTANT_FRAME_RATE: Feature = Feature {
    name: "PreferConstantFrameRate",
    enabled_by_default: false,
};
pub const PROJECTOR_APP_DEBUG: Feature = Feature {
    name: "ProjectorAppDebug",
    enabled_by_default: false,
};
pub const PROJECTOR_SERVER_SIDE_RECOGNITION_FALLBACK_IMPL: Feature = Feature {
    name: "ProjectorServerSideRecognititionFallbackImpl",
    enabled_by_default: true,
};
pub const PROJECTOR_CUSTOM_THUMBNAIL: Feature = Feature {
    name: "kProjectorCustomThumbnail",
    enabled_by_default: false,
};
pub const PROJECTOR_REDIRECT_TO_PWA: Feature = Feature {
    name: "ProjectorRedirectToPwa",
    enabled_by_default: true,
};
pub const PROJECTOR_V2: Feature = Feature {
    name: "ProjectorV2",
    enabled_by_default: true,
};
pub const PROJECTOR_USE_DVS_PLAYBACK_ENDPOINT: Feature = Feature {
    name: "ProjectorUseDVSPlaybackEndpoint",
    enabled_by_default: true,
};
pub const QUICK_DIM: Feature = Feature {
    name: "QuickDim",
    enabled_by_default: true,
};
pub const QUICK_UNLOCK_FINGERPRINT: Feature = Feature {
    name: "QuickUnlockFingerprint",
    enabled_by_default: false,
};
pub const RECOVERY_FLOW_REORDER: Feature = Feature {
    name: "RecoveryFlowReorder",
    enabled_by_default: true,
};
pub const RELEASE_NOTES_NOTIFICATION_ALL_CHANNELS: Feature = Feature {
    name: "ReleaseNotesNotificationAllChannels",
    enabled_by_default: false,
};
pub const RELEASE_NOTES_NOTIFICATION_ALWAYS_ELIGIBLE: Feature = Feature {
    name: "ReleaseNotesNotificationAlwaysEligible",
    enabled_by_default: false,
};
pub const RESET_SHORTCUT_CUSTOMIZATIONS: Feature = Feature {
    name: "ResetShortcutCustomizations",
    enabled_by_default: false,
};
pub const SCALABLE_SHELF_PODS: Feature = Feature {
    name: "ScalableShelfPods",
    enabled_by_default: false,
};
pub const SCANNER_DOGFOOD: Feature = Feature {
    name: "ScannerDogfood",
    enabled_by_default: false,
};
pub const SCANNER_FEEDBACK_TOAST: Feature = Feature {
    name: "ScannerFeedbackToast",
    enabled_by_default: false,
};
pub const SCANNER_UPDATE: Feature = Feature {
    name: "ScannerUpdate",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_SCANNER: Feature = Feature {
    name: "FeatureManagementScanner",
    enabled_by_default: false,
};
pub const SCHEDULER_CONFIGURATION: Feature = Feature {
    name: "SchedulerConfiguration",
    enabled_by_default: false,
};
pub const SCREEN_LOCKER_DISABLE_PIN_TO_PASSWORD_FALLBACK: Feature = Feature {
    name: "ScreenLockerDisablePinToPasswordFallback",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_SEA_PEN: Feature = Feature {
    name: "FeatureManagementSeaPen",
    enabled_by_default: false,
};
pub const SEA_PEN_TEXT_INPUT: Feature = Feature {
    name: "SeaPenTextInput",
    enabled_by_default: true,
};
pub const SEA_PEN_TEXT_INPUT_TRANSLATION: Feature = Feature {
    name: "SeaPenTextInputTranslation",
    enabled_by_default: true,
};
pub const SEA_PEN_DEMO_MODE: Feature = Feature {
    name: "SeaPenDemoMode",
    enabled_by_default: true,
};
pub const SEA_PEN_QUERY_REWRITE: Feature = Feature {
    name: "SeaPenQueryRewrite",
    enabled_by_default: true,
};
pub const SEA_PEN_USE_EXPT_TEMPLATE: Feature = Feature {
    name: "SeaPenUseExptTemplate",
    enabled_by_default: false,
};
pub const SEAMLESS_REFRESH_RATE_SWITCHING: Feature = Feature {
    name: "SeamlessRefreshRateSwitching",
    enabled_by_default: false,
};
pub const SEPARATE_WEB_APP_SHORTCUT_BADGE_ICON: Feature = Feature {
    name: "SeparateWebAppShortcutBadgeIcon",
    enabled_by_default: false,
};
pub const SESSION_MANAGER_LONG_KILL_TIMEOUT: Feature = Feature {
    name: "SessionManagerLongKillTimeout",
    enabled_by_default: false,
};
pub const SESSION_MANAGER_LIVENESS_CHECK: Feature = Feature {
    name: "SessionManagerLivenessCheck",
    enabled_by_default: true,
};
pub const SHELF_AUTO_HIDE_SEPARATION: Feature = Feature {
    name: "ShelfAutoHideSeparation",
    enabled_by_default: false,
};
pub const SHIMLESS_RMA_OS_UPDATE: Feature = Feature {
    name: "ShimlessRMAOsUpdate",
    enabled_by_default: false,
};
pub const SHIMLESS_RMA3P_DIAGNOSTICS_DEV_MODE: Feature = Feature {
    name: "ShimlessRMA3pDiagnosticsDevMode",
    enabled_by_default: false,
};
pub const SHIMLESS_RMA3P_DIAGNOSTICS_ALLOW_PERMISSION_POLICY: Feature = Feature {
    name: "ShimlessRMA3pDiagnosticsAllowPermissionPolicy",
    enabled_by_default: true,
};
pub const SHIMLESS_RMA_FLEXIBLE_SERIAL_NUMBER_NAME: Feature = Feature {
    name: "ShimlessRMAFlexibleSerialNumberName",
    enabled_by_default: true,
};
pub const SHIMLESS_RMA_HIDE_GOOGLE_SKU: Feature = Feature {
    name: "ShimlessRMAHideGoogleSKU",
    enabled_by_default: true,
};
pub const SHOW_BLUETOOTH_DEBUG_LOG_TOGGLE: Feature = Feature {
    name: "ShowBluetoothDebugLogToggle",
    enabled_by_default: true,
};
pub const SHOW_SHARING_USER_IN_LAUNCHER_CONTINUE_SECTION: Feature = Feature {
    name: "ShowSharingUserInLauncherContinueSection",
    enabled_by_default: true,
};
pub const SUNFISH_FEATURE: Feature = Feature {
    name: "SunfishFeature",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_FEATURE_AWARE_DEVICE_DEMO_MODE: Feature = Feature {
    name: "FeatureManagementFeatureAwareDeviceDemoMode",
    enabled_by_default: false,
};
pub const DEMO_MODE_APP_LANDSCAPE_LOCKED: Feature = Feature {
    name: "DemoModeAppLandscapeLocked",
    enabled_by_default: true,
};
pub const DEMO_SESSION_TO_S_NOTIFICATION: Feature = Feature {
    name: "DemoSessionToSNotification",
    enabled_by_default: true,
};
pub const DEMO_MODE_SECONDARY_GOOGLE_ACCOUNT_SIGNIN_ALLOWED_FALSE: Feature = Feature {
    name: "DemoModeSecondaryGoogleAccountSigninAllowedFalse",
    enabled_by_default: true,
};
pub const SEND_DEVICE_INFO_TO_DEMO_SERVER: Feature = Feature {
    name: "SendDeviceInfoToDemoServer",
    enabled_by_default: true,
};
pub const SHOW_FROZEN_UPDATE_NOTIFICATION: Feature = Feature {
    name: "ShowFrozenUpdateNotification",
    enabled_by_default: true,
};
pub const SYSTEM_NUDGE_MIGRATION: Feature = Feature {
    name: "SystemNudgeMigration",
    enabled_by_default: true,
};
pub const SYSTEM_SHORTCUT_BEHAVIOR: Feature = Feature {
    name: "SystemShortcutBehavior",
    enabled_by_default: false,
};
pub const SYSTEM_TRAY_SHADOW: Feature = Feature {
    name: "SystemTrayShadow",
    enabled_by_default: false,
};
pub const TETHERING_EXPERIMENTAL_FUNCTIONALITY: Feature = Feature {
    name: "TetheringExperimentalFunctionality",
    enabled_by_default: false,
};
pub const TELEMETRY_EXTENSION: Feature = Feature {
    name: "TelemetryExtension",
    enabled_by_default: false,
};
pub const TERMINAL_DEV: Feature = Feature {
    name: "TerminalDev",
    enabled_by_default: false,
};
pub const TILING_WINDOW_RESIZE: Feature = Feature {
    name: "TilingWindowResize",
    enabled_by_default: false,
};
pub const USE_ANDROID_STAGING_SMDS: Feature = Feature {
    name: "UseAndroidStagingSmds",
    enabled_by_default: false,
};
pub const USE_DIRECT_XKB_LAYOUT_FOR_THAI_KEDMANEE_INPUT_METHOD: Feature = Feature {
    name: "UseDirectXkbLayoutForThaiKedmaneeInputMethod",
    enabled_by_default: true,
};
pub const USE_DIRECT_XKB_LAYOUT_FOR_THAI_TIS_INPUT_METHOD: Feature = Feature {
    name: "UseDirectXkbLayoutForThaiTisInputMethod",
    enabled_by_default: true,
};
pub const USE_ANNOTATED_ACCOUNT_ID: Feature = Feature {
    name: "UseAnnotatedAccountId",
    enabled_by_default: false,
};
pub const USE_AUTH_PANEL_IN_SESSION: Feature = Feature {
    name: "UseAuthPanelInSession",
    enabled_by_default: true,
};
pub const AUTH_PANEL_USING_AUTH_HUB: Feature = Feature {
    name: "AuthPanelUsingAuthHub",
    enabled_by_default: false,
};
pub const WEB_AUTH_N_AUTH_DIALOG_MERGE: Feature = Feature {
    name: "WebAuthNAuthDialogMerge",
    enabled_by_default: true,
};
pub const LIVE_CAPTION_USER_MICROPHONE: Feature = Feature {
    name: "LiveCaptionUserMicrophone",
    enabled_by_default: false,
};
pub const USE_STORK_SMDS_SERVER_ADDRESS: Feature = Feature {
    name: "UseStorkSmdsServerAddress",
    enabled_by_default: false,
};
pub const USE_WALLPAPER_STAGING_URL: Feature = Feature {
    name: "UseWallpaperStagingUrl",
    enabled_by_default: false,
};
pub const USER_ACTIVITY_PREDICTION: Feature = Feature {
    name: "UserActivityPrediction",
    enabled_by_default: true,
};
pub const FEATURE_MANAGEMENT_VIDEO_CONFERENCE: Feature = Feature {
    name: "FeatureManagementVideoConference",
    enabled_by_default: false,
};
pub const BIRCH_VIDEO_CONFERENCE_SUGGESTIONS: Feature = Feature {
    name: "BirchVideoConferenceSuggestions",
    enabled_by_default: false,
};
pub const VC_RESIZE_THUMBNAIL: Feature = Feature {
    name: "VcResizeThumbnail",
    enabled_by_default: true,
};
pub const VC_CONTROLS_UI_FAKE_EFFECTS: Feature = Feature {
    name: "VcControlsUiFakeEffects",
    enabled_by_default: false,
};
pub const VC_SEGMENTATION_MODEL: Feature = Feature {
    name: "VCSegmentationModel",
    enabled_by_default: false,
};
pub const VC_RETOUCH_INFERENCE_BACKEND: Feature = Feature {
    name: "VcRetouchInferenceBackend",
    enabled_by_default: false,
};
pub const VC_WEB_API: Feature = Feature {
    name: "VcWebApi",
    enabled_by_default: false,
};
pub const WALLPAPER_FAST_REFRESH: Feature = Feature {
    name: "WallpaperFastRefresh",
    enabled_by_default: false,
};
pub const WELCOME_TOUR_CHROME_VOX_SUPPORTED: Feature = Feature {
    name: "WelcomeTourChromeVoxSupported",
    enabled_by_default: true,
};
pub const WELCOME_TOUR_COUNTERFACTUAL_ARM: Feature = Feature {
    name: "WelcomeTourCounterfactualArm",
    enabled_by_default: false,
};
pub const WELCOME_TOUR_FORCE_USER_ELIGIBILITY: Feature = Feature {
    name: "WelcomeTourForceUserEligibility",
    enabled_by_default: false,
};
pub const WELCOME_TOUR_HOLDBACK_ARM: Feature = Feature {
    name: "WelcomeTourHoldbackArm",
    enabled_by_default: false,
};
pub const WELCOME_TOUR_V3: Feature = Feature {
    name: "WelcomeTourV3",
    enabled_by_default: true,
};
pub const WIFI_CONNECT_MAC_ADDRESS_RANDOMIZATION: Feature = Feature {
    name: "WifiConnectMacAddressRandomization",
    enabled_by_default: false,
};
pub const WIFI_CONCURRENCY: Feature = Feature {
    name: "WifiConcurrency",
    enabled_by_default: false,
};
pub const WIFI_SYNC_ANDROID: Feature = Feature {
    name: "WifiSyncAndroid",
    enabled_by_default: true,
};
pub const WIFI_SYNC_UPLOAD_PROXY_CONFIGS: Feature = Feature {
    name: "WifiSyncUploadProxyConfigs",
    enabled_by_default: false,
};
pub const WIFI_SYNC_APPLY_PROXY_CONFIGS: Feature = Feature {
    name: "WifiSyncApplyProxyConfigs",
    enabled_by_default: false,
};
pub const WINDOW_PREVIEW_ON_SHELF: Feature = Feature {
    name: "WindowPreviewOnShelf",
    enabled_by_default: false,
};
pub const WINDOW_SPLITTING: Feature = Feature {
    name: "WindowSplitting",
    enabled_by_default: false,
};
pub const DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP: Feature = Feature {
    name: "DeviceActiveClient28DayActiveCheckMembership",
    enabled_by_default: false,
};
pub const DEVICE_ACTIVE_CLIENT_CHURN_COHORT_CHECK_MEMBERSHIP: Feature = Feature {
    name: "DeviceActiveClientChurnCohortCheckMembership",
    enabled_by_default: false,
};
pub const DEVICE_ACTIVE_CLIENT_CHURN_OBSERVATION_CHECK_MEMBERSHIP: Feature = Feature {
    name: "DeviceActiveClientChurnObservationCheckMembership",
    enabled_by_default: false,
};
pub const DEVICE_ACTIVE_CLIENT_CHURN_OBSERVATION_NEW_DEVICE_METADATA: Feature = Feature {
    name: "DeviceActiveClientChurnObservationNewDeviceMetadata",
    enabled_by_default: true,
};
pub const DEVICE_OS_MIGRATION: Feature = Feature {
    name: "DeviceOsMigration",
    enabled_by_default: false,
};
pub const DEVICE_WEEKLY_SCHEDULED_SUSPEND_MGS: Feature = Feature {
    name: "DeviceWeeklyScheduledSuspendMgs",
    enabled_by_default: true,
};
pub const FWUPD_DEVELOPER_MODE: Feature = Feature {
    name: "FwupdDeveloperMode",
    enabled_by_default: false,
};
pub const CROSTINI_ADVANCED_ACCESS_CONTROLS: Feature = Feature {
    name: "CrostiniAdvancedAccessControls",
    enabled_by_default: false,
};
pub const CRYPTOHOME_DISTRIBUTED_MODEL: Feature = Feature {
    name: "CryptohomeDistributedModel",
    enabled_by_default: false,
};
pub const CRYPTOHOME_USER_DATA_AUTH: Feature = Feature {
    name: "CryptohomeUserDataAuth",
    enabled_by_default: false,
};
pub const CRYPTOHOME_USER_DATA_AUTH_KILLSWITCH: Feature = Feature {
    name: "CryptohomeUserDataAuthKillswitch",
    enabled_by_default: false,
};
pub const DATA_LEAK_PREVENTION_FILES_RESTRICTION: Feature = Feature {
    name: "DataLeakPreventionFilesRestriction",
    enabled_by_default: true,
};
pub const FILE_TRANSFER_ENTERPRISE_CONNECTOR: Feature = Feature {
    name: "FileTransferEnterpriseConnector",
    enabled_by_default: true,
};
pub const HAPPINESS_TRACKING_SYSTEM: Feature = Feature {
    name: "HappinessTrackingSystem",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_BATTERY_LIFE: Feature = Feature {
    name: "HappinessTrackingSystemBatteryLife",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_PERIPHERALS: Feature = Feature {
    name: "HappinessTrackingSystemPeripherals",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_STABILITY: Feature = Feature {
    name: "HappinessTrackingSystemStability",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_PERFORMANCE: Feature = Feature {
    name: "HappinessTrackingSystemPerformance",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_AUDIO: Feature = Feature {
    name: "HappinessTrackingAudio",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_BLUETOOTH_AUDIO: Feature = Feature {
    name: "HappinessTrackingBluetoothAudio",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_CAMERA_APP: Feature = Feature {
    name: "HappinessTrackingCameraApp",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_GENERAL_CAMERA: Feature = Feature {
    name: "HappinessTrackingGeneralCamera",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_GENERAL_CAMERA_PRIORITIZED: Feature = Feature {
    name: "HappinessTrackingGeneralCameraPrioritized",
    enabled_by_default: false,
};
pub const HAPPINESS_TRACKING_SYSTEM_SLOW_AND_LAGGY_DEEP_DIVE: Feature = Feature {
    name: "HappinessTrackingSystemSlowAndLaggyDeepDive",
    enabled_by_default: false,
};
pub const NEW_FILES_POLICY_UX: Feature = Feature {
    name: "NewFilesPolicyUX",
    enabled_by_default: true,
};
pub const SKY_VAULT: Feature = Feature {
    name: "SkyVault",
    enabled_by_default: true,
};
pub const SKY_VAULT_V2: Feature = Feature {
    name: "SkyVaultV2",
    enabled_by_default: true,
};
pub const SKY_VAULT_V3: Feature = Feature {
    name: "SkyVaultV3",
    enabled_by_default: true,
};
pub const SMART_DIM: Feature = Feature {
    name: "SmartDim",
    enabled_by_default: false,
};
pub const TPM_FIRMWARE_UPDATE: Feature = Feature {
    name: "TPMFirmwareUpdate",
    enabled_by_default: true,
};

// Feature parameters.
pub const BATTERY_SAVER_NOTIFICATION_BEHAVIOR: FeatureParam<BatterySaverNotificationBehavior> =
    FeatureParam {
        feature: BATTERY_SAVER,
        name: "BatterySaverNotificationBehavior",
        default: BatterySaverNotificationBehavior::BSMAutoEnable,
        parse: parse_battery_saver_notification_behavior,
    };
pub const BATTERY_SAVER_ACTIVATION_CHARGE_PERCENT: FeatureParam<f64> = FeatureParam {
    feature: BATTERY_SAVER,
    name: "BatterySaverActivationChargePercent",
    default: 20.0,
    parse: parse_f64,
};
pub const ON_TASK_STATUS_CHECK_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: ON_TASK_STATUS_CHECK,
    name: "OnTaskStatusCheckInterval",
    default: TimeDelta::from_secs(60),
    parse: parse_time_delta,
};
pub const BOCA_INDEFINITE_PERIODIC_JOB_INTERVAL_IN_SECONDS: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: BOCA_CUSTOM_POLLING,
        name: "IndefinitePollingIntervalInSeconds",
        default: TimeDelta::from_secs(0),
        parse: parse_time_delta,
    };
pub const BOCA_IN_SESSION_PERIODIC_JOB_INTERVAL_IN_SECONDS: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: BOCA_CUSTOM_POLLING,
        name: "InSessionPollingIntervalInSeconds",
        default: TimeDelta::from_secs(60),
        parse: parse_time_delta,
    };
pub const BOCA_LOCKED_MODE_COUNTDOWN_DURATION_IN_SECONDS: FeatureParam<TimeDelta> = FeatureParam {
    feature: BOCA_LOCKED_MODE_CUSTOM_COUNTDOWN_DURATION,
    name: "BocaLockedModeCountdownDurationInSeconds",
    default: TimeDelta::from_secs(5),
    parse: parse_time_delta,
};
pub const BOCA_STUDENT_HEARTBEAT_PERIODIC_JOB_INTERVAL_IN_SECONDS: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: BOCA_STUDENT_HEARTBEAT_CUSTOM_INTERVAL,
        name: "StudentHeartbeatPeriodicJobIntervalInSeconds",
        default: TimeDelta::from_secs(30),
        parse: parse_time_delta,
    };
pub const BOCA_SPOTLIGHT_URL_TEMPLATE: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: BOCA_SPOTLIGHT,
    name: "spotlight-url-template",
    default: Cow::Borrowed("https://remotedesktop.google.com/support/session/{sessionCode}"),
    parse: parse_string,
};
pub const BOCA_GEMINI_URL: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: BOCA_GEMINI_INTEGRATION,
    name: "BocaGeminiUrl",
    default: Cow::Borrowed("https://gemini.google.com"),
    parse: parse_string,
};
pub const BOCA_GEMINI_GUIDED_LEARNING_URL: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: BOCA_GEMINI_INTEGRATION,
    name: "BocaGeminiGuidedLearningUrl",
    default: Cow::Borrowed("https://gemini.google.com/classtools"),
    parse: parse_string,
};
pub const BOCA_MAX_NUM_STUDENTS_ALLOWED: FeatureParam<i32> = FeatureParam {
    feature: BOCA_CONFIGURE_MAX_STUDENTS,
    name: "BocaMaxNumStudentsAllowed",
    default: 100,
    parse: parse_i32,
};
pub const BOREALIS_ZINK_GL_DRIVER_PARAM: FeatureParam<BorealisZinkGlDriverParam> = FeatureParam {
    feature: BOREALIS_ZINK_GL_DRIVER,
    name: "BorealisZinkGlDriverParam",
    default: BorealisZinkGlDriverParam::ZinkEnableRecommended,
    parse: parse_borealis_zink_gl_driver_param,
};
pub const FAST_PAIR_DEVICE_LOST_NOTIFICATION_TIMEOUT_MINUTES: FeatureParam<f64> = FeatureParam {
    feature: FAST_PAIR,
    name: "fast-pair-device-lost-notification-timeout-minutes",
    default: 5.0,
    parse: parse_f64,
};
pub const FAST_PAIR_PWA_COMPANION_INSTALL_URI: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: FAST_PAIR_PWA_COMPANION,
    name: "pwa-companion-install-uri",
    default: Cow::Borrowed("https://mypixelbuds.google.com/"),
    parse: parse_string,
};
pub const FAST_PAIR_PWA_COMPANION_APP_ID: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: FAST_PAIR_PWA_COMPANION,
    name: "pwa-companion-app-id",
    default: Cow::Borrowed("ckdjfcfapbgminighllemapmpdlpihia"),
    parse: parse_string,
};
pub const FAST_PAIR_PWA_COMPANION_PLAY_STORE_URI: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: FAST_PAIR_PWA_COMPANION,
    name: "pwa-companion-play-store-uri",
    default: Cow::Borrowed("https://play.google.com/store/apps/details?id=com.google.android.apps.wearables.maestro.companion"),
    parse: parse_string,
};
pub const FAST_PAIR_PWA_COMPANION_DEVICE_IDS: FeatureParam<Cow<'static, str>> = FeatureParam {
    feature: FAST_PAIR_PWA_COMPANION,
    name: "pwa-companion-device-ids",
    default: Cow::Borrowed("08A97F,5A36A5,6EDAF7,9ADB11,A7D7A0,C8E228,D87A3E,F2020E,F58DE7,30346C,7862CE,C193F7,05D40E,02FC97,AB442D,FB19ED,C55C79,2EE57B"),
    parse: parse_string,
};
pub const KIOSK_APP_LAUNCH_WATCHDOG_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: KIOSK_APP_LAUNCH_WATCHDOG,
    name: "Timeout",
    default: TimeDelta::from_secs(60),
    parse: parse_time_delta,
};
pub const KIOSK_APP_LAUNCH_WATCHDOG_MAX_OS_REBOOTS: FeatureParam<i32> = FeatureParam {
    feature: KIOSK_APP_LAUNCH_WATCHDOG,
    name: "MaxOsReboots",
    default: 3,
    parse: parse_i32,
};
pub const LANGUAGE_PACKS_FONTS_LOAD_AFTER_DOWNLOAD_DURING_LOGIN: FeatureParam<bool> =
    FeatureParam {
        feature: LANGUAGE_PACKS_FONTS,
        name: "load_after_download_during_login",
        default: true,
        parse: parse_bool,
    };
pub const MEDIA_APP_IMAGE_MANTIS_MODEL_PARAMS: FeatureParam<MantisModel> = FeatureParam {
    feature: MEDIA_APP_IMAGE_MANTIS_MODEL,
    name: "mantis_model",
    default: MantisModel::V2,
    parse: parse_mantis_model,
};
pub const ECHE_SCANNING_CYCLE_ON_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: ECHE_SHORTER_SCANNING_DUTY_CYCLE,
    name: "EcheScanningCycleOnTime",
    default: TimeDelta::from_secs(30),
    parse: parse_time_delta,
};
pub const ECHE_SCANNING_CYCLE_OFF_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: ECHE_SHORTER_SCANNING_DUTY_CYCLE,
    name: "EcheScanningCycleOffTime",
    default: TimeDelta::from_secs(30),
    parse: parse_time_delta,
};
pub const SYSTEM_SHORTCUT_BEHAVIOR_PARAM: FeatureParam<SystemShortcutBehaviorParam> =
    FeatureParam {
        feature: SYSTEM_SHORTCUT_BEHAVIOR,
        name: "behavior_type",
        default: SystemShortcutBehaviorParam::NormalShortcutBehavior,
        parse: parse_system_shortcut_behavior_param,
    };

// Functions. Each one reads `FeatureList::IsEnabled` in C++.
/// C++ `ash::features::AreDesksTemplatesEnabled()`.
pub fn are_desks_templates_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DESKS_TEMPLATES)
}
/// C++ `ash::features::ForceOnDeviceAppControlsForAllRegions()`.
pub fn force_on_device_app_controls_for_all_regions(features: &FeatureList) -> bool {
    features.is_enabled(&FORCE_ON_DEVICE_APP_CONTROLS_FOR_ALL_REGIONS)
}
/// C++ `ash::features::IsAudioSelectionImprovementEnabled()`.
pub fn is_audio_selection_improvement_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&AUDIO_SELECTION_IMPROVEMENT)
}
/// C++ `ash::features::Is16DesksEnabled()`.
pub fn is16_desks_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT16_DESKS)
}
/// C++ `ash::features::IsOnDeviceAppControlsEnabled()`.
pub fn is_on_device_app_controls_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ON_DEVICE_APP_CONTROLS)
}
/// C++ `ash::features::IsAllowAmbientEQEnabled()`.
pub fn is_allow_ambient_eq_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ALLOW_AMBIENT_EQ)
}
/// C++ `ash::features::IsAmbientEQDefaultOff()`.
pub fn is_ambient_eq_default_off(features: &FeatureList) -> bool {
    features.is_enabled(&AMBIENT_EQ_DEFAULT_OFF)
}
/// C++ `ash::features::IsAmbientModeDevUseProdEnabled()`.
pub fn is_ambient_mode_dev_use_prod_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&AMBIENT_MODE_DEV_USE_PROD_FEATURE)
}
/// C++ `ash::features::IsApplyManagedProxyBypassListVerbatimEnabled()`.
pub fn is_apply_managed_proxy_bypass_list_verbatim_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&APPLY_MANAGED_PROXY_BYPASS_LIST_VERBATIM)
}
/// C++ `ash::features::IsAutoNightLightEnabled()`.
pub fn is_auto_night_light_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&AUTO_NIGHT_LIGHT)
}
/// C++ `ash::features::IsAutoSignOutEnabled()`.
pub fn is_auto_sign_out_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&AUTO_SIGN_OUT)
}
/// C++ `ash::features::IsBabelOrcaAvailable()`.
pub fn is_babel_orca_available(features: &FeatureList) -> bool {
    features.is_enabled(&BABEL_ORCA)
}
/// C++ `ash::features::IsBatterySaverAvailable()`.
pub fn is_battery_saver_available(features: &FeatureList) -> bool {
    features.is_enabled(&BATTERY_SAVER)
}
/// C++ `ash::features::IsBatterySaverAlwaysOn()`.
pub fn is_battery_saver_always_on(features: &FeatureList) -> bool {
    features.is_enabled(&BATTERY_SAVER_ALWAYS_ON)
}
/// C++ `ash::features::IsBluetoothQualityReportEnabled()`.
pub fn is_bluetooth_quality_report_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BLUETOOTH_QUALITY_REPORT)
}
/// C++ `ash::features::IsBocaUberEnabled()`.
pub fn is_boca_uber_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_UBER)
}
/// C++ `ash::features::IsBocaEnabled()`.
pub fn is_boca_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA)
}
/// C++ `ash::features::IsBocaConsumerEnabled()`.
pub fn is_boca_consumer_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_CONSUMER)
}
/// C++ `ash::features::IsBocaCustomPollingEnabled()`.
pub fn is_boca_custom_polling_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_CUSTOM_POLLING)
}
/// C++ `ash::features::IsBocaOnTaskPodEnabled()`.
pub fn is_boca_on_task_pod_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_ON_TASK_POD)
}
/// C++ `ash::features::IsBocaOnTaskUnmuteBrowserTabsOnUnlockEnabled()`.
pub fn is_boca_on_task_unmute_browser_tabs_on_unlock_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_ON_TASK_UNMUTE_BROWSER_TABS_ON_UNLOCK)
}
/// C++ `ash::features::IsBocaLockedModeCustomCountdownDurationEnabled()`.
pub fn is_boca_locked_mode_custom_countdown_duration_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_LOCKED_MODE_CUSTOM_COUNTDOWN_DURATION)
}
/// C++ `ash::features::IsBocaStudentHeartbeatEnabled()`.
pub fn is_boca_student_heartbeat_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_STUDENT_HEARTBEAT)
}
/// C++ `ash::features::IsBocaStudentHeartbeatCustomIntervalEnabled()`.
pub fn is_boca_student_heartbeat_custom_interval_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_STUDENT_HEARTBEAT_CUSTOM_INTERVAL)
}
/// C++ `ash::features::IsBocaSpotlightEnabled()`.
pub fn is_boca_spotlight_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_SPOTLIGHT)
}
/// C++ `ash::features::IsBocaGeminiIntegrationEnabled()`.
pub fn is_boca_gemini_integration_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_GEMINI_INTEGRATION)
}
/// C++ `ash::features::IsBocaNetworkRestrictionEnabled()`.
pub fn is_boca_network_restriction_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_NETWORK_RESTRICTION)
}
/// C++ `ash::features::IsBocaClientTypeForSpeechRecognitionEnabled()`.
pub fn is_boca_client_type_for_speech_recognition_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_CLIENT_TYPE_FOR_SPEECH_RECOGNITION)
}
/// C++ `ash::features::IsBocaAdjustCaptionBubbleOnExpandEnabled()`.
pub fn is_boca_adjust_caption_bubble_on_expand_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_ADJUST_CAPTION_BUBBLE_ON_EXPAND)
}
/// C++ `ash::features::IsBocaKeepSWAOpenOnSessionEndedEnabled()`.
pub fn is_boca_keep_swa_open_on_session_ended_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_KEEP_SWA_OPEN_ON_SESSION_ENDED)
}
/// C++ `ash::features::IsBocaMaterialTypeUiIndicatorEnabled()`.
pub fn is_boca_material_type_ui_indicator_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_MATERIAL_TYPE_UI_INDICATOR)
}
/// C++ `ash::features::IsBocaSequentialSessionLoadEnabled()`.
pub fn is_boca_sequential_session_load_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_SEQUENTIAL_SESSION_LOAD)
}
/// C++ `ash::features::IsBocaLockPauseUpdateEnabled()`.
pub fn is_boca_lock_pause_update_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_LOCK_PAUSE_UPDATE)
}
/// C++ `ash::features::IsBocaNavSettingsDialogEnabled()`.
pub fn is_boca_nav_settings_dialog_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_NAV_SETTINGS_DIALOG)
}
/// C++ `ash::features::IsBocaCaptionToggleEnabled()`.
pub fn is_boca_caption_toggle_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_CAPTION_TOGGLE)
}
/// C++ `ash::features::IsBocaSpotlightRobotRequesterEnabled()`.
pub fn is_boca_spotlight_robot_requester_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_SPOTLIGHT_ROBOT_REQUESTER)
}
/// C++ `ash::features::IsBocaSequentialInsertActivityEnabled()`.
pub fn is_boca_sequential_insert_activity_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_SEQUENTIAL_INSERT_ACTIVITY)
}
/// C++ `ash::features::IsBocaTranslateToggleEnabled()`.
pub fn is_boca_translate_toggle_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_TRANSLATE_TOGGLE)
}
/// C++ `ash::features::IsBocaMigrateSpeechRecognizerClientEnabled()`.
pub fn is_boca_migrate_speech_recognizer_client_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_MIGRATE_SPEECH_RECONGNIZER_CLIENT)
}
/// C++ `ash::features::IsBocaReceiverAppEnabled()`.
pub fn is_boca_receiver_app_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_RECEIVER_APP)
}
/// C++ `ash::features::IsBocaConfigureMaxStudentsEnabled()`.
pub fn is_boca_configure_max_students_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_CONFIGURE_MAX_STUDENTS)
}
/// C++ `ash::features::IsBocaScreenSharingTeacherEnabled()`.
pub fn is_boca_screen_sharing_teacher_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_SCREEN_SHARING_TEACHER)
}
/// C++ `ash::features::IsBocaScreenSharingStudentEnabled()`.
pub fn is_boca_screen_sharing_student_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_SCREEN_SHARING_STUDENT)
}
/// C++ `ash::features::IsBocaUseMojomForTabsAndWindowsEnabled()`.
pub fn is_boca_use_mojom_for_tabs_and_windows_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BOCA_USE_MOJOM_FOR_TABS_AND_WINDOWS)
}
/// C++ `ash::features::IsOnTaskStatusCheckEnabled()`.
pub fn is_on_task_status_check_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ON_TASK_STATUS_CHECK)
}
/// C++ `ash::features::IsCaptureModeOnDeviceOcrEnabled()`.
pub fn is_capture_mode_on_device_ocr_enabled(features: &FeatureList) -> bool {
    (is_scanner_enabled(features) || is_sunfish_feature_enabled(features))
        && features.is_enabled(&CAPTURE_MODE_ON_DEVICE_OCR)
}
/// C++ `ash::features::IsClipboardHistoryPolicyEnabled()`.
pub fn is_clipboard_history_policy_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CLIPBOARD_HISTORY_POLICY)
}
/// C++ `ash::features::IsCloudUploadForMgsEnabled()`.
pub fn is_cloud_upload_for_mgs_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CLOUD_UPLOAD_FOR_MGS)
}
/// C++ `ash::features::IsCoralFeatureEnabled()`.
pub fn is_coral_feature_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CORAL_FEATURE) && features.is_enabled(&CORAL_FEATURE_ALLOWED)
}
/// C++ `ash::features::IsCryptauthAttestationSyncingEnabled()`.
pub fn is_cryptauth_attestation_syncing_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CRYPTAUTH_ATTESTATION_SYNCING)
}
/// C++ `ash::features::IsCopyClientKeysCertsToChapsEnabled()`.
pub fn is_copy_client_keys_certs_to_chaps_enabled(features: &FeatureList) -> bool {
    !is_nss_db_client_certs_rollback_enabled(features)
        && features.is_enabled(&COPY_CLIENT_KEYS_CERTS_TO_CHAPS)
}
/// C++ `ash::features::IsCrosPrivacyHubLocationEnabled()`.
pub fn is_cros_privacy_hub_location_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CROS_PRIVACY_HUB)
}
/// C++ `ash::features::IsCrosSafetyServiceEnabled()`.
pub fn is_cros_safety_service_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CROS_SAFETY_SERVICE) || is_coral_feature_enabled(features)
}
pub fn is_cross_device_feature_suite_allowed(
    features: &FeatureList,
    command_line: &CommandLine,
) -> bool {
    if switches::is_reven_branding(command_line) {
        return false;
    }
    features.is_enabled(&ALLOW_CROSS_DEVICE_FEATURE_SUITE)
}
/// C++ `ash::features::IsCrossFadeBoundsChangeAnimationEnabled()`.
pub fn is_cross_fade_bounds_change_animation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CROSS_FADE_BOUNDS_CHANGE_ANIMATION)
}
/// C++ `ash::features::IsDemoModeAppResetWindowContainerEnable()`.
pub fn is_demo_mode_app_reset_window_container_enable(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_MODE_APP_RESET_WINDOW_CONTAINER)
}
/// C++ `ash::features::IsDemoModeSignInEnabled()`.
pub fn is_demo_mode_sign_in_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_MODE_SIGN_IN)
}
/// C++ `ash::features::IsDemoModeWallpaperUpdateEnabled()`.
pub fn is_demo_mode_wallpaper_update_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_MODE_WALLPAPER_UPDATE)
}
/// C++ `ash::features::IsDemoModeSignInFileCleanupEnabled()`.
pub fn is_demo_mode_sign_in_file_cleanup_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_MODE_SIGN_IN_FILE_CLEANUP)
}
/// C++ `ash::features::IsDeprecateQuickOfficeEnabled()`.
pub fn is_deprecate_quick_office_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEPRECATE_QUICK_OFFICE)
}
/// C++ `ash::features::IsDeskTemplateSyncEnabled()`.
pub fn is_desk_template_sync_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DESK_TEMPLATE_SYNC)
}
/// C++ `ash::features::IsDeviceOsMigrationEnabled()`.
pub fn is_device_os_migration_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEVICE_OS_MIGRATION)
}
/// C++ `ash::features::IsDoNotDisturbShortcutEnabled()`.
pub fn is_do_not_disturb_shortcut_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DO_NOT_DISTURB_SHORTCUT)
}
/// `base::GetFieldTrialParamByFeatureAsInt()`: the `queue_size` parameter of
/// the bulk pinning experiment, or 5.
pub fn get_drive_fs_bulk_pinning_queue_size(features: &FeatureList) -> i32 {
    FeatureParam {
        feature: DRIVE_FS_BULK_PINNING_EXPERIMENT,
        name: "queue_size",
        default: 5,
        parse: parse_i32,
    }
    .get(features)
}
/// C++ `ash::features::IsEapGtcWifiAuthenticationEnabled()`.
pub fn is_eap_gtc_wifi_authentication_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&EAP_GTC_WIFI_AUTHENTICATION)
}
/// C++ `ash::features::IsDemoModeAppLandscapeLockedEnabled()`.
pub fn is_demo_mode_app_landscape_locked_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_MODE_APP_LANDSCAPE_LOCKED)
}
/// C++ `ash::features::IsDemoSessionToSNotificationEnabled()`.
pub fn is_demo_session_to_s_notification_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_SESSION_TO_S_NOTIFICATION)
}
/// C++ `ash::features::IsDemoModeSecondaryGoogleAccountSigninAllowedFalse()`.
pub fn is_demo_mode_secondary_google_account_signin_allowed_false(features: &FeatureList) -> bool {
    features.is_enabled(&DEMO_MODE_SECONDARY_GOOGLE_ACCOUNT_SIGNIN_ALLOWED_FALSE)
}
/// C++ `ash::features::IsSendDeviceInfoToDemoServerEnabled()`.
pub fn is_send_device_info_to_demo_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SEND_DEVICE_INFO_TO_DEMO_SERVER)
}
/// C++ `ash::features::IsEcheSWADebugModeEnabled()`.
pub fn is_eche_swa_debug_mode_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ECHE_SWA_DEBUG_MODE)
}
/// C++ `ash::features::IsEcheSWAMeasureLatencyEnabled()`.
pub fn is_eche_swa_measure_latency_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ECHE_SWA_MEASURE_LATENCY)
}
/// C++ `ash::features::IsESimEmptyActivationCodeSupportEnabled()`.
pub fn is_e_sim_empty_activation_code_support_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&E_SIM_EMPTY_ACTIVATION_CODE_SUPPORTED)
}
/// C++ `ash::features::IsExtendedUpdatesOptInFeatureEnabled()`.
pub fn is_extended_updates_opt_in_feature_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&EXTENDED_UPDATES_OPT_IN_FEATURE)
}
/// C++ `ash::features::IsExternalKeyboardInDiagnosticsAppEnabled()`.
pub fn is_external_keyboard_in_diagnostics_app_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_EXTERNAL_KEYBOARDS_IN_DIAGNOSTICS)
}
/// C++ `ash::features::IsFastPairEnabled()`.
pub fn is_fast_pair_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FAST_PAIR)
}
/// C++ `ash::features::IsFastPairAdvertisingFormat2025Enabled()`.
pub fn is_fast_pair_advertising_format2025_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FAST_PAIR_ADVERTISING_FORMAT2025)
}
/// C++ `ash::features::IsFastPairBleRotationEnabled()`.
pub fn is_fast_pair_ble_rotation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FAST_PAIR_BLE_ROTATION)
}
/// C++ `ash::features::IsFastPairDebugMetadataEnabled()`.
pub fn is_fast_pair_debug_metadata_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FAST_PAIR_DEBUG_METADATA)
}
/// C++ `ash::features::IsFastPairPwaCompanionEnabled()`.
pub fn is_fast_pair_pwa_companion_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FAST_PAIR_PWA_COMPANION)
}
/// C++ `ash::features::IsFastPairSavedDevicesEnabled()`.
pub fn is_fast_pair_saved_devices_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FAST_PAIR_SAVED_DEVICES)
}
/// C++ `ash::features::IsFilesLocalImageSearchEnabled()`.
pub fn is_files_local_image_search_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FILES_LOCAL_IMAGE_SEARCH)
}
/// C++ `ash::features::IsFjordOobeEnabled()`.
pub fn is_fjord_oobe_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FJORD_OOBE)
}
/// C++ `ash::features::IsFjordOobeForSquidEnabled()`.
pub fn is_fjord_oobe_for_squid_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FJORD_OOBE_FOR_SQUID)
}
/// C++ `ash::features::IsFjordOobeForceEnabled()`.
pub fn is_fjord_oobe_force_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FJORD_OOBE_FORCE_ENABLED)
}
/// C++ `ash::features::IsFjordOobeImageSwitchEnabled()`.
pub fn is_fjord_oobe_image_switch_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FJORD_OOBE_IMAGE_SWITCH)
}
/// C++ `ash::features::IsFlexAutoEnrollmentEnabled()`.
pub fn is_flex_auto_enrollment_enabled(features: &FeatureList, command_line: &CommandLine) -> bool {
    switches::is_reven_branding(command_line) && features.is_enabled(&FLEX_AUTO_ENROLLMENT)
}
/// C++ `ash::features::IsFloatingSsoAllowed()`.
pub fn is_floating_sso_allowed(features: &FeatureList) -> bool {
    features.is_enabled(&FLOATING_SSO)
}
pub fn should_force_enable_server_side_speech_recognition(features: &FeatureList) -> bool {
    GOOGLE_CHROME_BRANDING && features.is_enabled(&FORCE_ENABLE_SERVER_SIDE_SPEECH_RECOGNITION)
}
/// C++ `ash::features::IsBlockFwupdClientEnabled()`.
pub fn is_block_fwupd_client_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BLOCK_FWUPD_CLIENT)
}
/// C++ `ash::features::IsGaiaRecordAccountCreationEnabled()`.
pub fn is_gaia_record_account_creation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GAIA_RECORD_ACCOUNT_CREATION)
}
/// C++ `ash::features::IsGraduationEnabled()`.
pub fn is_graduation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GRADUATION)
}
/// C++ `ash::features::IsGraduationUseEmbeddedTransferEndpointEnabled()`.
pub fn is_graduation_use_embedded_transfer_endpoint_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GRADUATION_USE_EMBEDDED_TRANSFER_ENDPOINT)
}
/// C++ `ash::features::IsFeatureManagementGrowthFrameworkEnabled()`.
pub fn is_feature_management_growth_framework_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_GROWTH_FRAMEWORK)
}
/// C++ `ash::features::IsGrowthFrameworkEnabled()`.
pub fn is_growth_framework_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_FRAMEWORK)
}
/// C++ `ash::features::IsGrowthCampaignsNudgeParentToAppWindow()`.
pub fn is_growth_campaigns_nudge_parent_to_app_window(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_NUDGE_PARENT_TO_APP_WINDOW)
}
/// C++ `ash::features::IsGrowthCampaignsCrOSEventsEnabled()`.
pub fn is_growth_campaigns_cr_os_events_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_CR_OS_EVENTS)
}
/// C++ `ash::features::IsGrowthCampaignsDemoModeSignInEnabled()`.
pub fn is_growth_campaigns_demo_mode_sign_in_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_DEMO_MODE_SIGN_IN)
}
/// C++ `ash::features::IsGrowthCampaignsExperimentTagTargetingEnabled()`.
pub fn is_growth_campaigns_experiment_tag_targeting_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_EXPERIMENT_TAG_TARGETING)
}
/// C++ `ash::features::IsGrowthCampaignsInConsumerSessionEnabled()`.
pub fn is_growth_campaigns_in_consumer_session_enabled(features: &FeatureList) -> bool {
    is_growth_framework_enabled(features)
        && features.is_enabled(&GROWTH_CAMPAIGNS_IN_CONSUMER_SESSION)
}
/// C++ `ash::features::IsGrowthCampaignsInDemoModeEnabled()`.
pub fn is_growth_campaigns_in_demo_mode_enabled(features: &FeatureList) -> bool {
    is_growth_framework_enabled(features) && features.is_enabled(&GROWTH_CAMPAIGNS_IN_DEMO_MODE)
}
/// C++ `ash::features::IsGrowthCampaignsShowNudgeInsideWindowBoundsEnabled()`.
pub fn is_growth_campaigns_show_nudge_inside_window_bounds_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_SHOW_NUDGE_INSIDE_WINDOW_BOUNDS)
}
/// C++ `ash::features::IsGrowthCampaignsTriggerAtLoadComplete()`.
pub fn is_growth_campaigns_trigger_at_load_complete(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_TRIGGER_AT_LOAD_COMPLETE)
}
/// C++ `ash::features::IsGrowthCampaignsTriggerByAppOpenEnabled()`.
pub fn is_growth_campaigns_trigger_by_app_open_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_TRIGGER_BY_APP_OPEN)
}
/// C++ `ash::features::IsGrowthCampaignsTriggerByBrowserEnabled()`.
pub fn is_growth_campaigns_trigger_by_browser_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_TRIGGER_BY_BROWSER)
}
/// C++ `ash::features::IsGrowthCampaignsTriggerByEventEnabled()`.
pub fn is_growth_campaigns_trigger_by_event_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_TRIGGER_BY_EVENT)
}
/// C++ `ash::features::IsGrowthCampaignsTriggerByRecordEventEnabled()`.
pub fn is_growth_campaigns_trigger_by_record_event_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_TRIGGER_BY_RECORD_EVENT)
}
/// C++ `ash::features::IsGrowthCampaignsObserveTriggeringWidgetChangeEnabled()`.
pub fn is_growth_campaigns_observe_triggering_widget_change_enabled(
    features: &FeatureList,
) -> bool {
    features.is_enabled(&GROWTH_CAMPAIGNS_OBSERVE_TRIGGERING_WIDGET_CHANGE)
}
/// C++ `ash::features::IsGrowthInternalsEnabled()`.
pub fn is_growth_internals_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GROWTH_INTERNALS)
}
/// C++ `ash::features::IsGlanceablesTimeManagementClassroomStudentViewEnabled()`.
pub fn is_glanceables_time_management_classroom_student_view_enabled(
    features: &FeatureList,
) -> bool {
    features.is_enabled(&GLANCEABLES_TIME_MANAGEMENT_CLASSROOM_STUDENT_VIEW)
}
/// C++ `ash::features::IsGlanceablesTimeManagementTasksViewEnabled()`.
pub fn is_glanceables_time_management_tasks_view_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&GLANCEABLES_TIME_MANAGEMENT_TASKS_VIEW)
}
/// C++ `ash::features::IsGlanceablesTimeManagementTasksViewAssignedTasksEnabled()`.
pub fn is_glanceables_time_management_tasks_view_assigned_tasks_enabled(
    features: &FeatureList,
) -> bool {
    features.is_enabled(&GLANCEABLES_TIME_MANAGEMENT_TASKS_VIEW_ASSIGNED_TASKS)
}
/// C++ `ash::features::AreAnyGlanceablesTimeManagementViewsEnabled()`.
pub fn are_any_glanceables_time_management_views_enabled(features: &FeatureList) -> bool {
    is_glanceables_time_management_classroom_student_view_enabled(features)
        || is_glanceables_time_management_tasks_view_enabled(features)
}
/// C++ `ash::features::AreHealthdInternalsTabsEnabled()`.
pub fn are_healthd_internals_tabs_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&HEALTHD_INTERNALS_TABS)
}
/// C++ `ash::features::IsHeliumArcvmKioskEnabled()`.
pub fn is_helium_arcvm_kiosk_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&HELIUM_ARCVM_KIOSK)
}
/// C++ `ash::features::IsHeliumArcvmKioskDevModeEnabled()`.
pub fn is_helium_arcvm_kiosk_dev_mode_enabled(features: &FeatureList) -> bool {
    is_helium_arcvm_kiosk_enabled(features) && features.is_enabled(&HELIUM_ARCVM_KIOSK_DEV_MODE)
}
/// C++ `ash::features::IsHideShelfControlsInTabletModeEnabled()`.
pub fn is_hide_shelf_controls_in_tablet_mode_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&HIDE_SHELF_CONTROLS_IN_TABLET_MODE)
}
/// C++ `ash::features::IsSnoopingProtectionEnabled()`.
pub fn is_snooping_protection_enabled(features: &FeatureList, command_line: &CommandLine) -> bool {
    features.is_enabled(&SNOOPING_PROTECTION) && switches::has_hps(command_line)
}
pub fn is_internal_server_side_speech_recognition_enabled() -> bool {
    GOOGLE_CHROME_BRANDING
}
pub fn is_internal_server_side_speech_recognition_enabled_by_finch(features: &FeatureList) -> bool {
    GOOGLE_CHROME_BRANDING
        && (features.is_enabled(&INTERNAL_SERVER_SIDE_SPEECH_RECOGNITION_BY_FINCH)
            || features.is_enabled(&INTERNAL_SERVER_SIDE_SPEECH_RECOGNITION_USM_MODEL_FINCH))
}
/// C++ `ash::features::IsKioskAppLaunchWatchdogEnabled()`.
pub fn is_kiosk_app_launch_watchdog_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&KIOSK_APP_LAUNCH_WATCHDOG)
}
/// C++ `ash::features::IsLobsterEnabled()`.
pub fn is_lobster_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LOBSTER_DOGFOOD) || features.is_enabled(&FEATURE_MANAGEMENT_LOBSTER)
}
/// C++ `ash::features::IsLobsterDisabledByInvalidIME()`.
pub fn is_lobster_disabled_by_invalid_ime(features: &FeatureList) -> bool {
    features.is_enabled(&LOBSTER_DISABLED_BY_INVALID_IME)
}
/// C++ `ash::features::IsLobsterAlwaysShowDisclaimerForTesting()`.
pub fn is_lobster_always_show_disclaimer_for_testing(features: &FeatureList) -> bool {
    features.is_enabled(&LOBSTER_ALWAYS_SHOW_DISCLAIMER_FOR_TESTING)
}
/// C++ `ash::features::IsLoginScreenProxyClientCertAuthEnabled()`.
pub fn is_login_screen_proxy_client_cert_auth_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LOGIN_SCREEN_PROXY_CLIENT_CERT_AUTH)
}
/// C++ `ash::features::IsProductivityLauncherImageSearchEnabled()`.
pub fn is_productivity_launcher_image_search_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_LOCAL_IMAGE_SEARCH)
}
/// C++ `ash::features::IsMacAddressRandomizationEnabled()`.
pub fn is_mac_address_randomization_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MAC_ADDRESS_RANDOMIZATION)
}
/// C++ `ash::features::IsEcheShorterScanningDutyCycleEnabled()`.
pub fn is_eche_shorter_scanning_duty_cycle_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ECHE_SHORTER_SCANNING_DUTY_CYCLE)
}
/// C++ `ash::features::AreEphemeralNetworkPoliciesEnabled()`.
pub fn are_ephemeral_network_policies_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&EPHEMERAL_NETWORK_POLICIES)
}
/// C++ `ash::features::IsNotificationLimitEnabled()`.
pub fn is_notification_limit_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&NOTIFICATION_LIMIT)
}
/// C++ `ash::features::IsNssDbClientCertsRollbackEnabled()`.
pub fn is_nss_db_client_certs_rollback_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_NSS_DB_CLIENT_CERTS_ROLLBACK)
}
/// C++ `ash::features::IsModifierSplitEnabled()`.
pub fn is_modifier_split_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MODIFIER_SPLIT)
}
/// C++ `ash::features::IsMouseImposterCheckEnabled()`.
pub fn is_mouse_imposter_check_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MOUSE_IMPOSTER_CHECK)
}
/// C++ `ash::features::IsSplitKeyboardRefactorEnabled()`.
pub fn is_split_keyboard_refactor_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SPLIT_KEYBOARD_REFACTOR) && is_modifier_split_enabled(features)
}
/// C++ `ash::features::IsOobeAiIntroEnabled()`.
pub fn is_oobe_ai_intro_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_OOBE_AI_INTRO)
}
/// C++ `ash::features::IsBootAnimationEnabled()`.
pub fn is_boot_animation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_OOBE_SIMON)
}
/// C++ `ash::features::IsOobeChoobeEnabled()`.
pub fn is_oobe_choobe_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_CHOOBE)
}
/// C++ `ash::features::IsOobeCrosEventsEnabled()`.
pub fn is_oobe_cros_events_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_CROS_EVENTS)
}
/// C++ `ash::features::IsOobePersonalizedOnboardingEnabled()`.
pub fn is_oobe_personalized_onboarding_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_PERSONALIZED_ONBOARDING)
}
/// C++ `ash::features::IsOobePreConsentMetricsEnabled()`.
pub fn is_oobe_pre_consent_metrics_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_PRE_CONSENT_METRICS)
}
/// C++ `ash::features::IsOobeSkipArcAppsOn4GbDevicesEnabled()`.
pub fn is_oobe_skip_arc_apps_on4_gb_devices_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_SKIP_ARC_APPS_ON4_GB_DEVICES)
}
/// C++ `ash::features::IsOobeSoftwareUpdateEnabled()`.
pub fn is_oobe_software_update_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_SOFTWARE_UPDATE)
}
/// C++ `ash::features::IsOobePerksDiscoveryEnabled()`.
pub fn is_oobe_perks_discovery_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_PERKS_DISCOVERY)
}
/// C++ `ash::features::IsOobeQuickStartOnLoginScreenEnabled()`.
pub fn is_oobe_quick_start_on_login_screen_enabled(
    features: &FeatureList,
    command_line: &CommandLine,
) -> bool {
    is_cross_device_feature_suite_allowed(features, command_line)
        && features.is_enabled(&OOBE_QUICK_START_ON_LOGIN_SCREEN)
}
/// C++ `ash::features::IsOobeTouchpadScrollEnabled()`.
pub fn is_oobe_touchpad_scroll_enabled(features: &FeatureList) -> bool {
    is_oobe_choobe_enabled(features) && features.is_enabled(&OOBE_TOUCHPAD_SCROLL)
}
/// C++ `ash::features::IsOobeDisplaySizeEnabled()`.
pub fn is_oobe_display_size_enabled(features: &FeatureList) -> bool {
    is_oobe_choobe_enabled(features) && features.is_enabled(&OOBE_DISPLAY_SIZE)
}
/// C++ `ash::features::IsOobeInputMethodsEnabled()`.
pub fn is_oobe_input_methods_enabled(features: &FeatureList) -> bool {
    is_oobe_choobe_enabled(features) && features.is_enabled(&OOBE_INPUT_METHODS)
}
/// C++ `ash::features::IsOobeAutoEnrollmentCheckForcedEnabled()`.
pub fn is_oobe_auto_enrollment_check_forced_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_AUTO_ENROLLMENT_CHECK_FORCED)
}
/// C++ `ash::features::IsOobeSplitModifierKeyboardInfoEnabled()`.
pub fn is_oobe_split_modifier_keyboard_info_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&OOBE_SPLIT_MODIFIER_KEYBOARD_INFO)
}
/// C++ `ash::features::IsPasswordLockoutRecoveryRoutingEnabled()`.
pub fn is_password_lockout_recovery_routing_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PASSWORD_LOCKOUT_RECOVERY_ROUTING)
}
/// C++ `ash::features::IsPerDeskShelfEnabled()`.
pub fn is_per_desk_shelf_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PER_DESK_SHELF)
}
/// C++ `ash::features::IsPipAutoLayoutToggleEnabled()`.
pub fn is_pip_auto_layout_toggle_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PIP_AUTO_LAYOUT_TOGGLE)
}
/// C++ `ash::features::IsPhoneHubMonochromeNotificationIconsEnabled()`.
pub fn is_phone_hub_monochrome_notification_icons_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PHONE_HUB_MONOCHROME_NOTIFICATION_ICONS)
}
/// C++ `ash::features::IsPhoneHubEnabled()`.
pub fn is_phone_hub_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PHONE_HUB)
}
/// C++ `ash::features::IsPhoneHubCallNotificationEnabled()`.
pub fn is_phone_hub_call_notification_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PHONE_HUB_CALL_NOTIFICATION)
}
/// C++ `ash::features::IsPhoneHubShortQuickActionPodsTitlesEnabled()`.
pub fn is_phone_hub_short_quick_action_pods_titles_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PHONE_HUB_SHORT_QUICK_ACTION_PODS_TITLES)
}
/// C++ `ash::features::IsProjectorAppDebugMode()`.
pub fn is_projector_app_debug_mode(features: &FeatureList) -> bool {
    features.is_enabled(&PROJECTOR_APP_DEBUG)
}
/// C++ `ash::features::IsProjectorCustomThumbnailEnabled()`.
pub fn is_projector_custom_thumbnail_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PROJECTOR_CUSTOM_THUMBNAIL)
}
/// C++ `ash::features::IsProjectorServerSideRecognitionFallbackImplEnabled()`.
pub fn is_projector_server_side_recognition_fallback_impl_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PROJECTOR_SERVER_SIDE_RECOGNITION_FALLBACK_IMPL)
}
/// C++ `ash::features::IsProjectorRedirectToPwaEnabled()`.
pub fn is_projector_redirect_to_pwa_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PROJECTOR_REDIRECT_TO_PWA)
}
/// C++ `ash::features::IsProjectorV2Enabled()`.
pub fn is_projector_v2_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PROJECTOR_V2)
}
/// C++ `ash::features::IsProjectorUseDVSPlaybackEndpointEnabled()`.
pub fn is_projector_use_dvs_playback_endpoint_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PROJECTOR_USE_DVS_PLAYBACK_ENDPOINT)
}
/// C++ `ash::features::IsQuickDimEnabled()`.
pub fn is_quick_dim_enabled(features: &FeatureList, command_line: &CommandLine) -> bool {
    features.is_enabled(&QUICK_DIM) && switches::has_hps(command_line)
}
/// C++ `ash::features::IsRecoveryFlowReorderEnabled()`.
pub fn is_recovery_flow_reorder_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&RECOVERY_FLOW_REORDER)
}
/// C++ `ash::features::IsResetShortcutCustomizationsEnabled()`.
pub fn is_reset_shortcut_customizations_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&RESET_SHORTCUT_CUSTOMIZATIONS)
}
/// C++ `ash::features::IsScalableShelfPodsEnabled()`.
pub fn is_scalable_shelf_pods_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SCALABLE_SHELF_PODS)
}
/// C++ `ash::features::IsScannerEnabled()`.
pub fn is_scanner_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SCANNER_UPDATE) || features.is_enabled(&SCANNER_DOGFOOD)
}
/// C++ `ash::features::IsScannerFeedbackToastEnabled()`.
pub fn is_scanner_feedback_toast_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SCANNER_FEEDBACK_TOAST)
}
/// C++ `ash::features::IsSeaPenDemoModeEnabled()`.
pub fn is_sea_pen_demo_mode_enabled(features: &FeatureList) -> bool {
    is_sea_pen_enabled(features) && features.is_enabled(&SEA_PEN_DEMO_MODE)
}
/// C++ `ash::features::IsSeaPenQueryRewriteEnabled()`.
pub fn is_sea_pen_query_rewrite_enabled(features: &FeatureList) -> bool {
    is_sea_pen_text_input_enabled(features) && features.is_enabled(&SEA_PEN_QUERY_REWRITE)
}
/// C++ `ash::features::IsSeaPenEnabled()`.
pub fn is_sea_pen_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_SEA_PEN)
}
/// C++ `ash::features::IsSeaPenTextInputEnabled()`.
pub fn is_sea_pen_text_input_enabled(features: &FeatureList) -> bool {
    is_sea_pen_enabled(features) && features.is_enabled(&SEA_PEN_TEXT_INPUT)
}
/// C++ `ash::features::IsSeaPenTextInputTranslationEnabled()`.
pub fn is_sea_pen_text_input_translation_enabled(features: &FeatureList) -> bool {
    is_sea_pen_text_input_enabled(features) && features.is_enabled(&SEA_PEN_TEXT_INPUT_TRANSLATION)
}
/// C++ `ash::features::IsSeaPenUseExptTemplateEnabled()`.
pub fn is_sea_pen_use_expt_template_enabled(features: &FeatureList) -> bool {
    is_sea_pen_enabled(features) && features.is_enabled(&SEA_PEN_USE_EXPT_TEMPLATE)
}
/// C++ `ash::features::IsSeparateWebAppShortcutBadgeIconEnabled()`.
pub fn is_separate_web_app_shortcut_badge_icon_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SEPARATE_WEB_APP_SHORTCUT_BADGE_ICON)
}
/// C++ `ash::features::IsShimlessRMAOsUpdateEnabled()`.
pub fn is_shimless_rma_os_update_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SHIMLESS_RMA_OS_UPDATE)
}
/// C++ `ash::features::IsShimlessRMA3pDiagnosticsDevModeEnabled()`.
pub fn is_shimless_rma3p_diagnostics_dev_mode_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SHIMLESS_RMA3P_DIAGNOSTICS_DEV_MODE)
}
/// C++ `ash::features::IsShimlessRMA3pDiagnosticsAllowPermissionPolicyEnabled()`.
pub fn is_shimless_rma3p_diagnostics_allow_permission_policy_enabled(
    features: &FeatureList,
) -> bool {
    features.is_enabled(&SHIMLESS_RMA3P_DIAGNOSTICS_ALLOW_PERMISSION_POLICY)
}
/// C++ `ash::features::IsShimlessRMAFlexibleSerialNumberNameEnabled()`.
pub fn is_shimless_rma_flexible_serial_number_name_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SHIMLESS_RMA_FLEXIBLE_SERIAL_NUMBER_NAME)
}
/// C++ `ash::features::IsShimlessRMAHideGoogleSKUEnabled()`.
pub fn is_shimless_rma_hide_google_sku_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SHIMLESS_RMA_HIDE_GOOGLE_SKU)
}
/// C++ `ash::features::IsShowSharingUserInLauncherContinueSectionEnabled()`.
pub fn is_show_sharing_user_in_launcher_continue_section_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SHOW_SHARING_USER_IN_LAUNCHER_CONTINUE_SECTION)
}
/// C++ `ash::features::IsSunfishFeatureEnabled()`.
pub fn is_sunfish_feature_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SUNFISH_FEATURE)
}
/// C++ `ash::features::IsSystemNudgeMigrationEnabled()`.
pub fn is_system_nudge_migration_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SYSTEM_NUDGE_MIGRATION)
}
/// C++ `ash::features::IsSystemTrayShadowEnabled()`.
pub fn is_system_tray_shadow_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SYSTEM_TRAY_SHADOW)
}
/// C++ `ash::features::IsTetheringExperimentalFunctionalityEnabled()`.
pub fn is_tethering_experimental_functionality_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&TETHERING_EXPERIMENTAL_FUNCTIONALITY)
}
/// C++ `ash::features::IsTilingWindowResizeEnabled()`.
pub fn is_tiling_window_resize_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&TILING_WINDOW_RESIZE)
}
/// C++ `ash::features::IsTimeOfDayScreenSaverEnabled()`.
pub fn is_time_of_day_screen_saver_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_TIME_OF_DAY_SCREEN_SAVER)
        && is_time_of_day_wallpaper_enabled(features)
}
/// C++ `ash::features::IsTimeOfDayWallpaperEnabled()`.
pub fn is_time_of_day_wallpaper_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_TIME_OF_DAY_WALLPAPER)
}
/// C++ `ash::features::IsTouchscreenMappingExperienceEnabled()`.
pub fn is_touchscreen_mapping_experience_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_TOUCHSCREEN_MAPPING_EXPERIENCE)
}
/// C++ `ash::features::IsTouchpadInDiagnosticsAppEnabled()`.
pub fn is_touchpad_in_diagnostics_app_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_TOUCHPADS_IN_DIAGNOSTICS_APP)
}
/// C++ `ash::features::IsTouchscreenCalibrationEnabled()`.
pub fn is_touchscreen_calibration_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_TOUCHSCREEN_CALIBRATION)
}
/// C++ `ash::features::ShouldUseAndroidStagingSmds()`.
pub fn should_use_android_staging_smds(features: &FeatureList) -> bool {
    features.is_enabled(&USE_ANDROID_STAGING_SMDS)
}
/// C++ `ash::features::ShouldUseStorkSmds()`.
pub fn should_use_stork_smds(features: &FeatureList) -> bool {
    features.is_enabled(&USE_STORK_SMDS_SERVER_ADDRESS)
}
/// C++ `ash::features::IsLiveCaptionUserMicrophoneEnabled()`.
pub fn is_live_caption_user_microphone_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LIVE_CAPTION_USER_MICROPHONE)
}
/// C++ `ash::features::IsVideoConferenceEnabled()`.
pub fn is_video_conference_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_VIDEO_CONFERENCE)
}
/// C++ `ash::features::IsBirchVideoConferenceSuggestionsEnabled()`.
pub fn is_birch_video_conference_suggestions_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&BIRCH_VIDEO_CONFERENCE_SUGGESTIONS)
}
/// C++ `ash::features::IsVcResizeThumbnailEnabled()`.
pub fn is_vc_resize_thumbnail_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&VC_RESIZE_THUMBNAIL)
}
/// C++ `ash::features::IsVcControlsUiFakeEffectsEnabled()`.
pub fn is_vc_controls_ui_fake_effects_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&VC_CONTROLS_UI_FAKE_EFFECTS)
}
/// C++ `ash::features::IsVcWebApiEnabled()`.
pub fn is_vc_web_api_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&VC_WEB_API) && is_video_conference_enabled(features)
}
/// C++ `ash::features::IsWallpaperFastRefreshEnabled()`.
pub fn is_wallpaper_fast_refresh_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WALLPAPER_FAST_REFRESH)
}
/// C++ `ash::features::IsWelcomeTourChromeVoxSupported()`.
pub fn is_welcome_tour_chrome_vox_supported(features: &FeatureList) -> bool {
    features.is_enabled(&WELCOME_TOUR_CHROME_VOX_SUPPORTED)
}
/// C++ `ash::features::IsWelcomeTourCounterfactuallyEnabled()`.
pub fn is_welcome_tour_counterfactually_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WELCOME_TOUR_COUNTERFACTUAL_ARM)
}
/// C++ `ash::features::IsWelcomeTourForceUserEligibilityEnabled()`.
pub fn is_welcome_tour_force_user_eligibility_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WELCOME_TOUR_FORCE_USER_ELIGIBILITY)
}
/// C++ `ash::features::IsWelcomeTourHoldbackEnabled()`.
pub fn is_welcome_tour_holdback_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WELCOME_TOUR_HOLDBACK_ARM)
}
/// C++ `ash::features::IsWelcomeTourV3Enabled()`.
pub fn is_welcome_tour_v3_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WELCOME_TOUR_V3)
}
/// C++ `ash::features::IsWifiConcurrencyEnabled()`.
pub fn is_wifi_concurrency_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WIFI_CONCURRENCY)
}
/// C++ `ash::features::IsWifiSyncAndroidEnabled()`.
pub fn is_wifi_sync_android_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WIFI_SYNC_ANDROID)
}
/// C++ `ash::features::IsWindowPreviewOnShelfEnabled()`.
pub fn is_window_preview_on_shelf_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WINDOW_PREVIEW_ON_SHELF)
}
/// C++ `ash::features::IsWindowSplittingEnabled()`.
pub fn is_window_splitting_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WINDOW_SPLITTING)
}
/// C++ `ash::features::IsFeatureAwareDeviceDemoModeEnabled()`.
pub fn is_feature_aware_device_demo_mode_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FEATURE_MANAGEMENT_FEATURE_AWARE_DEVICE_DEMO_MODE)
}
/// C++ `ash::features::IsUseAuthPanelInSessionEnabled()`.
pub fn is_use_auth_panel_in_session_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&USE_AUTH_PANEL_IN_SESSION)
}
/// C++ `ash::features::IsAuthPanelUsingAuthHub()`.
pub fn is_auth_panel_using_auth_hub(features: &FeatureList) -> bool {
    features.is_enabled(&AUTH_PANEL_USING_AUTH_HUB)
}
/// C++ `ash::features::IsLocalAuthenticationWithPinEnabled()`.
pub fn is_local_authentication_with_pin_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LOCAL_AUTHENTICATION_WITH_PIN)
}
/// C++ `ash::features::IsWebAuthNAuthDialogMergeEnabled()`.
pub fn is_web_auth_n_auth_dialog_merge_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WEB_AUTH_N_AUTH_DIALOG_MERGE)
}
/// C++ `ash::features::ShouldEnterOverviewFromWallpaper()`.
pub fn should_enter_overview_from_wallpaper(features: &FeatureList) -> bool {
    features.is_enabled(&ENTER_OVERVIEW_FROM_WALLPAPER)
}
/// C++ `ash::features::IsFwupdDeveloperModeEnabled()`.
pub fn is_fwupd_developer_mode_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FWUPD_DEVELOPER_MODE)
}
/// C++ `ash::features::IsLocalFactorsPasswordComplexityEnabled()`.
pub fn is_local_factors_password_complexity_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LOCAL_FACTORS_PASSWORD_COMPLEXITY)
}
/// C++ `ash::features::IsManagedLocalPinAndPasswordEnabled()`.
pub fn is_managed_local_pin_and_password_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MANAGED_LOCAL_PIN_AND_PASSWORD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::command_line::CommandLine;

    #[test]
    fn feature_names_and_defaults() {
        assert_eq!("OnDeviceAppControls", ON_DEVICE_APP_CONTROLS.name);
        let defaults = FeatureList::default();
        assert!(defaults.is_enabled(&ON_DEVICE_APP_CONTROLS));
        assert_eq!(
            "ReinstallSystemWebApps",
            ALWAYS_REINSTALL_SYSTEM_WEB_APPS.name
        );
        assert!(!defaults.is_enabled(&ALWAYS_REINSTALL_SYSTEM_WEB_APPS));
        assert!(!defaults.is_enabled(&ALLOW_AMBIENT_EQ));
    }

    #[test]
    fn functions_use_the_feature_list() {
        let mut features = FeatureList::default();
        assert!(!is_boca_enabled(&features));
        features.set_enabled(&BOCA, true);
        assert!(is_boca_enabled(&features));
        assert!(is_on_device_app_controls_enabled(&FeatureList::default()));
    }

    #[test]
    fn composite_functions() {
        // The scanner and Sunfish are on by default, and so is the OCR feature.
        let mut features = FeatureList::default();
        assert!(is_capture_mode_on_device_ocr_enabled(&features));
        features.set_enabled(&SUNFISH_FEATURE, false);
        features.set_enabled(&SCANNER_UPDATE, false);
        assert!(!is_capture_mode_on_device_ocr_enabled(&features));
        features.set_enabled(&SCANNER_DOGFOOD, true);
        assert!(is_capture_mode_on_device_ocr_enabled(&features));
        features.set_enabled(&CAPTURE_MODE_ON_DEVICE_OCR, false);
        assert!(!is_capture_mode_on_device_ocr_enabled(&features));
    }

    #[test]
    fn cross_device_suite_is_off_for_reven_branding() {
        let features = FeatureList::default();
        let plain = CommandLine::from_argv(["chrome"]);
        let reven = CommandLine::from_argv(["chrome", "--reven-branding"]);
        assert!(is_cross_device_feature_suite_allowed(&features, &plain));
        assert!(!is_cross_device_feature_suite_allowed(&features, &reven));
    }

    #[test]
    fn battery_saver_parameter() {
        let mut features = FeatureList::default();
        assert_eq!(20.0, BATTERY_SAVER_ACTIVATION_CHARGE_PERCENT.get(&features));
        features.set_param(
            &BATTERY_SAVER,
            "BatterySaverActivationChargePercent",
            "35.5",
        );
        assert_eq!(35.5, BATTERY_SAVER_ACTIVATION_CHARGE_PERCENT.get(&features));
        features.set_param(
            &BATTERY_SAVER,
            "BatterySaverActivationChargePercent",
            "lots",
        );
        assert_eq!(20.0, BATTERY_SAVER_ACTIVATION_CHARGE_PERCENT.get(&features));
    }

    #[test]
    fn enum_and_string_parameters() {
        let mut features = FeatureList::default();
        features.set_param(
            &BATTERY_SAVER,
            "BatterySaverNotificationBehavior",
            "kBSMOptIn",
        );
        assert_eq!(
            BatterySaverNotificationBehavior::BSMOptIn,
            BATTERY_SAVER_NOTIFICATION_BEHAVIOR.get(&features)
        );
        assert_eq!(
            "https://gemini.google.com",
            BOCA_GEMINI_URL.get(&features).as_ref()
        );
        features.set_enabled(&BOCA_GEMINI_INTEGRATION, true);
        features.set_param(&BOCA_GEMINI_INTEGRATION, "BocaGeminiUrl", "");
        assert_eq!("", BOCA_GEMINI_URL.get(&features).as_ref());
    }

    #[test]
    fn time_delta_parameter() {
        let mut features = FeatureList::default();
        features.set_param(
            &ECHE_SHORTER_SCANNING_DUTY_CYCLE,
            "EcheScanningCycleOnTime",
            "1m30s",
        );
        assert_eq!(
            TimeDelta::from_secs(90),
            ECHE_SCANNING_CYCLE_ON_TIME.get(&features)
        );
        features.set_param(
            &ECHE_SHORTER_SCANNING_DUTY_CYCLE,
            "EcheScanningCycleOnTime",
            "1.5s",
        );
        assert_eq!(
            TimeDelta::from_micros(1_500_000),
            ECHE_SCANNING_CYCLE_ON_TIME.get(&features)
        );
        features.set_param(
            &ECHE_SHORTER_SCANNING_DUTY_CYCLE,
            "EcheScanningCycleOnTime",
            "soon",
        );
        assert_eq!(
            TimeDelta::from_secs(30),
            ECHE_SCANNING_CYCLE_ON_TIME.get(&features)
        );
    }

    #[test]
    fn time_delta_strings() {
        assert_eq!(Some(TimeDelta::ZERO), time_delta_from_string("0"));
        assert_eq!(Some(TimeDelta::MAX), time_delta_from_string("inf"));
        assert_eq!(Some(TimeDelta::MIN), time_delta_from_string("-inf"));
        assert_eq!(
            Some(TimeDelta::from_millis(250)),
            time_delta_from_string("250ms")
        );
        assert_eq!(
            Some(TimeDelta::from_minutes(2)),
            time_delta_from_string("2m")
        );
        assert_eq!(
            Some(TimeDelta::from_secs(-90)),
            time_delta_from_string("-1m30s")
        );
        assert_eq!(None, time_delta_from_string(""));
        assert_eq!(None, time_delta_from_string("5"));
        assert_eq!(None, time_delta_from_string(".s"));
    }

    #[test]
    fn drive_fs_queue_size() {
        let mut features = FeatureList::default();
        assert_eq!(5, get_drive_fs_bulk_pinning_queue_size(&features));
        features.set_enabled(&DRIVE_FS_BULK_PINNING_EXPERIMENT, true);
        features.set_param(&DRIVE_FS_BULK_PINNING_EXPERIMENT, "queue_size", "12");
        assert_eq!(12, get_drive_fs_bulk_pinning_queue_size(&features));
    }

    #[test]
    fn string_to_int_matches_cpp() {
        // base::StringToInt() skips leading whitespace only before a positive
        // number, and accepts one `+`.
        assert_eq!(Some(12), string_to_i32(" 12"));
        assert_eq!(Some(12), string_to_i32("\t\x0B\x0C\n\r 12"));
        assert_eq!(Some(12), string_to_i32("+12"));
        assert_eq!(Some(-12), string_to_i32("-12"));
        assert_eq!(None, string_to_i32(" -12"));
        assert_eq!(None, string_to_i32("12 "));
        assert_eq!(None, string_to_i32("1 2"));
        assert_eq!(None, string_to_i32("+-1"));
        assert_eq!(None, string_to_i32("-"));
        assert_eq!(None, string_to_i32("+"));
        assert_eq!(None, string_to_i32(""));
        assert_eq!(None, string_to_i32("  "));
        assert_eq!(None, string_to_i32("1.5"));
        assert_eq!(Some(i32::MAX), string_to_i32("2147483647"));
        assert_eq!(None, string_to_i32("2147483648"));
        assert_eq!(Some(i32::MIN), string_to_i32("-2147483648"));
        assert_eq!(None, string_to_i32("-2147483649"));
        assert_eq!(None, string_to_i32("99999999999999999999999"));
    }

    #[test]
    fn string_to_double_matches_cpp() {
        assert_eq!(Some(35.5), string_to_f64("35.5"));
        assert_eq!(Some(2.0), string_to_f64("+2"));
        assert_eq!(Some(1.0), string_to_f64("1."));
        assert_eq!(Some(0.5), string_to_f64(".5"));
        assert_eq!(Some(1500.0), string_to_f64("1.5e3"));
        assert_eq!(Some(0.0), string_to_f64("1e-400"));
        // Leading whitespace, trailing junk, inf, nan and hex are rejected.
        assert_eq!(None, string_to_f64(" 35"));
        assert_eq!(None, string_to_f64("35 "));
        assert_eq!(None, string_to_f64("inf"));
        assert_eq!(None, string_to_f64("-infinity"));
        assert_eq!(None, string_to_f64("NaN"));
        assert_eq!(None, string_to_f64("0x10"));
        assert_eq!(None, string_to_f64("1e"));
        assert_eq!(None, string_to_f64("."));
        assert_eq!(None, string_to_f64(""));
        // A value that overflows to infinity is rejected.
        assert_eq!(None, string_to_f64("1e400"));
    }

    #[test]
    fn invalid_number_parameters_use_the_default() {
        let mut features = FeatureList::default();
        features.set_param(&BATTERY_SAVER, "BatterySaverActivationChargePercent", "inf");
        assert_eq!(20.0, BATTERY_SAVER_ACTIVATION_CHARGE_PERCENT.get(&features));
        features.set_param(&BATTERY_SAVER, "BatterySaverActivationChargePercent", " 35");
        assert_eq!(20.0, BATTERY_SAVER_ACTIVATION_CHARGE_PERCENT.get(&features));
        features.set_enabled(&KIOSK_APP_LAUNCH_WATCHDOG, true);
        features.set_param(&KIOSK_APP_LAUNCH_WATCHDOG, "MaxOsReboots", " 7");
        assert_eq!(7, KIOSK_APP_LAUNCH_WATCHDOG_MAX_OS_REBOOTS.get(&features));
    }
}
