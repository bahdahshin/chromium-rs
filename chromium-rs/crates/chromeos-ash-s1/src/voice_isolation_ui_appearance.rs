// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/audio/voice_isolation_ui_appearance.h`
//! and `.cc`.

use std::fmt::Write as _;

use crate::audio_node::{
    bool_text, EFFECT_TYPE_BEAMFORMING, EFFECT_TYPE_HFP_MIC_SR, EFFECT_TYPE_NOISE_CANCELLATION,
    EFFECT_TYPE_STYLE_TRANSFER,
};

/// `ash::VoiceIsolationUIAppearance`. The effect fields hold `cras::AudioEffectType`
/// values, and `effect_mode_options` is a set of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoiceIsolationUIAppearance {
    pub toggle_type: u32,
    pub effect_mode_options: u32,
    pub show_effect_fallback_message: bool,
}

/// `AudioEffectTypesToString`. Names of the set bits, each followed by a space.
/// Bits that are not known are left out.
pub fn audio_effect_types_to_string(types: u32) -> String {
    if types == 0 {
        return "NONE".to_string();
    }
    let mut result = String::new();
    if types & EFFECT_TYPE_NOISE_CANCELLATION != 0 {
        let _ = write!(result, "NOISE_CANCELLATION ");
    }
    if types & EFFECT_TYPE_HFP_MIC_SR != 0 {
        let _ = write!(result, "HFP_MIC_SR ");
    }
    if types & EFFECT_TYPE_STYLE_TRANSFER != 0 {
        let _ = write!(result, "STYLE_TRANSFER ");
    }
    if types & EFFECT_TYPE_BEAMFORMING != 0 {
        let _ = write!(result, "BEAMFORMING ");
    }
    result
}

/// `AudioEffectTypeToString`.
pub fn audio_effect_type_to_string(effect_type: u32) -> String {
    audio_effect_types_to_string(effect_type)
}

impl VoiceIsolationUIAppearance {
    /// The constructor with all fields.
    pub fn new(
        toggle_type: u32,
        effect_mode_options: u32,
        show_effect_fallback_message: bool,
    ) -> Self {
        Self {
            toggle_type,
            effect_mode_options,
            show_effect_fallback_message,
        }
    }

    /// `VoiceIsolationUIAppearance::ToString`.
    pub fn to_string_repr(&self) -> String {
        let mut result = String::new();
        let _ = write!(
            result,
            "toggle_type = {} ",
            audio_effect_type_to_string(self.toggle_type)
        );
        let _ = write!(
            result,
            "effect_mode_options = {} ",
            audio_effect_types_to_string(self.effect_mode_options)
        );
        let _ = write!(
            result,
            "show_effect_fallback_message = {} ",
            bool_text(self.show_effect_fallback_message)
        );
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_node::{
        EFFECT_TYPE_BEAMFORMING, EFFECT_TYPE_NOISE_CANCELLATION, EFFECT_TYPE_STYLE_TRANSFER,
    };

    #[test]
    fn equal() {
        let a1 = VoiceIsolationUIAppearance::new(
            EFFECT_TYPE_STYLE_TRANSFER,
            EFFECT_TYPE_STYLE_TRANSFER | EFFECT_TYPE_BEAMFORMING,
            true,
        );
        let mut a2 = a1;
        assert_eq!(a1, a2);
        a2.toggle_type = EFFECT_TYPE_NOISE_CANCELLATION;
        assert_ne!(a1, a2);
    }

    #[test]
    fn to_string() {
        let appearance = VoiceIsolationUIAppearance::new(
            EFFECT_TYPE_STYLE_TRANSFER,
            EFFECT_TYPE_STYLE_TRANSFER | EFFECT_TYPE_BEAMFORMING,
            true,
        );
        let text = appearance.to_string_repr();
        let toggle_pos = text.find("toggle_type");
        let effect_mode_options_pos = text.find("effect_mode_options");
        let show_effect_fallback_message_pos = text.find("show_effect_fallback_message");
        assert!(toggle_pos.is_some());
        assert!(effect_mode_options_pos.is_some());
        assert!(show_effect_fallback_message_pos.is_some());
        let (Some(toggle), Some(options), Some(show)) = (
            toggle_pos,
            effect_mode_options_pos,
            show_effect_fallback_message_pos,
        ) else {
            return;
        };
        let toggle_type_str = text.get(toggle..options).unwrap_or_default();
        assert!(toggle_type_str.contains("STYLE_TRANSFER"));
        let effect_mode_options_str = text.get(options..show).unwrap_or_default();
        assert!(effect_mode_options_str.contains("STYLE_TRANSFER"));
        assert!(effect_mode_options_str.contains("BEAMFORMING"));
        assert!(text.contains("toggle_type"));
    }
}
