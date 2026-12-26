// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/services/speech/audio_source_consumer.h`.

use chromium_mojom::media::mojo::mojom::audio_data::AudioDataS16;

/// `speech::AudioSourceConsumer`: receives captured audio.
pub trait AudioSourceConsumer {
    /// `AddAudio(buffer)`: passes the captured audio on to the consumer. The
    /// mojom pointer may be null, so the buffer is an `Option`.
    fn add_audio(&self, buffer: Option<AudioDataS16>);

    /// `OnAudioCaptureEnd()`: called when audio capture has been stopped.
    fn on_audio_capture_end(&self);

    /// `OnAudioCaptureError()`: called when an error occurs during capture.
    fn on_audio_capture_error(&self);
}
