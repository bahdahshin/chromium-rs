// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/audio/volume_state.h` and `.cc`.

use std::fmt::Write as _;

use crate::audio_node::bool_text;

/// `ash::VolumeState`, the volume and mute state of the audio device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VolumeState {
    pub output_volume: i32,
    pub output_system_mute: bool,
    pub input_gain: i32,
    pub input_mute: bool,
    pub output_user_mute: bool,
}

impl VolumeState {
    /// `VolumeState::ToString`.
    pub fn to_string_repr(&self) -> String {
        let mut result = String::new();
        let _ = write!(result, "output_volume = {} ", self.output_volume);
        let _ = write!(
            result,
            "output_system_mute = {} ",
            bool_text(self.output_system_mute)
        );
        let _ = write!(result, "input_gain = {} ", self.input_gain);
        let _ = write!(result, "input_mute = {} ", bool_text(self.input_mute));
        let _ = write!(
            result,
            "output_user_mute = {} ",
            bool_text(self.output_user_mute)
        );
        result
    }
}
