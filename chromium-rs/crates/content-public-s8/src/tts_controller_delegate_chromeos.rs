// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/tts_controller_delegate_chromeos.{h,cc}`:
//! the delegate that chooses the voices of the text-to-speech controller on
//! ChromeOS.
//!
//! `TtsUtterance` is in another slice, so it is an associated type.

/// `TtsControllerDelegate::PreferredVoiceId`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreferredVoiceId {
    pub name: String,
    pub id: String,
}

impl PreferredVoiceId {
    pub fn new(name: String, id: String) -> Self {
        Self { name, id }
    }
}

/// `TtsControllerDelegate::PreferredVoiceIds`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreferredVoiceIds {
    pub lang_voice_id: Option<PreferredVoiceId>,
    pub locale_voice_id: Option<PreferredVoiceId>,
    pub any_locale_voice_id: Option<PreferredVoiceId>,
}

/// `content::TtsControllerDelegate`.
pub trait TtsControllerDelegate {
    /// `content::TtsUtterance`.
    type Utterance: ?Sized;

    /// `GetPreferredVoiceIdsForUtterance`. `None` where the C++ returns a null
    /// pointer.
    fn get_preferred_voice_ids_for_utterance(
        &self,
        utterance: &Self::Utterance,
    ) -> Option<Box<PreferredVoiceIds>>;

    /// `UpdateUtteranceDefaultsFromPrefs`: changes the rate, pitch and volume.
    fn update_utterance_defaults_from_prefs(
        &self,
        utterance: &Self::Utterance,
        rate: &mut f64,
        pitch: &mut f64,
        volume: &mut f64,
    );

    /// `IsFallbackEngine`: false by default.
    fn is_fallback_engine(&self, _engine_id: &str) -> bool {
        false
    }
}
