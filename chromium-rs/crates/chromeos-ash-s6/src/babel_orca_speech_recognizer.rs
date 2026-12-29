// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/babel_orca_speech_recognizer.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use chromium_mojom::media::mojo::mojom::speech_recognition::{
    LanguageIdentificationEvent, SpeechRecognitionResult,
};

/// `ash::babelorca::BabelOrcaSpeechRecognizer::Observer`.
pub trait BabelOrcaSpeechRecognizerObserver {
    /// `OnTranscriptionResult`.
    fn on_transcription_result(&mut self, result: &SpeechRecognitionResult, source_language: &str);

    /// `OnLanguageIdentificationEvent`. `event` is null in C++ when the
    /// pointer is null, so it is an `Option` here.
    fn on_language_identification_event(&mut self, event: Option<&LanguageIdentificationEvent>);
}

/// `ash::babelorca::BabelOrcaSpeechRecognizer`.
pub trait BabelOrcaSpeechRecognizer {
    /// `Start()`.
    fn start(&mut self);

    /// `Stop()`.
    fn stop(&mut self);

    /// `AddObserver(Observer*)`.
    fn add_observer(
        &mut self,
        obs: std::rc::Weak<std::cell::RefCell<dyn BabelOrcaSpeechRecognizerObserver>>,
    );

    /// `RemoveObserver(Observer*)`.
    fn remove_observer(
        &mut self,
        obs: &std::rc::Rc<std::cell::RefCell<dyn BabelOrcaSpeechRecognizerObserver>>,
    );
}
