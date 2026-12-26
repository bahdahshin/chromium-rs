// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_device.h` and `.cc`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::audio_node::{bool_text, c_str_text, AudioNode};

/// `ash::AudioDeviceType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AudioDeviceType {
    Headphone,
    Mic,
    Usb,
    Bluetooth,
    BluetoothNbMic,
    Hdmi,
    InternalSpeaker,
    InternalMic,
    FrontMic,
    RearMic,
    KeyboardMic,
    Hotword,
    Lineout,
    PostMixLoopback,
    PostDspLoopback,
    AlsaLoopback,
    #[default]
    Other,
}

/// `AudioDeviceType::kMaxValue`.
pub const AUDIO_DEVICE_TYPE_MAX_VALUE: AudioDeviceType = AudioDeviceType::Other;

/// `kUserPriorityNone`.
pub const USER_PRIORITY_NONE: u32 = 0;
/// `kUserPriorityMin`.
pub const USER_PRIORITY_MIN: u32 = 1;

/// `ash::AudioDevice`, an audio device as the audio code sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioDevice {
    pub is_input: bool,
    /// Id of this audio device. The legacy `id` is assigned to be unique every
    /// time each device got plugged, so that the same physical device will have
    /// a different id after unplug then re-plug.
    /// The `stable_device_id` is designed to be persistent across system reboot
    /// and plug/unplug for the same physical device. It is guaranteed that
    /// different type of hardware has different `stable_device_id`, but not
    /// guaranteed to be different between the same kind of audio device, e.g
    /// USB headset. `id` and `stable_device_id` can be used together to achieve
    /// various goals.
    /// Because algorithm used to determine `stable_device_id` changed in system
    /// code, `stable_device_id_version` and `deprecated_stable_device_id` have
    /// been introduced - to ensure backward compatibility until persisted
    /// references to stable device ID have been updated where needed.
    /// `stable_device_id_version` is the version of stable device ID set in
    /// `stable_device_id`. If version is set to 2, `deprecated_stable_device_id`
    /// will contain deprecated, v1 stable device id version.
    pub id: u64,
    pub stable_device_id_version: i32,
    pub stable_device_id: u64,
    pub deprecated_stable_device_id: u64,
    pub display_name: String,
    pub device_name: String,
    pub r#type: AudioDeviceType,
    pub priority: u8,
    pub active: bool,
    pub plugged_time: u64,
    pub max_supported_channels: u32,
    pub audio_effect: u32,
    pub number_of_volume_steps: i32,
    /// The larger value means the higher priority.
    pub user_priority: u32,
}

/// `AudioDeviceList`.
pub type AudioDeviceList = Vec<AudioDevice>;
/// `AudioDeviceMap`.
pub type AudioDeviceMap = BTreeMap<u64, AudioDevice>;

impl Default for AudioDevice {
    fn default() -> Self {
        Self {
            is_input: false,
            id: 0,
            stable_device_id_version: 0,
            stable_device_id: 0,
            deprecated_stable_device_id: 0,
            display_name: String::new(),
            device_name: String::new(),
            r#type: AudioDeviceType::Other,
            priority: 0,
            active: false,
            plugged_time: 0,
            max_supported_channels: 0,
            audio_effect: 0,
            number_of_volume_steps: 0,
            user_priority: USER_PRIORITY_NONE,
        }
    }
}

/// `GetDevicePriority`. The input flag is not used, as in C++.
fn get_device_priority(device_type: AudioDeviceType, _is_input: bool) -> u8 {
    match device_type {
        AudioDeviceType::Headphone
        | AudioDeviceType::Lineout
        | AudioDeviceType::Mic
        | AudioDeviceType::Usb
        | AudioDeviceType::Bluetooth => 3,
        AudioDeviceType::Hdmi => 2,
        AudioDeviceType::InternalSpeaker
        | AudioDeviceType::InternalMic
        | AudioDeviceType::FrontMic => 1,
        // Lower the priority of bluetooth mic to prevent unexpected bad experience
        // to user because of bluetooth audio profile switching. Make priority to
        // zero so this mic will never be automatically chosen.
        // Rear mic should have priority lower than front mic to prevent poor
        // quality input caused by accidental selecting to rear side mic.
        AudioDeviceType::BluetoothNbMic
        | AudioDeviceType::RearMic
        | AudioDeviceType::KeyboardMic
        | AudioDeviceType::Hotword
        | AudioDeviceType::PostMixLoopback
        | AudioDeviceType::PostDspLoopback
        | AudioDeviceType::AlsaLoopback
        | AudioDeviceType::Other => 0,
    }
}

impl AudioDevice {
    /// `AudioDevice::GetTypeString`. Converts the type to the string sent via
    /// D-Bus.
    pub fn get_type_string(device_type: AudioDeviceType) -> String {
        let text = match device_type {
            AudioDeviceType::Headphone => "HEADPHONE",
            AudioDeviceType::Mic => "MIC",
            AudioDeviceType::Usb => "USB",
            AudioDeviceType::Bluetooth => "BLUETOOTH",
            AudioDeviceType::BluetoothNbMic => "BLUETOOTH_NB_MIC",
            AudioDeviceType::Hdmi => "HDMI",
            AudioDeviceType::InternalSpeaker => "INTERNAL_SPEAKER",
            AudioDeviceType::InternalMic => "INTERNAL_MIC",
            AudioDeviceType::FrontMic => "FRONT_MIC",
            AudioDeviceType::RearMic => "REAR_MIC",
            AudioDeviceType::KeyboardMic => "KEYBOARD_MIC",
            AudioDeviceType::Hotword => "HOTWORD",
            AudioDeviceType::Lineout => "LINEOUT",
            AudioDeviceType::PostMixLoopback => "POST_MIX_LOOPBACK",
            AudioDeviceType::PostDspLoopback => "POST_DSP_LOOPBACK",
            AudioDeviceType::AlsaLoopback => "ALSA_LOOPBACK",
            AudioDeviceType::Other => "OTHER",
        };
        text.to_string()
    }

    /// `AudioDevice::GetAudioType`. The first rule that matches a substring of
    /// the D-Bus type string wins, in the order of the C++ chain.
    pub fn get_audio_type(node_type: &str) -> AudioDeviceType {
        if node_type.contains("HEADPHONE") {
            AudioDeviceType::Headphone
        } else if node_type.contains("INTERNAL_MIC") {
            AudioDeviceType::InternalMic
        } else if node_type.contains("FRONT_MIC") {
            AudioDeviceType::FrontMic
        } else if node_type.contains("REAR_MIC") {
            AudioDeviceType::RearMic
        } else if node_type.contains("KEYBOARD_MIC") {
            AudioDeviceType::KeyboardMic
        } else if node_type.contains("BLUETOOTH_NB_MIC") {
            AudioDeviceType::BluetoothNbMic
        } else if node_type.contains("MIC") {
            AudioDeviceType::Mic
        } else if node_type.contains("USB") {
            AudioDeviceType::Usb
        } else if node_type.contains("BLUETOOTH") {
            AudioDeviceType::Bluetooth
        } else if node_type.contains("HDMI") {
            AudioDeviceType::Hdmi
        } else if node_type.contains("INTERNAL_SPEAKER") {
            AudioDeviceType::InternalSpeaker
        } else if node_type.contains("AOKR") {
            // Remove the 'AOKR' matching line after CRAS switches
            // node type naming to 'HOTWORD'.
            AudioDeviceType::Hotword
        } else if node_type.contains("HOTWORD") {
            AudioDeviceType::Hotword
        } else if node_type.contains("LINEOUT") {
            AudioDeviceType::Lineout
        } else if node_type.contains("POST_MIX_LOOPBACK") {
            AudioDeviceType::PostMixLoopback
        } else if node_type.contains("POST_DSP_LOOPBACK") {
            AudioDeviceType::PostDspLoopback
        } else if node_type.contains("ALSA_LOOPBACK") {
            AudioDeviceType::AlsaLoopback
        } else {
            AudioDeviceType::Other
        }
    }

    /// `AudioDevice::AudioDevice(const AudioNode&)`.
    pub fn from_node(node: &AudioNode) -> Self {
        let stable_device_id_version = node.stable_device_id_version();
        let device_type = Self::get_audio_type(&node.r#type);
        let display_name = if !node.name.is_empty() && node.name != "(default)" {
            node.name.clone()
        } else {
            node.device_name.clone()
        };
        Self {
            is_input: node.is_input,
            id: node.id,
            stable_device_id_version,
            stable_device_id: node.stable_device_id(),
            deprecated_stable_device_id: if stable_device_id_version == 2 {
                node.stable_device_id_v1
            } else {
                0
            },
            display_name,
            device_name: node.device_name.clone(),
            r#type: device_type,
            priority: get_device_priority(device_type, node.is_input),
            active: node.active,
            plugged_time: node.plugged_time,
            max_supported_channels: node.max_supported_channels,
            audio_effect: node.audio_effect,
            number_of_volume_steps: node.number_of_volume_steps,
            user_priority: USER_PRIORITY_NONE,
        }
    }

    /// `AudioDevice::ToString`.
    pub fn to_string_repr(&self) -> String {
        if self.stable_device_id_version == 0 {
            return "Null device".to_string();
        }
        let mut result = String::new();
        let _ = write!(result, "is_input = {} ", bool_text(self.is_input));
        let _ = write!(result, "id = 0x{:x} ", self.id);
        let _ = write!(
            result,
            "stable_device_id_version = {}",
            self.stable_device_id_version
        );
        let _ = write!(result, "stable_device_id = 0x{:x} ", self.stable_device_id);
        let _ = write!(
            result,
            "deprecated_stable_device_id = 0x{:x} ",
            self.deprecated_stable_device_id
        );
        let _ = write!(result, "display_name = {} ", c_str_text(&self.display_name));
        let _ = write!(result, "device_name = {} ", c_str_text(&self.device_name));
        let _ = write!(result, "type = {} ", Self::get_type_string(self.r#type));
        let _ = write!(result, "priority = {} ", self.priority);
        let _ = write!(result, "user_priority = {} ", self.user_priority);
        let _ = write!(result, "active = {} ", bool_text(self.active));
        let _ = write!(result, "plugged_time = {} ", self.plugged_time);
        let _ = write!(
            result,
            "max_supported_channels = {} ",
            self.max_supported_channels
        );
        let _ = write!(result, "audio_effect = {} ", self.audio_effect);
        let _ = write!(
            result,
            "number_of_volume_steps = {} ",
            self.number_of_volume_steps
        );
        result
    }

    /// Indicates that an input or output audio device is for simple usage like
    /// playback or recording for user. In contrast, audio device such as
    /// loopback, always on keyword recognition (HOTWORD), and keyboard mic are
    /// not for simple usage.
    /// One special case is ALSA loopback device, which will only exist under
    /// testing, and we want it visible to users for e2e tests.
    pub fn is_for_simple_usage(&self) -> bool {
        matches!(
            self.r#type,
            AudioDeviceType::Headphone
                | AudioDeviceType::InternalMic
                | AudioDeviceType::FrontMic
                | AudioDeviceType::RearMic
                | AudioDeviceType::Mic
                | AudioDeviceType::Usb
                | AudioDeviceType::Bluetooth
                | AudioDeviceType::BluetoothNbMic
                | AudioDeviceType::Hdmi
                | AudioDeviceType::InternalSpeaker
                | AudioDeviceType::Lineout
                | AudioDeviceType::AlsaLoopback
        )
    }

    /// Indicates if a device has privilege. System will automatically
    /// activate those devices when they are connected, disregarding previously
    /// saved user preferences. In other words, having privilege overrides the
    /// priority stored in user preferences.
    pub fn has_privilege(&self) -> bool {
        matches!(
            self.r#type,
            AudioDeviceType::Headphone
                | AudioDeviceType::Mic
                | AudioDeviceType::Bluetooth
                | AudioDeviceType::BluetoothNbMic
        )
    }

    /// `AudioDevice::IsExternalDevice`.
    pub fn is_external_device(&self) -> bool {
        if !self.is_for_simple_usage() {
            return false;
        }
        if self.is_input {
            !self.is_internal_mic()
        } else {
            !self.is_internal_speaker()
        }
    }

    /// `AudioDevice::IsInternalMic`.
    pub fn is_internal_mic(&self) -> bool {
        matches!(
            self.r#type,
            AudioDeviceType::InternalMic | AudioDeviceType::FrontMic | AudioDeviceType::RearMic
        )
    }

    /// `AudioDevice::IsInternalSpeaker`.
    pub fn is_internal_speaker(&self) -> bool {
        self.r#type == AudioDeviceType::InternalSpeaker
    }
}

/// `LessBuiltInPriority`: lower built-in priority first, then earlier plug time.
pub fn less_built_in_priority(a: &AudioDevice, b: &AudioDevice) -> bool {
    if a.priority < b.priority {
        true
    } else if b.priority < a.priority {
        false
    } else {
        a.plugged_time < b.plugged_time
    }
}

/// `LessUserPriority`: lower user priority first, then the built-in order.
pub fn less_user_priority(a: &AudioDevice, b: &AudioDevice) -> bool {
    if a.user_priority < b.user_priority {
        true
    } else if b.user_priority < a.user_priority {
        false
    } else {
        less_built_in_priority(a, b)
    }
}

/// `AudioDeviceCompare`, the ordering used for sets and maps of devices.
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioDeviceCompare;

impl AudioDeviceCompare {
    /// `AudioDeviceCompare::operator()`.
    pub fn compare(&self, a: &AudioDevice, b: &AudioDevice) -> bool {
        less_user_priority(a, b)
    }
}
