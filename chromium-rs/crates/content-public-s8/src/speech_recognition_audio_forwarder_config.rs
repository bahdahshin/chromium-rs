// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/speech_recognition_audio_forwarder_config.{h,cc}`.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::media::mojo::mojom::speech_recognition_audio_forwarder::SpeechRecognitionAudioForwarder;

/// `content::SpeechRecognitionAudioForwarderConfig`: where the audio of a
/// session comes from, and its format.
///
/// The C++ copy constructor takes the pipe of the other object (`PassPipe`),
/// so it is `take_from`. After it the receiver of `other` is `None`.
#[derive(Debug)]
pub struct SpeechRecognitionAudioForwarderConfig {
    /// The pipe that the audio forwarder is bound to. `None` after the pipe is
    /// passed on.
    pub audio_forwarder: Option<PendingReceiver<dyn SpeechRecognitionAudioForwarder>>,
    pub channel_count: i32,
    pub sample_rate: i32,
}

impl SpeechRecognitionAudioForwarderConfig {
    pub fn new(
        audio_forwarder: PendingReceiver<dyn SpeechRecognitionAudioForwarder>,
        channel_count: i32,
        sample_rate: i32,
    ) -> Self {
        Self {
            audio_forwarder: Some(audio_forwarder),
            channel_count,
            sample_rate,
        }
    }

    /// The copy constructor from a non-const reference: passes the pipe of
    /// `other` to the new object.
    pub fn take_from(other: &mut Self) -> Self {
        Self {
            audio_forwarder: other.audio_forwarder.take(),
            channel_count: other.channel_count,
            sample_rate: other.sample_rate,
        }
    }
}
