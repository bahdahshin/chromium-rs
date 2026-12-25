// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_device_description.h` and
//! `media/audio/audio_device_description.cc`.
//!
//! The localized names of the generic devices come from the C++
//! `media/base/localized_strings.h`, which is not ported. Functions that need
//! them take a [`LocalizedAudioStrings`] instead.

use chromium_base::token::UnguessableToken;

/// Provides the localized strings that the C++ gets from
/// `GetLocalizedStringUTF8(DEFAULT_AUDIO_DEVICE_NAME)` and
/// `GetLocalizedStringUTF8(COMMUNICATIONS_AUDIO_DEVICE_NAME)`.
///
/// On Linux and ChromeOS the C++ `GetCommunicationsDeviceName()` is
/// `NOTREACHED()`. An implementation for those systems should decide what to
/// return there, and the caller must not rely on it.
pub trait LocalizedAudioStrings {
    /// The localized name of the generic "default" device.
    fn default_audio_device_name(&self) -> String;
    /// The localized name of the generic communications device.
    fn communications_audio_device_name(&self) -> String;
}

/// Unique Id of the generic "default" device.
pub const DEFAULT_DEVICE_ID: &str = "default";
/// Unique Id of the generic default communications device.
pub const COMMUNICATIONS_DEVICE_ID: &str = "communications";
/// Input device ID used to capture the default system playback stream.
pub const LOOPBACK_INPUT_DEVICE_ID: &str = "loopback";
/// Like [`LOOPBACK_INPUT_DEVICE_ID`], but mutes system audio while capturing.
pub const LOOPBACK_WITH_MUTE_DEVICE_ID: &str = "loopbackWithMute";
/// Like [`LOOPBACK_INPUT_DEVICE_ID`], but without audio from Chrome.
pub const LOOPBACK_WITHOUT_CHROME_ID: &str = "loopbackWithoutChrome";
/// Like [`LOOPBACK_INPUT_DEVICE_ID`], but captures audio from all devices.
pub const LOOPBACK_ALL_DEVICES_ID: &str = "loopbackAllDevices";
/// Prefix of the device id for application loopback devices.
pub const APPLICATION_LOOPBACK_DEVICE_ID: &str = "applicationLoopback";
/// Prefix of the device id for loopback of a whole chromium instance when
/// restrictOwnAudio is enabled.
pub const RESTRICT_OWN_AUDIO_BROWSER_LOOPBACK_DEVICE_ID: &str = "restrictOwnAudioBrowserLoopback";

/// Sanitize names which are known to contain the user's name, such as AirPods'
/// default name.
const AIRPODS_NAME_SUBSTRING: &str = "AirPods";
const PROFILE_NAME_HANDS_FREE: &str = "Hands-Free AG Audio";
const PROFILE_NAME_HANDS_FREE_SHORT: &str = "Hands-Free";
const PROFILE_NAME_STEREO: &str = "Stereo";
const HEADPHONES_PREFIX: &str = "Headphones";
const HEADSET_PREFIX: &str = "Headset";
const BLUETOOTH_SUFFIX: &str = "(Bluetooth)";

/// Provides common information on audio device names and ids.
#[derive(Clone, Debug, Default)]
pub struct AudioDeviceDescription {
    /// Friendly name of the device.
    pub device_name: String,
    /// Unique identifier for the device.
    pub unique_id: String,
    /// Group identifier.
    pub group_id: String,
    /// True if the device represented by this description is the system
    /// default.
    pub is_system_default: bool,
    /// True if the device represented by this description is a communications
    /// device (only relevant on Windows).
    pub is_communications_device: bool,
}

/// A list of device descriptions, `AudioDeviceDescriptions` in C++.
pub type AudioDeviceDescriptions = Vec<AudioDeviceDescription>;

impl PartialEq for AudioDeviceDescription {
    /// Only the name and the two ids are compared, as in C++.
    fn eq(&self, other: &Self) -> bool {
        self.device_name == other.device_name
            && self.unique_id == other.unique_id
            && self.group_id == other.group_id
    }
}

impl AudioDeviceDescription {
    /// Creates a description with the given fields. The two flags are false
    /// unless given.
    pub fn new(
        device_name: String,
        unique_id: String,
        group_id: String,
        is_system_default: bool,
        is_communications_device: bool,
    ) -> Self {
        Self {
            device_name,
            unique_id,
            group_id,
            is_system_default,
            is_communications_device,
        }
    }

    /// Returns true if `device_id` represents the virtual default device.
    pub fn is_default_device(device_id: &str) -> bool {
        device_id.is_empty() || device_id == DEFAULT_DEVICE_ID
    }

    /// Returns true if `device_id` represents the virtual communications
    /// device.
    pub fn is_communications_device(device_id: &str) -> bool {
        device_id == COMMUNICATIONS_DEVICE_ID
    }

    /// Returns true if `device_id` represents a loopback audio capture device.
    pub fn is_loopback_device(device_id: &str) -> bool {
        device_id == LOOPBACK_INPUT_DEVICE_ID
            || device_id == LOOPBACK_WITH_MUTE_DEVICE_ID
            || device_id == LOOPBACK_WITHOUT_CHROME_ID
            || device_id == LOOPBACK_ALL_DEVICES_ID
            || Self::is_application_loopback_device(device_id)
    }

    /// Returns true if `device_id` represents an application loopback audio
    /// capture device.
    pub fn is_application_loopback_device(device_id: &str) -> bool {
        device_id.starts_with(APPLICATION_LOOPBACK_DEVICE_ID)
            || device_id.starts_with(RESTRICT_OWN_AUDIO_BROWSER_LOOPBACK_DEVICE_ID)
    }

    /// If `device_id` is empty and `session_id` is not empty, the output device
    /// of the opened input device designated by `session_id` should be used.
    pub fn use_session_id_to_select_device(session_id: &UnguessableToken, device_id: &str) -> bool {
        !session_id.token().is_zero() && device_id.is_empty()
    }

    /// Returns the localized name of the generic "default" device.
    pub fn get_default_device_name(strings: &dyn LocalizedAudioStrings) -> String {
        strings.default_audio_device_name()
    }

    /// Returns a localized version of the name of the generic "default" device
    /// that includes `real_device_name`. An empty `real_device_name` gives the
    /// plain name.
    pub fn get_default_device_name_for(
        strings: &dyn LocalizedAudioStrings,
        real_device_name: &str,
    ) -> String {
        if real_device_name.is_empty() {
            return Self::get_default_device_name(strings);
        }
        format!(
            "{} - {}",
            strings.default_audio_device_name(),
            real_device_name
        )
    }

    /// Returns the localized name of the generic communications device.
    pub fn get_communications_device_name(strings: &dyn LocalizedAudioStrings) -> String {
        strings.communications_audio_device_name()
    }

    /// Returns a localized version of the name of the generic communications
    /// device that includes `real_device_name`. An empty `real_device_name`
    /// gives the plain name.
    pub fn get_communications_device_name_for(
        strings: &dyn LocalizedAudioStrings,
        real_device_name: &str,
    ) -> String {
        if real_device_name.is_empty() {
            return Self::get_communications_device_name(strings);
        }
        format!(
            "{} - {}",
            strings.communications_audio_device_name(),
            real_device_name
        )
    }

    /// Prepends the localized "Default" or "Communications" strings to the
    /// default and communications device names in `device_descriptions`, and
    /// sanitizes devices known to contain users' names.
    pub fn localize_device_descriptions(
        strings: &dyn LocalizedAudioStrings,
        device_descriptions: &mut [AudioDeviceDescription],
    ) {
        for description in device_descriptions.iter_mut() {
            description.device_name = redact_device_name(&description.device_name);
            if Self::is_default_device(&description.unique_id) {
                description.device_name =
                    Self::get_default_device_name_for(strings, &description.device_name);
            } else if Self::is_communications_device(&description.unique_id) {
                description.device_name =
                    Self::get_communications_device_name_for(strings, &description.device_name);
            }
        }
    }
}

/// Keeps the audio profile, the Windows form factor, and the connection type
/// of a device name, and removes the rest when it is an AirPods device.
fn redact_device_name(name: &str) -> String {
    // The audio profile. The longer "Hands-Free AG Audio" is checked first.
    let mut profile = String::new();
    if name.contains(PROFILE_NAME_HANDS_FREE) {
        profile += &format!(" {PROFILE_NAME_HANDS_FREE}");
    } else if name.contains(PROFILE_NAME_HANDS_FREE_SHORT) {
        profile += &format!(" {PROFILE_NAME_HANDS_FREE_SHORT}");
    } else if name.contains(PROFILE_NAME_STEREO) {
        profile += &format!(" {PROFILE_NAME_STEREO}");
    }

    // Windows native form factor prefixes.
    let mut form_factor = String::new();
    let mut has_parentheses = false;
    if name.contains(HEADPHONES_PREFIX) {
        form_factor = format!("{HEADPHONES_PREFIX} ");
        has_parentheses = true;
    } else if name.contains(HEADSET_PREFIX) {
        form_factor = format!("{HEADSET_PREFIX} ");
        has_parentheses = true;
    }

    // Connection type suffix.
    let mut suffix = String::new();
    if name.contains(BLUETOOTH_SUFFIX) {
        suffix += &format!(" {BLUETOOTH_SUFFIX}");
    }

    if name.contains(AIRPODS_NAME_SUBSTRING) {
        let base_name = format!("{AIRPODS_NAME_SUBSTRING}{profile}");
        if has_parentheses {
            return format!("{form_factor}({base_name}){suffix}");
        }
        return format!("{base_name}{suffix}");
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The localized strings used by the tests.
    struct TestStrings;

    impl LocalizedAudioStrings for TestStrings {
        fn default_audio_device_name(&self) -> String {
            "Default".to_string()
        }
        fn communications_audio_device_name(&self) -> String {
            "Communications".to_string()
        }
    }

    fn description(name: &str, unique_id: &str, group_id: &str) -> AudioDeviceDescription {
        AudioDeviceDescription::new(
            name.to_string(),
            unique_id.to_string(),
            group_id.to_string(),
            false,
            false,
        )
    }

    #[test]
    fn localized_generic_label_left_unchanged() {
        let mut device_descriptions = vec![description(
            "Super fantastic microphone",
            "uniqueId",
            "groupId",
        )];
        AudioDeviceDescription::localize_device_descriptions(
            &TestStrings,
            &mut device_descriptions,
        );
        assert_eq!(
            device_descriptions[0].device_name,
            "Super fantastic microphone"
        );
    }

    #[test]
    fn localized_user_name_in_label_is_sanitized() {
        let mut device_descriptions = vec![description("User's AirPods", "uniqueId", "groupId")];
        AudioDeviceDescription::localize_device_descriptions(
            &TestStrings,
            &mut device_descriptions,
        );
        assert_eq!(device_descriptions[0].device_name, "AirPods");
    }

    #[test]
    fn localized_user_name_in_default_device_is_sanitized() {
        let mut device_descriptions = vec![
            description("User's AirPods", "default", "groupId"),
            description("User's AirPods", "uniqueId", "groupId"),
            description("AirPods User Hands-Free AG Audio", "uniqueId", "groupId"),
            description("AirPods User Stereo", "uniqueId", "groupId"),
        ];
        AudioDeviceDescription::localize_device_descriptions(
            &TestStrings,
            &mut device_descriptions,
        );
        assert_eq!(device_descriptions[0].device_name, "Default - AirPods");
        assert_eq!(device_descriptions[1].device_name, "AirPods");
        assert_eq!(
            device_descriptions[2].device_name,
            "AirPods Hands-Free AG Audio"
        );
        assert_eq!(device_descriptions[3].device_name, "AirPods Stereo");
    }

    #[test]
    fn localized_user_name_with_form_factor_and_connection_is_sanitized() {
        let mut device_descriptions = vec![
            description(
                "Headphones (User's AirPods) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
            description(
                "Headset (User's AirPods) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
            description(
                "Headphones (User's AirPods Stereo) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
            description(
                "Headset (User's AirPods Hands-Free AG Audio) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
            description(
                "Headset (User's AirPods Hands-Free) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
        ];
        AudioDeviceDescription::localize_device_descriptions(
            &TestStrings,
            &mut device_descriptions,
        );
        assert_eq!(
            device_descriptions[0].device_name,
            "Headphones (AirPods) (Bluetooth)"
        );
        assert_eq!(
            device_descriptions[1].device_name,
            "Headset (AirPods) (Bluetooth)"
        );
        assert_eq!(
            device_descriptions[2].device_name,
            "Headphones (AirPods Stereo) (Bluetooth)"
        );
        assert_eq!(
            device_descriptions[3].device_name,
            "Headset (AirPods Hands-Free AG Audio) (Bluetooth)"
        );
        assert_eq!(
            device_descriptions[4].device_name,
            "Headset (AirPods Hands-Free) (Bluetooth)"
        );
    }

    #[test]
    fn localized_user_name_with_unknown_formatting_is_sanitized() {
        let mut device_descriptions = vec![
            description(
                "Auriculares (User's AirPods) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
            description("User's AirPods (mains libres)", "uniqueId", "groupId"),
            description(
                "Casque (User's AirPods Stereo) (Bluetooth)",
                "uniqueId",
                "groupId",
            ),
            description(
                "Some Random Prefix User's AirPods With Suffix",
                "uniqueId",
                "groupId",
            ),
        ];
        AudioDeviceDescription::localize_device_descriptions(
            &TestStrings,
            &mut device_descriptions,
        );
        assert_eq!(device_descriptions[0].device_name, "AirPods (Bluetooth)");
        assert_eq!(device_descriptions[1].device_name, "AirPods");
        assert_eq!(
            device_descriptions[2].device_name,
            "AirPods Stereo (Bluetooth)"
        );
        assert_eq!(device_descriptions[3].device_name, "AirPods");
    }

    #[test]
    fn get_default_device_name() {
        let default_name = AudioDeviceDescription::get_default_device_name(&TestStrings);
        assert_eq!(
            AudioDeviceDescription::get_default_device_name_for(&TestStrings, ""),
            default_name
        );
        let real_device_name = "Real Device Name";
        assert_eq!(
            AudioDeviceDescription::get_default_device_name_for(&TestStrings, real_device_name),
            format!("{default_name} - {real_device_name}")
        );
        // Only the first 11 bytes: "Real Device".
        let non_null_terminated_name = &real_device_name[..11];
        assert_eq!(
            AudioDeviceDescription::get_default_device_name_for(
                &TestStrings,
                non_null_terminated_name
            ),
            format!("{default_name} - {non_null_terminated_name}")
        );
    }

    #[test]
    fn get_communications_device_name() {
        let communication_name =
            AudioDeviceDescription::get_communications_device_name(&TestStrings);
        assert_eq!(
            AudioDeviceDescription::get_communications_device_name_for(&TestStrings, ""),
            communication_name
        );
        let real_device_name = "Real Device Name";
        assert_eq!(
            AudioDeviceDescription::get_communications_device_name_for(
                &TestStrings,
                real_device_name
            ),
            format!("{communication_name} - {real_device_name}")
        );
    }

    #[test]
    fn is_loopback_device() {
        assert!(AudioDeviceDescription::is_loopback_device(
            LOOPBACK_INPUT_DEVICE_ID
        ));
        assert!(AudioDeviceDescription::is_loopback_device(
            LOOPBACK_WITH_MUTE_DEVICE_ID
        ));
        assert!(AudioDeviceDescription::is_loopback_device(
            LOOPBACK_WITHOUT_CHROME_ID
        ));
        assert!(AudioDeviceDescription::is_loopback_device(
            APPLICATION_LOOPBACK_DEVICE_ID
        ));
        assert!(AudioDeviceDescription::is_loopback_device(
            LOOPBACK_ALL_DEVICES_ID
        ));
        assert!(!AudioDeviceDescription::is_loopback_device(
            DEFAULT_DEVICE_ID
        ));
    }

    #[test]
    fn is_application_loopback_device() {
        assert!(AudioDeviceDescription::is_application_loopback_device(
            APPLICATION_LOOPBACK_DEVICE_ID
        ));
        assert!(AudioDeviceDescription::is_application_loopback_device(
            "applicationLoopback:org.chromium.Chromium"
        ));
        assert!(AudioDeviceDescription::is_application_loopback_device(
            "restrictOwnAudioBrowserLoopback:12345"
        ));
        assert!(!AudioDeviceDescription::is_application_loopback_device(
            LOOPBACK_INPUT_DEVICE_ID
        ));
        assert!(!AudioDeviceDescription::is_application_loopback_device(
            LOOPBACK_WITH_MUTE_DEVICE_ID
        ));
        assert!(!AudioDeviceDescription::is_application_loopback_device(
            LOOPBACK_WITHOUT_CHROME_ID
        ));
        assert!(!AudioDeviceDescription::is_application_loopback_device(
            DEFAULT_DEVICE_ID
        ));
    }
}
