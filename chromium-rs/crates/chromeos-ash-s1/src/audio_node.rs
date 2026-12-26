// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/audio/audio_node.h` and `.cc`.

use std::fmt::Write as _;

/// `NUMBER_OF_VOLUME_STEPS_DEFAULT`.
pub const NUMBER_OF_VOLUME_STEPS_DEFAULT: i32 = 25;

// Audio effect bits from `cras::AudioEffectType` in cros_system_api's
// `dbus/audio/dbus-constants.h`. That header is not in the source tree, so the
// values are written here and need checking against it.
/// `cras::EFFECT_TYPE_NONE`.
pub const EFFECT_TYPE_NONE: u32 = 0;
/// `cras::EFFECT_TYPE_NOISE_CANCELLATION`.
pub const EFFECT_TYPE_NOISE_CANCELLATION: u32 = 1 << 0;
/// `cras::EFFECT_TYPE_HFP_MIC_SR`.
pub const EFFECT_TYPE_HFP_MIC_SR: u32 = 1 << 1;
/// `cras::EFFECT_TYPE_STYLE_TRANSFER`.
pub const EFFECT_TYPE_STYLE_TRANSFER: u32 = 1 << 2;
/// `cras::EFFECT_TYPE_BEAMFORMING`.
pub const EFFECT_TYPE_BEAMFORMING: u32 = 1 << 3;

/// `ash::AudioNode`, the audio node as CRAS reports it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioNode {
    pub is_input: bool,
    pub id: u64,
    pub has_v2_stable_device_id: bool,
    pub stable_device_id_v1: u64,
    pub stable_device_id_v2: u64,
    pub device_name: String,
    pub r#type: String,
    pub name: String,
    pub active: bool,
    /// Time that the node was plugged in.
    pub plugged_time: u64,
    /// Max supported channel count of the device for the node.
    pub max_supported_channels: u32,
    /// Bit-wise audio effect support information.
    pub audio_effect: u32,
    /// The number of volume steps that can be adjusted for the node.
    /// Mainly used to calculate the percentage of playback volume change.
    /// e.g. number_of_volume_steps=25 volume will change 4% (100%/25=4%) for one
    /// volume change event. If this value is set to 0, indicates that the value
    /// for this node is invalid. Currently all input nodes this value is invalid
    /// (0), all output nodes should get a valid number (>0) if output nodes
    /// somehow get a number_of_volume_steps <=0, use 25 as default value.
    pub number_of_volume_steps: i32,
}

/// `AudioNodeList`.
pub type AudioNodeList = Vec<AudioNode>;

impl AudioNode {
    /// The constructor with all fields. A non-input node with at most 0 volume
    /// steps gets `NUMBER_OF_VOLUME_STEPS_DEFAULT`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        is_input: bool,
        id: u64,
        has_v2_stable_device_id: bool,
        stable_device_id_v1: u64,
        stable_device_id_v2: u64,
        device_name: String,
        r#type: String,
        name: String,
        active: bool,
        plugged_time: u64,
        max_supported_channels: u32,
        audio_effect: u32,
        number_of_volume_steps: i32,
    ) -> Self {
        debug_assert!(
            audio_effect
                & !(EFFECT_TYPE_NOISE_CANCELLATION
                    | EFFECT_TYPE_HFP_MIC_SR
                    | EFFECT_TYPE_STYLE_TRANSFER)
                == 0
        );
        let number_of_volume_steps = if !is_input && number_of_volume_steps <= 0 {
            NUMBER_OF_VOLUME_STEPS_DEFAULT
        } else {
            number_of_volume_steps
        };
        Self {
            is_input,
            id,
            has_v2_stable_device_id,
            stable_device_id_v1,
            stable_device_id_v2,
            device_name,
            r#type,
            name,
            active,
            plugged_time,
            max_supported_channels,
            audio_effect,
            number_of_volume_steps,
        }
    }

    /// `AudioNode::ToString`. The pieces are joined exactly as in C++, so some
    /// have no space between them.
    pub fn to_string_repr(&self) -> String {
        let mut result = String::new();
        let _ = write!(result, "is_input = {} ", bool_text(self.is_input));
        let _ = write!(result, "id = 0x{:x} ", self.id);
        let _ = write!(
            result,
            "stable_device_id_version = {}",
            self.stable_device_id_version()
        );
        let _ = write!(
            result,
            "stable_device_id_v1 = 0x{:x} ",
            self.stable_device_id_v1
        );
        let _ = write!(
            result,
            "stable_device_id_v2 = 0x{:x} ",
            self.stable_device_id_v2
        );
        let _ = write!(result, "device_name = {} ", c_str_text(&self.device_name));
        let _ = write!(result, "type = {} ", c_str_text(&self.r#type));
        let _ = write!(result, "name = {} ", c_str_text(&self.name));
        let _ = write!(result, "active = {} ", bool_text(self.active));
        let _ = write!(result, "plugged_time= {} ", self.plugged_time);
        let _ = write!(
            result,
            "max_supported_channels= {} ",
            self.max_supported_channels
        );
        let _ = write!(result, "audio_effect = 0x{:x} ", self.audio_effect);
        let _ = write!(
            result,
            "number_of_volume_steps= {}",
            self.number_of_volume_steps
        );
        result
    }

    /// `AudioNode::StableDeviceIdVersion`.
    pub fn stable_device_id_version(&self) -> i32 {
        if self.has_v2_stable_device_id {
            2
        } else {
            1
        }
    }

    /// `AudioNode::StableDeviceId`.
    pub fn stable_device_id(&self) -> u64 {
        if self.has_v2_stable_device_id {
            self.stable_device_id_v2
        } else {
            self.stable_device_id_v1
        }
    }
}

/// Text for a C++ `bool` printed with `"true" : "false"`.
pub(crate) fn bool_text(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// The text that a C++ `%s` conversion of `std::string::c_str()` prints: it
/// ends at the first NUL byte.
pub(crate) fn c_str_text(text: &str) -> &str {
    text.split('\0').next().unwrap_or("")
}
