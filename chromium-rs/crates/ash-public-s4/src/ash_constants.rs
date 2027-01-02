// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants related to ChromeOS, from `ash/constants/ash_constants.h`.

use chromium_base::time::TimeDelta;
use third_party_api::skia::Color;

/// `base::FilePath` constants are written as paths relative to the home
/// directory, or as absolute paths, with `/` separators.
pub const CHROMEOS_ASSET_PATH: &str = "/usr/share/chromeos-assets/";
pub const DRIVE_CACHE_DIRNAME: &str = "GCache";
pub const NSS_CERT_DB_PATH: &str = ".pki/nssdb/cert9.db";
pub const NSS_KEY_DB_PATH: &str = ".pki/nssdb/key4.db";

/// The border thickness of keyboard focus for launcher items and system tray.
pub const FOCUS_BORDER_THICKNESS: i32 = 2;

/// The thickness of the focus bar for launcher search.
pub const FOCUS_BAR_THICKNESS: i32 = 3;

/// Offset added to the shelf so tray bubble bounds are in the correct display.
pub const SHELF_DISPLAY_OFFSET: i32 = 1;

pub const DEFAULT_LARGE_CURSOR_SIZE: i32 = 64;
pub const MIN_LARGE_CURSOR_SIZE: i32 = 25;
pub const MAX_LARGE_CURSOR_SIZE: i32 = 128;

/// A placeholder color value that indicates the cursor color should be inverted.
pub const ACCESSIBILITY_CURSOR_COLOR_INVERTED: Color = 1;

pub const DEFAULT_CARET_BLINK_INTERVAL_MS: i32 = 500;

/// Default notification flash color is yellow.
pub const DEFAULT_FLASH_NOTIFICATIONS_COLOR: Color = 0x00ff_ff00;

// These device types are a subset of `ui::InputDeviceType`. These strings are
// also used in the Switch Access webui.
pub const SWITCH_ACCESS_INTERNAL_DEVICE: &str = "internal";
pub const SWITCH_ACCESS_USB_DEVICE: &str = "usb";
pub const SWITCH_ACCESS_BLUETOOTH_DEVICE: &str = "bluetooth";
pub const SWITCH_ACCESS_UNKNOWN_DEVICE: &str = "unknown";

/// The string that represents the current time. Only used in pixel tests.
pub const FAKE_NOW_TIME_STRING_IN_PIXEL_TEST: &str = "Sun, 6 May 2018 14:30:00 CDT";

/// The default delay before Switch Access automatically moves to the next
/// interesting element on the page. Mostly overridden by the setup guide.
pub fn default_switch_access_auto_scan_speed() -> TimeDelta {
    TimeDelta::from_millis(1800)
}

/// The default speed in dips per second that the gliding point scan cursor in
/// Switch Access moves across the screen.
pub const DEFAULT_SWITCH_ACCESS_POINT_SCAN_SPEED_DIPS_PER_SECOND: i32 = 50;

/// The default wait time between last mouse movement and sending autoclick.
pub const DEFAULT_AUTOCLICK_DELAY_MS: i32 = 1000;

/// The default threshold of mouse movement, in DIP, that starts a new autoclick.
pub const DEFAULT_AUTOCLICK_MOVEMENT_THRESHOLD: i32 = 20;

/// Whether keyboard auto repeat is enabled by default.
pub const DEFAULT_KEY_AUTO_REPEAT_ENABLED: bool = true;

/// Whether dark mode is enabled by default.
pub const DEFAULT_DARK_MODE_ENABLED: bool = false;

/// Maximum number of times that the dark/light mode educational nudge can be
/// shown.
pub const DARK_LIGHT_MODE_NUDGE_MAX_SHOWN_COUNT: i32 = 3;

/// The default delay before a held keypress starts to auto repeat.
pub fn default_key_auto_repeat_delay() -> TimeDelta {
    TimeDelta::from_millis(500)
}

/// The default interval between auto-repeated key events.
pub fn default_key_auto_repeat_interval() -> TimeDelta {
    TimeDelta::from_millis(50)
}

// Constants for notifications.
pub const PRIVACY_INDICATORS_NOTIFICATION_ID_PREFIX: &str = "privacy-indicators";
pub const PRIVACY_INDICATORS_NOTIFIER_ID: &str = "ash.privacy-indicators";
pub const PRIVACY_INDICATORS_MULTI_CAPTURE_NOTIFIER_ID: &str =
    "ash.multi-capture-active-privacy-indicators";

/// The default delay between the last key release and accepting a new key press.
pub fn default_accessibility_bounce_keys_delay() -> TimeDelta {
    TimeDelta::from_millis(500)
}

/// The default delay before accepting a held key press.
pub fn default_accessibility_slow_keys_delay() -> TimeDelta {
    TimeDelta::from_millis(500)
}

/// The default value for the audio strategy in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_AUDIO_STRATEGY: &str = "audioNormal";

/// The default value for the braille table in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_BRAILLE_TABLE: &str = "";

/// The default value for the 6-dot braille table in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_BRAILLE_TABLE6: &str = "en-ueb-g2";

/// The default value for the 8-dot braille table in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_BRAILLE_TABLE8: &str = "en-nabcc";

/// The default value for the braille table type in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_BRAILLE_TABLE_TYPE: &str = "brailleTable8";

/// The default value for the capital strategy in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_CAPITAL_STRATEGY: &str = "increasePitch";

/// The default value for the capital strategy backup pref in ChromeVox, used on
/// the settings page to save a user's preference when they toggle
/// `usePitchChanges`.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_CAPITAL_STRATEGY_BACKUP: &str = "";

/// The default value for number reading style in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_NUMBER_READING_STYLE: &str = "asWords";

/// The default value for the preferred braille display address in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_PREFERRED_BRAILLE_DISPLAY_ADDRESS: &str = "";

/// `ChromeVoxPunctuationEcho`: how much punctuation ChromeVox speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromeVoxPunctuationEcho {
    None = 0,
    Some = 1,
    All = 2,
}

/// The default value for punctuation echo in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_PUNCTUATION_ECHO: i32 =
    ChromeVoxPunctuationEcho::Some as i32;

/// The default number of virtual braille columns in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_VIRTUAL_BRAILLE_COLUMNS: i32 = 40;

/// The default number of virtual braille rows in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_VIRTUAL_BRAILLE_ROWS: i32 = 1;

/// The default voice name in ChromeVox.
pub const DEFAULT_ACCESSIBILITY_CHROMEVOX_VOICE_NAME: &str = "chromeos_system_voice";

/// Whether the enhanced network voices feature in Select-to-speak is allowed by
/// default.
pub const DEFAULT_ACCESSIBILITY_ENHANCED_NETWORK_VOICES_IN_SELECT_TO_SPEAK_ALLOWED: bool = true;

/// Whether Select-to-speak shades the background contents that aren't being
/// read by default.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_BACKGROUND_SHADING: bool = false;

/// Whether enhanced network TTS voices are enabled for Select-to-speak by
/// default.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_ENHANCED_NETWORK_VOICES: bool = false;

/// The default preferred enhanced voice for Select-to-speak.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_ENHANCED_VOICE_NAME: &str = "default-wavenet";

/// Whether the initial popup authorizing enhanced network voices for
/// Select-to-speak has been shown to the user by default.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_ENHANCED_VOICES_DIALOG_SHOWN: bool = false;

/// The default word highlighting color for Select-to-speak.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_HIGHLIGHT_COLOR: &str = "#5e9bff";

/// Whether Select-to-speak shows navigation controls by default.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_NAVIGATION_CONTROLS: bool = true;

/// The default preferred voice for Select-to-speak.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_VOICE_NAME: &str = "select_to_speak_system_voice";

/// Whether Select-to-speak enables automatic voice switching between languages
/// by default.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_VOICE_SWITCHING: bool = false;

/// Whether Select-to-speak highlights each word as it is read by default.
pub const DEFAULT_ACCESSIBILITY_SELECT_TO_SPEAK_WORD_HIGHLIGHT: bool = true;

/// How much to scale the cursor speed in various directions.
pub const DEFAULT_FACE_GAZE_CURSOR_SPEED: i32 = 10;

/// Whether to use cursor acceleration.
pub const DEFAULT_FACE_GAZE_CURSOR_USE_ACCELERATION: bool = true;

/// How much FaceGaze should threshold velocity, e.g. to implement a deadzone.
pub const DEFAULT_FACE_GAZE_VELOCITY_THRESHOLD: i32 = 9;

/// How much FaceGaze should dampen the mouse speed during a precision click, as
/// a percentage, e.g. 50%.
pub const DEFAULT_FACE_GAZE_PRECISION_CLICK_SPEED_FACTOR: i32 = 50;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(
            default_switch_access_auto_scan_speed(),
            TimeDelta::from_millis(1800)
        );
        assert_eq!(default_key_auto_repeat_delay(), TimeDelta::from_millis(500));
        assert_eq!(
            default_key_auto_repeat_interval(),
            TimeDelta::from_millis(50)
        );
        assert_eq!(
            default_accessibility_bounce_keys_delay(),
            TimeDelta::from_millis(500)
        );
        assert_eq!(
            default_accessibility_slow_keys_delay(),
            TimeDelta::from_millis(500)
        );
    }

    #[test]
    fn punctuation_echo_values() {
        assert_eq!(ChromeVoxPunctuationEcho::None as i32, 0);
        assert_eq!(DEFAULT_ACCESSIBILITY_CHROMEVOX_PUNCTUATION_ECHO, 1);
    }
}
