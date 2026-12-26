// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/enhanced_network_tts/enhanced_network_tts_constants.h`.

/// The max size of a response: 5 MB, to leave a buffer. An mp3 file at 32 kbps
/// takes about 240 KB per minute of audio.
pub const ENHANCED_NETWORK_TTS_MAX_RESPONSE_SIZE: usize = 5 * 1024 * 1024;

/// The max speech rate.
pub const MAX_RATE: f32 = 4.0;

/// The min speech rate.
pub const MIN_RATE: f32 = 0.3;

/// The HTTP request header in which the API key is sent.
pub const GOOG_API_KEY_HEADER: &str = "X-Goog-Api-Key";

/// The server URL of the ReadAloud API.
pub const READ_ALOUD_SERVER_URL: &str =
    "https://readaloud.googleapis.com//v1:generateAudioDocStream";

/// The upload type of the network request.
pub const NETWORK_REQUEST_UPLOAD_TYPE: &str = "application/json";

pub const DEFAULT_VOICE_KEY: &str = "default_voice";
pub const LANGUAGE_KEY: &str = "language";
pub const SELECTION_KEY: &str = "selection";
pub const CRITERIA_KEY: &str = "criteria";
pub const TEXT_PARTS_PATH: &str = "text.text_parts";
pub const SPEECH_FACTOR_PATH: &str = "advanced_options.audio_generation_options.speed_factor";
pub const FORCE_LANGUAGE_PATH: &str = "advanced_options.force_language";
pub const VOICE_CRITERIA_AND_SELECTIONS_PATH: &str = "voice_settings.voice_criteria_and_selections";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limits_are_ordered() {
        const { assert!(MIN_RATE < MAX_RATE) };
        assert_eq!(5 * 1024 * 1024, ENHANCED_NETWORK_TTS_MAX_RESPONSE_SIZE);
    }
}
