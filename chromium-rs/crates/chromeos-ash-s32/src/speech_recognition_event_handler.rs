// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/speech_recognition_event_handler.{h,cc}`.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s6::babel_orca_speech_recognizer::BabelOrcaSpeechRecognizerObserver;
use chromium_base::observers::ObserverList;
use chromium_mojom::media::mojo::mojom::speech_recognition::{
    AsrSwitchResult, LanguageIdentificationEvent, SpeechRecognitionResult,
};

/// `ash::babelorca::SpeechRecognitionEventHandler`. It keeps the source
/// language, and passes each transcript and language event to its observers.
pub struct SpeechRecognitionEventHandler {
    source_language: String,
    observers: ObserverList<RefCell<dyn BabelOrcaSpeechRecognizerObserver>>,
}

impl SpeechRecognitionEventHandler {
    /// The constructor: `source_language` is the language of the transcripts
    /// until a language switch succeeds.
    pub fn new(source_language: &str) -> Self {
        Self {
            source_language: source_language.to_string(),
            observers: ObserverList::default(),
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, obs: &Rc<RefCell<dyn BabelOrcaSpeechRecognizerObserver>>) {
        self.observers.add(obs);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, obs: &Rc<RefCell<dyn BabelOrcaSpeechRecognizerObserver>>) {
        self.observers.remove(obs);
    }

    /// `OnSpeechResult`: a transcript from the recognizer. An empty result is
    /// dropped.
    pub fn on_speech_result(&self, result: Option<&SpeechRecognitionResult>) {
        if let Some(result) = result {
            self.notify_speech_result(result);
        }
    }

    /// `OnLanguageIdentificationEvent`: a language change from the recognizer.
    /// A successful switch changes the source language, and the event goes to
    /// the observers whatever its switch result is.
    pub fn on_language_identification_event(&mut self, event: &LanguageIdentificationEvent) {
        if event.asr_switch_result == Some(AsrSwitchResult::kSwitchSucceeded) {
            self.source_language = event.language.clone();
        }
        // This will make its way back to the live caption controller and bubble,
        // which has its own logic to complete regardless of the value of
        // `event.asr_switch_result`.
        self.notify_language_identification_event(event);
    }

    /// `NotifySpeechResult`.
    fn notify_speech_result(&self, result: &SpeechRecognitionResult) {
        self.observers.notify(|observer| {
            observer
                .borrow_mut()
                .on_transcription_result(result, &self.source_language);
        });
    }

    /// `NotifyLanguageIdentificationEvent`. Each observer gets its own copy of
    /// the event, as in C++ where each one gets a clone.
    fn notify_language_identification_event(&self, event: &LanguageIdentificationEvent) {
        self.observers.notify(|observer| {
            observer
                .borrow_mut()
                .on_language_identification_event(Some(event));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::media::mojo::mojom::speech_recognition::ConfidenceLevel;

    const DEFAULT_LANGUAGE: &str = "en-US";
    const ALTERNATIVE_LANGUAGE: &str = "de-DE";
    const TRANSCRIPT: &str = "hello there.";

    /// What the observer was told, in order.
    #[derive(Debug, PartialEq)]
    enum Call {
        Transcription(SpeechRecognitionResult, String),
        LanguageEvent(Option<LanguageIdentificationEvent>),
    }

    #[derive(Default)]
    struct MockSpeechRecognizerObserver {
        calls: Vec<Call>,
    }

    impl BabelOrcaSpeechRecognizerObserver for MockSpeechRecognizerObserver {
        fn on_transcription_result(
            &mut self,
            result: &SpeechRecognitionResult,
            source_language: &str,
        ) {
            self.calls.push(Call::Transcription(
                result.clone(),
                source_language.to_string(),
            ));
        }

        fn on_language_identification_event(
            &mut self,
            event: Option<&LanguageIdentificationEvent>,
        ) {
            self.calls.push(Call::LanguageEvent(event.cloned()));
        }
    }

    fn observer() -> (
        Rc<RefCell<MockSpeechRecognizerObserver>>,
        Rc<RefCell<dyn BabelOrcaSpeechRecognizerObserver>>,
    ) {
        let concrete = Rc::new(RefCell::new(MockSpeechRecognizerObserver::default()));
        let dynamic: Rc<RefCell<dyn BabelOrcaSpeechRecognizerObserver>> = concrete.clone();
        (concrete, dynamic)
    }

    fn transcript() -> SpeechRecognitionResult {
        SpeechRecognitionResult {
            transcription: TRANSCRIPT.to_string(),
            is_final: true,
            timing_information: None,
        }
    }

    #[test]
    fn will_emit_event_with_pre_conditions() {
        let (mock, dyn_observer) = observer();
        let event_handler = SpeechRecognitionEventHandler::new(DEFAULT_LANGUAGE);
        event_handler.add_observer(&dyn_observer);

        event_handler.on_speech_result(Some(&transcript()));

        assert_eq!(
            mock.borrow().calls,
            vec![Call::Transcription(
                transcript(),
                DEFAULT_LANGUAGE.to_string()
            )]
        );
    }

    #[test]
    fn will_not_emit_event_with_empty_result() {
        let (mock, dyn_observer) = observer();
        let event_handler = SpeechRecognitionEventHandler::new(DEFAULT_LANGUAGE);
        event_handler.add_observer(&dyn_observer);

        event_handler.on_speech_result(None);

        assert!(mock.borrow().calls.is_empty());
    }

    #[test]
    fn will_not_emit_event_after_removing_observer() {
        let (mock, dyn_observer) = observer();
        let event_handler = SpeechRecognitionEventHandler::new(DEFAULT_LANGUAGE);
        event_handler.add_observer(&dyn_observer);

        event_handler.remove_observer(&dyn_observer);
        event_handler.on_speech_result(Some(&transcript()));

        assert!(mock.borrow().calls.is_empty());
    }

    #[test]
    fn changes_source_language_on_language_identification_event() {
        let (mock, dyn_observer) = observer();
        let mut event_handler = SpeechRecognitionEventHandler::new(DEFAULT_LANGUAGE);
        let language_event = LanguageIdentificationEvent {
            language: ALTERNATIVE_LANGUAGE.to_string(),
            confidence_level: ConfidenceLevel::kConfident,
            asr_switch_result: Some(AsrSwitchResult::kSwitchSucceeded),
        };
        event_handler.add_observer(&dyn_observer);

        // Verify default behavior before switching language.
        event_handler.on_speech_result(Some(&transcript()));

        // Simulate id event, ensure that source language changes.
        event_handler.on_language_identification_event(&language_event);
        event_handler.on_speech_result(Some(&transcript()));

        assert_eq!(
            mock.borrow().calls,
            vec![
                Call::Transcription(transcript(), DEFAULT_LANGUAGE.to_string()),
                Call::LanguageEvent(Some(language_event.clone())),
                Call::Transcription(transcript(), ALTERNATIVE_LANGUAGE.to_string()),
            ]
        );
    }

    #[test]
    fn keeps_source_language_when_switch_failed() {
        let (mock, dyn_observer) = observer();
        let mut event_handler = SpeechRecognitionEventHandler::new(DEFAULT_LANGUAGE);
        let language_event = LanguageIdentificationEvent {
            language: ALTERNATIVE_LANGUAGE.to_string(),
            confidence_level: ConfidenceLevel::kConfident,
            asr_switch_result: Some(AsrSwitchResult::kSwitchFailed),
        };
        event_handler.add_observer(&dyn_observer);

        event_handler.on_language_identification_event(&language_event);
        event_handler.on_speech_result(Some(&transcript()));

        assert_eq!(
            mock.borrow().calls,
            vec![
                Call::LanguageEvent(Some(language_event.clone())),
                Call::Transcription(transcript(), DEFAULT_LANGUAGE.to_string()),
            ]
        );
    }
}
