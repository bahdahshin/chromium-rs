// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/speech/speech_recognizer.h and speech_recognizer.cc.

use chromium_mojom::media::mojo::mojom::speech_recognition_recognition_context::SpeechRecognitionRecognitionContext;

/// The state that every speech recognizer has: the listener that receives its
/// events, and the session it belongs to.
///
/// The listener must be present: `new` panics without one, as the C++ `CHECK`
/// does. The listener is not owned by the recognizer in C++, and the caller
/// keeps it alive here too.
pub struct SpeechRecognizerBase<L> {
    listener: L,
    session_id: i32,
}

impl<L> SpeechRecognizerBase<L> {
    /// Creates the state of a recognizer for `session_id`.
    ///
    /// # Panics
    ///
    /// Panics if `listener` is `None`.
    pub fn new(listener: Option<L>, session_id: i32) -> Self {
        match listener {
            Some(listener) => SpeechRecognizerBase {
                listener,
                session_id,
            },
            None => panic!("SpeechRecognizer needs a listener"),
        }
    }

    /// The listener that receives the events of the recognizer.
    pub fn listener(&self) -> &L {
        &self.listener
    }

    /// The listener, for calls that change it.
    pub fn listener_mut(&mut self) -> &mut L {
        &mut self.listener
    }

    /// The session that this recognizer handles.
    pub fn session_id(&self) -> i32 {
        self.session_id
    }
}

/// Handles speech recognition for one session.
pub trait SpeechRecognizer {
    /// Starts recognition on the audio device with the bytes `device_id`.
    fn start_recognition(&mut self, device_id: &[u8]);

    fn update_recognition_context(
        &mut self,
        recognition_context: &SpeechRecognitionRecognitionContext,
    );

    fn abort_recognition(&mut self);

    fn stop_audio_capture(&mut self);

    fn is_active(&self) -> bool;

    fn is_capturing_audio(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_listener_and_session() {
        let base = SpeechRecognizerBase::new(Some(7_u8), 42);
        assert_eq!(*base.listener(), 7);
        assert_eq!(base.session_id(), 42);
    }

    #[test]
    fn listener_can_be_changed() {
        let mut base = SpeechRecognizerBase::new(Some(1_u8), 1);
        *base.listener_mut() = 9;
        assert_eq!(*base.listener(), 9);
    }

    #[test]
    #[should_panic]
    fn missing_listener_panics() {
        let _ = SpeechRecognizerBase::<u8>::new(None, 1);
    }
}
