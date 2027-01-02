// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/public/cpp/debug_recording_mojom_traits.{h,cc}`: the
//! `EnumTraits` between `audio::mojom::DebugRecordingStreamType` and
//! `media::AudioDebugRecordingStreamType`.

use chromium_mojom::services::audio::public::mojom::debug_recording::DebugRecordingStreamType;
use media_audio_s2::audio_debug_recording_helper::AudioDebugRecordingStreamType;

/// `EnumTraits<audio::mojom::DebugRecordingStreamType,
/// media::AudioDebugRecordingStreamType>::ToMojom`.
pub fn to_mojom(stream_type: AudioDebugRecordingStreamType) -> DebugRecordingStreamType {
    match stream_type {
        AudioDebugRecordingStreamType::Input => DebugRecordingStreamType::kInput,
        AudioDebugRecordingStreamType::Output => DebugRecordingStreamType::kOutput,
        AudioDebugRecordingStreamType::Loopback => DebugRecordingStreamType::kLoopback,
        AudioDebugRecordingStreamType::VoiceIsolation => DebugRecordingStreamType::kVoiceIsolation,
    }
}

/// `EnumTraits<audio::mojom::DebugRecordingStreamType,
/// media::AudioDebugRecordingStreamType>::FromMojom`.
pub fn from_mojom(stream_type: DebugRecordingStreamType) -> AudioDebugRecordingStreamType {
    match stream_type {
        DebugRecordingStreamType::kInput => AudioDebugRecordingStreamType::Input,
        DebugRecordingStreamType::kOutput => AudioDebugRecordingStreamType::Output,
        DebugRecordingStreamType::kLoopback => AudioDebugRecordingStreamType::Loopback,
        DebugRecordingStreamType::kVoiceIsolation => AudioDebugRecordingStreamType::VoiceIsolation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [AudioDebugRecordingStreamType; 4] = [
        AudioDebugRecordingStreamType::Input,
        AudioDebugRecordingStreamType::Output,
        AudioDebugRecordingStreamType::Loopback,
        AudioDebugRecordingStreamType::VoiceIsolation,
    ];

    #[test]
    fn to_mojom_maps_each_stream_type() {
        assert_eq!(
            to_mojom(AudioDebugRecordingStreamType::Input),
            DebugRecordingStreamType::kInput
        );
        assert_eq!(
            to_mojom(AudioDebugRecordingStreamType::Output),
            DebugRecordingStreamType::kOutput
        );
        assert_eq!(
            to_mojom(AudioDebugRecordingStreamType::Loopback),
            DebugRecordingStreamType::kLoopback
        );
        assert_eq!(
            to_mojom(AudioDebugRecordingStreamType::VoiceIsolation),
            DebugRecordingStreamType::kVoiceIsolation
        );
    }

    #[test]
    fn from_mojom_maps_each_stream_type() {
        assert_eq!(
            from_mojom(DebugRecordingStreamType::kInput),
            AudioDebugRecordingStreamType::Input
        );
        assert_eq!(
            from_mojom(DebugRecordingStreamType::kOutput),
            AudioDebugRecordingStreamType::Output
        );
        assert_eq!(
            from_mojom(DebugRecordingStreamType::kLoopback),
            AudioDebugRecordingStreamType::Loopback
        );
        assert_eq!(
            from_mojom(DebugRecordingStreamType::kVoiceIsolation),
            AudioDebugRecordingStreamType::VoiceIsolation
        );
    }

    #[test]
    fn round_trip_keeps_every_value() {
        for stream_type in ALL {
            assert_eq!(from_mojom(to_mojom(stream_type)), stream_type);
        }
    }

    #[test]
    fn mojom_values_match_the_mojom_file() {
        // The numbers of `debug_recording.mojom`: kInput, kOutput, kLoopback and
        // kVoiceIsolation are 0 to 3, in that order.
        assert_eq!(DebugRecordingStreamType::kInput as i32, 0);
        assert_eq!(DebugRecordingStreamType::kOutput as i32, 1);
        assert_eq!(DebugRecordingStreamType::kLoopback as i32, 2);
        assert_eq!(DebugRecordingStreamType::kVoiceIsolation as i32, 3);
    }
}
