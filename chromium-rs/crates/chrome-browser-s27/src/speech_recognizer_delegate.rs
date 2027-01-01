// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/speech/speech_recognizer_delegate.h`. The header has
//! no `.cc` file. It holds the status enum and the delegate interface.

use chromium_mojom::media::mojo::mojom::speech_recognition::LanguageIdentificationEvent;
use media_mojo_s1::speech_recognition_result::SpeechRecognitionResult;

/// `SpeechRecognizerStatus`. The values are in the order of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechRecognizerStatus {
    /// Speech recognition is off.
    Off = 0,
    /// Ready for `SpeechRecognizer::Start()` to be called.
    Ready = 1,
    /// Beginning to listen for speech, but no speech has been received yet.
    Recognizing = 2,
    /// Sounds are being recognized.
    InSpeech = 3,
    /// There was an error.
    Error = 4,
    /// Speech recognition is stopping.
    RecognitionStopping = 5,
}

/// Delegate for the speech recognizer. All methods are called from the thread on
/// which the delegate was constructed.
pub trait SpeechRecognizerDelegate {
    /// Receives a speech recognition result. `is_final` says whether the result
    /// is an intermediate or a final one. If it is final, the recognizer stops,
    /// and no more results are returned. `full_result` may hold word timing
    /// information, if the recognizer runs on the device.
    fn on_speech_result(
        &mut self,
        text: &[u16],
        is_final: bool,
        full_result: Option<&SpeechRecognitionResult>,
    );

    /// Invoked regularly, with the average sound volume.
    fn on_speech_sound_level_changed(&mut self, level: i16);

    /// Invoked when the state of speech recognition changes.
    fn on_speech_recognition_state_changed(&mut self, new_state: SpeechRecognizerStatus);

    /// Invoked when speech recognition has stopped.
    fn on_speech_recognition_stopped(&mut self);

    /// Invoked when a language identification event has been received during
    /// speech recognition.
    fn on_language_identification_event(&mut self, event: Option<LanguageIdentificationEvent>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_values_follow_the_cpp_enum() {
        assert_eq!(0, SpeechRecognizerStatus::Off as i32);
        assert_eq!(1, SpeechRecognizerStatus::Ready as i32);
        assert_eq!(2, SpeechRecognizerStatus::Recognizing as i32);
        assert_eq!(3, SpeechRecognizerStatus::InSpeech as i32);
        assert_eq!(4, SpeechRecognizerStatus::Error as i32);
        assert_eq!(5, SpeechRecognizerStatus::RecognitionStopping as i32);
    }
}
