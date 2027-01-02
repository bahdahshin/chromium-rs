// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/speech/speech_recognition_engine.h and
//! speech_recognition_engine.cc.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::media::mojo::mojom::speech_recognition_error::SpeechRecognitionError;
use chromium_mojom::media::mojo::mojom::speech_recognition_recognition_context::SpeechRecognitionRecognitionContext;
use chromium_mojom::media::mojo::mojom::speech_recognition_result::WebSpeechRecognitionResult;
use components_speech_s1::audio_buffer::AudioChunk;
use media_base_s1::audio_parameters::AudioParameters;

/// Receives the output of a speech recognition engine, as
/// `SpeechRecognitionEngine::Delegate` does in C++.
pub trait SpeechRecognitionEngineDelegate {
    /// Called whenever a result is retrieved.
    fn on_speech_recognition_engine_results(&mut self, results: &[WebSpeechRecognitionResult]);

    fn on_speech_recognition_engine_end_of_utterance(&mut self);

    fn on_speech_recognition_engine_error(&mut self, error: &SpeechRecognitionError);
}

/// The state that every speech recognition engine has: the delegate and the
/// audio parameters.
///
/// The delegate is not owned by the engine, as in C++. It is held weakly, so
/// the engine does not keep it alive, and a delegate that has been dropped is
/// treated as absent.
#[derive(Default)]
pub struct SpeechRecognitionEngineBase {
    delegate: Option<Weak<RefCell<dyn SpeechRecognitionEngineDelegate>>>,
    audio_parameters: AudioParameters,
}

impl SpeechRecognitionEngineBase {
    /// Creates a base with no delegate and default audio parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the delegate, if it is set and still alive.
    pub fn delegate(&self) -> Option<Rc<RefCell<dyn SpeechRecognitionEngineDelegate>>> {
        self.delegate.as_ref().and_then(Weak::upgrade)
    }

    /// Sets the delegate. Detached from the constructor, for lazy dependency
    /// injection.
    pub fn set_delegate(
        &mut self,
        delegate: Option<Weak<RefCell<dyn SpeechRecognitionEngineDelegate>>>,
    ) {
        self.delegate = delegate;
    }

    /// The audio parameters set with `set_audio_parameters`.
    pub fn audio_parameters(&self) -> &AudioParameters {
        &self.audio_parameters
    }
}

/// The interface for any speech recognition engine, local or network.
///
/// The expected call sequence is:
/// - `start_recognition` is mandatory at the beginning of a recognition.
/// - `take_audio_chunk` for every audio chunk pushed.
/// - `audio_chunks_ended` finalizes the audio stream. It is omitted in case
///   of errors.
/// - `end_recognition` is mandatory at the end of a recognition, even on
///   errors.
///
/// `update_recognition_context` can be called anywhere after
/// `start_recognition` and before `end_recognition`. No delegate callbacks are
/// made before `start_recognition` or after `end_recognition`.
pub trait SpeechRecognitionEngine {
    /// The shared state of the engine.
    fn base(&self) -> &SpeechRecognitionEngineBase;

    /// The shared state of the engine, for changes.
    fn base_mut(&mut self) -> &mut SpeechRecognitionEngineBase;

    fn start_recognition(&mut self);

    fn update_recognition_context(
        &mut self,
        recognition_context: &SpeechRecognitionRecognitionContext,
    );

    fn end_recognition(&mut self);

    fn take_audio_chunk(&mut self, data: &AudioChunk);

    fn audio_chunks_ended(&mut self);

    fn get_desired_audio_chunk_duration_ms(&self) -> i32;

    /// Returns whether the recognizer should enforce no-speech and silence
    /// timeouts during continuous recognition.
    fn uses_continuous_silence_timeouts(&self) -> bool {
        true
    }

    fn set_audio_parameters(&mut self, audio_parameters: AudioParameters) {
        self.base_mut().audio_parameters = audio_parameters;
    }

    /// Sets the delegate. Detached from the constructor, for lazy dependency
    /// injection.
    fn set_delegate(
        &mut self,
        delegate: Option<Weak<RefCell<dyn SpeechRecognitionEngineDelegate>>>,
    ) {
        self.base_mut().set_delegate(delegate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Engine {
        base: SpeechRecognitionEngineBase,
    }

    impl SpeechRecognitionEngine for Engine {
        fn base(&self) -> &SpeechRecognitionEngineBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut SpeechRecognitionEngineBase {
            &mut self.base
        }
        fn start_recognition(&mut self) {}
        fn update_recognition_context(&mut self, _context: &SpeechRecognitionRecognitionContext) {}
        fn end_recognition(&mut self) {}
        fn take_audio_chunk(&mut self, _data: &AudioChunk) {}
        fn audio_chunks_ended(&mut self) {}
        fn get_desired_audio_chunk_duration_ms(&self) -> i32 {
            100
        }
    }

    #[test]
    fn continuous_silence_timeouts_are_used_by_default() {
        let engine = Engine {
            base: SpeechRecognitionEngineBase::new(),
        };
        assert!(engine.uses_continuous_silence_timeouts());
        assert_eq!(engine.get_desired_audio_chunk_duration_ms(), 100);
        assert!(engine.base().delegate().is_none());
    }

    #[test]
    fn set_audio_parameters_stores_them() {
        let mut engine = Engine {
            base: SpeechRecognitionEngineBase::new(),
        };
        let params = AudioParameters::default();
        let expected = format!("{params:?}");
        engine.set_audio_parameters(params);
        assert_eq!(format!("{:?}", engine.base().audio_parameters()), expected);
    }
}
