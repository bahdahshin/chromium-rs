// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/speech_recognition_event_listener.h`.
//!
//! The C++ class is an interface with nine pure virtual methods, which the
//! speech recognition manager calls for each session.

use chromium_mojom::media::mojo::mojom::speech_recognition_error::SpeechRecognitionError;
use chromium_mojom::media::mojo::mojom::speech_recognition_result::WebSpeechRecognitionResult;

/// `content::SpeechRecognitionEventListener`.
pub trait SpeechRecognitionEventListener {
    fn on_recognition_start(&mut self, session_id: i32);

    fn on_audio_start(&mut self, session_id: i32);

    fn on_sound_start(&mut self, session_id: i32);

    fn on_sound_end(&mut self, session_id: i32);

    fn on_audio_end(&mut self, session_id: i32);

    fn on_recognition_results(&mut self, session_id: i32, results: &[WebSpeechRecognitionResult]);

    fn on_recognition_error(&mut self, session_id: i32, error: &SpeechRecognitionError);

    fn on_audio_levels_change(&mut self, session_id: i32, volume: f32, noise_volume: f32);

    fn on_recognition_end(&mut self, session_id: i32);
}
