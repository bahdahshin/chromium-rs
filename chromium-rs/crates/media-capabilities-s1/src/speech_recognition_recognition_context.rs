// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/speech_recognition_recognition_context.h` and `.cc`.
//!
//! The C++ constructors and the copy constructor and destructor are the
//! derived `Default`, `Clone` and `Drop` of Rust.

/// A phrase to be boosted for speech recognition biasing. The C++
/// `media::SpeechRecognitionPhrase`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SpeechRecognitionPhrase {
    /// Text to be boosted for speech recognition biasing.
    pub phrase: String,
    /// Represents approximately the natural log of the number of times more
    /// likely you think this phrase is than what the recognizer knows. A
    /// reasonable boost value should be inside the range [0, 10], with a default
    /// value of 1. A boost value of 0 means the phrase is not boosted at all, and
    /// a higher boost value means the phrase is more likely to appear.
    pub boost: f32,
}

impl SpeechRecognitionPhrase {
    /// `SpeechRecognitionPhrase(const std::string phrase, float boost)`.
    pub fn new(phrase: String, boost: f32) -> Self {
        Self { phrase, boost }
    }
}

/// The phrases of a speech recognition context. The C++
/// `media::SpeechRecognitionRecognitionContext`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SpeechRecognitionRecognitionContext {
    /// A list of speech recognition phrases to be plugged into the model.
    pub phrases: Vec<SpeechRecognitionPhrase>,
}

impl SpeechRecognitionRecognitionContext {
    /// `SpeechRecognitionRecognitionContext(const std::vector<...> phrases)`.
    pub fn new(phrases: Vec<SpeechRecognitionPhrase>) -> Self {
        Self { phrases }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_phrase_is_empty_and_not_boosted() {
        let phrase = SpeechRecognitionPhrase::default();
        assert_eq!(phrase.phrase, "");
        assert_eq!(phrase.boost, 0.0);
    }

    #[test]
    fn constructors_keep_values() {
        let phrase = SpeechRecognitionPhrase::new("hello".to_string(), 1.5);
        assert_eq!(phrase.phrase, "hello");
        assert_eq!(phrase.boost, 1.5);
        let context = SpeechRecognitionRecognitionContext::new(vec![phrase.clone()]);
        assert_eq!(context.phrases, vec![phrase]);
        assert!(SpeechRecognitionRecognitionContext::default()
            .phrases
            .is_empty());
    }

    #[test]
    fn equality_compares_all_fields() {
        let a = SpeechRecognitionPhrase::new("a".to_string(), 1.0);
        let b = SpeechRecognitionPhrase::new("a".to_string(), 2.0);
        assert_eq!(a, a.clone());
        assert_ne!(a, b);
    }
}
