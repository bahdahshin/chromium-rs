// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/transcript_tracker.{h,cc}`.

/// Who was last transcribed in the current exchange.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Speaker {
    /// Nobody yet, or the model's turn has completed since.
    #[default]
    None,
    User,
    Model,
}

/// Keeps the transcripts of a session's current exchange, i.e. of the user's
/// turn and the model's reply to it, for captions.
///
/// An exchange ends when the user is transcribed after the model. The model's
/// transcription only adds to the current exchange.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TranscriptTracker {
    last_speaker: Speaker,
    user_transcript: String,
    model_transcript: String,
}

impl TranscriptTracker {
    /// Creates a tracker with no transcripts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the next increment of the user's transcription.
    pub fn add_user_transcription(&mut self, text: &str) {
        if self.last_speaker != Speaker::User {
            // A new exchange.
            self.user_transcript.clear();
            self.model_transcript.clear();
        }
        self.user_transcript.push_str(text);
        self.last_speaker = Speaker::User;
    }

    /// Adds the next increment of the model's transcription.
    pub fn add_model_transcription(&mut self, text: &str) {
        self.model_transcript.push_str(text);
        self.last_speaker = Speaker::Model;
    }

    /// Called when the model's turn completes.
    pub fn on_model_turn_complete(&mut self) {
        self.last_speaker = Speaker::None;
    }

    /// The full text so far of the user's turn in the current exchange.
    pub fn user_transcript(&self) -> &str {
        &self.user_transcript
    }

    /// The full text so far of the model's reply in the current exchange.
    pub fn model_transcript(&self) -> &str {
        &self.model_transcript
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcripts_accumulate_within_exchange() {
        let mut tracker = TranscriptTracker::new();
        tracker.add_user_transcription("What's the ");
        tracker.add_user_transcription("weather?");
        tracker.add_model_transcription("It's ");
        tracker.add_model_transcription("sunny.");
        assert_eq!(tracker.user_transcript(), "What's the weather?");
        assert_eq!(tracker.model_transcript(), "It's sunny.");

        // The user speaking again starts a new exchange.
        tracker.on_model_turn_complete();
        tracker.add_user_transcription("Thanks");
        assert_eq!(tracker.user_transcript(), "Thanks");
        assert_eq!(tracker.model_transcript(), "");
    }

    #[test]
    fn barge_in_starts_new_exchange() {
        let mut tracker = TranscriptTracker::new();
        tracker.add_user_transcription("Tell me a story");
        tracker.add_model_transcription("Once upon");
        // However the interruption is ordered with it, the user's speech after
        // the model's starts a new exchange.
        tracker.add_user_transcription("Stop ");
        tracker.add_user_transcription("please");
        assert_eq!(tracker.user_transcript(), "Stop please");
        assert_eq!(tracker.model_transcript(), "");
    }

    #[test]
    fn silent_turn_then_new_speech_resets() {
        let mut tracker = TranscriptTracker::new();
        tracker.add_user_transcription("Scroll down");
        tracker.on_model_turn_complete();
        tracker.add_user_transcription("Scroll up");
        assert_eq!(tracker.user_transcript(), "Scroll up");
        assert_eq!(tracker.model_transcript(), "");
    }

    #[test]
    fn trailing_model_transcript_stays_in_exchange() {
        let mut tracker = TranscriptTracker::new();
        tracker.add_user_transcription("Hello");
        tracker.add_model_transcription("Hi ");
        tracker.on_model_turn_complete();
        // The rest of the reply's transcription arrives after its turn completed.
        tracker.add_model_transcription("there.");
        assert_eq!(tracker.user_transcript(), "Hello");
        assert_eq!(tracker.model_transcript(), "Hi there.");
    }
}
