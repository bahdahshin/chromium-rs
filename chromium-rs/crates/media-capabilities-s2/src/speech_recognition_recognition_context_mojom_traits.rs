// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/speech_recognition_recognition_context_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits` become functions that read the mojom value and give
//! the native value, or `None` where the C++ `Read` returns false.
//!
//! The serialization round trips of the C++ tests are not here: the mojom
//! bindings of this crate do not serialize. The tests check the reading rules.

use chromium_mojom::media::mojo::mojom::speech_recognition_recognition_context::{
    SpeechRecognitionPhrase as MojomSpeechRecognitionPhrase,
    SpeechRecognitionRecognitionContext as MojomSpeechRecognitionRecognitionContext,
};
use media_capabilities_s1::speech_recognition_recognition_context::{
    SpeechRecognitionPhrase, SpeechRecognitionRecognitionContext,
};

/// The largest boost that a phrase may have.
const MAX_PHRASE_BOOST: f32 = 10.0;

/// `StructTraits<SpeechRecognitionPhraseDataView, SpeechRecognitionPhrase>::phrase`.
pub fn phrase(native: &SpeechRecognitionPhrase) -> &str {
    &native.phrase
}

/// `StructTraits<SpeechRecognitionPhraseDataView, SpeechRecognitionPhrase>::boost`.
pub fn boost(native: &SpeechRecognitionPhrase) -> f32 {
    native.boost
}

/// `StructTraits<SpeechRecognitionPhraseDataView, SpeechRecognitionPhrase>::Read`.
/// A phrase must not be empty, and its boost must be from 0 to 10.
pub fn read_phrase(data: &MojomSpeechRecognitionPhrase) -> Option<SpeechRecognitionPhrase> {
    if data.phrase.is_empty() {
        return None;
    }
    if data.boost < 0.0 || data.boost > MAX_PHRASE_BOOST {
        return None;
    }
    Some(SpeechRecognitionPhrase::new(
        data.phrase.clone(),
        data.boost,
    ))
}

/// `StructTraits<SpeechRecognitionRecognitionContextDataView, ...>::phrases`.
pub fn phrases(native: &SpeechRecognitionRecognitionContext) -> &[SpeechRecognitionPhrase] {
    &native.phrases
}

/// `StructTraits<SpeechRecognitionRecognitionContextDataView, ...>::Read`. Every
/// phrase must be valid, as the C++ `ReadPhrases` reads each one with
/// [`read_phrase`].
pub fn read_recognition_context(
    data: &MojomSpeechRecognitionRecognitionContext,
) -> Option<SpeechRecognitionRecognitionContext> {
    let phrases = data
        .phrases
        .iter()
        .map(read_phrase)
        .collect::<Option<Vec<_>>>()?;
    Some(SpeechRecognitionRecognitionContext::new(phrases))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mojom_phrase(phrase: &str, boost: f32) -> MojomSpeechRecognitionPhrase {
        MojomSpeechRecognitionPhrase {
            phrase: phrase.to_string(),
            boost,
        }
    }

    #[test]
    fn valid_phrase() {
        let input = mojom_phrase("test phrase", 1.0);
        let output = read_phrase(&input).expect("valid phrase reads");
        assert_eq!(
            output,
            SpeechRecognitionPhrase::new("test phrase".to_string(), 1.0)
        );
    }

    #[test]
    fn invalid_empty_phrase() {
        assert!(read_phrase(&mojom_phrase("", 1.0)).is_none());
    }

    #[test]
    fn invalid_phrase_boost_too_small() {
        assert!(read_phrase(&mojom_phrase("test phrase", -0.1)).is_none());
    }

    #[test]
    fn invalid_phrase_boost_too_big() {
        assert!(read_phrase(&mojom_phrase("test phrase", 10.1)).is_none());
    }

    #[test]
    fn boost_limits_are_included() {
        assert!(read_phrase(&mojom_phrase("a", 0.0)).is_some());
        assert!(read_phrase(&mojom_phrase("a", 10.0)).is_some());
    }

    #[test]
    fn valid_recognition_context() {
        let input = MojomSpeechRecognitionRecognitionContext {
            phrases: vec![mojom_phrase("test phrase", 0.0)],
        };
        let output = read_recognition_context(&input).expect("valid context reads");
        assert_eq!(
            output,
            SpeechRecognitionRecognitionContext::new(vec![SpeechRecognitionPhrase::new(
                "test phrase".to_string(),
                0.0
            )])
        );
    }

    #[test]
    fn valid_empty_phrases() {
        let input = MojomSpeechRecognitionRecognitionContext::default();
        let output = read_recognition_context(&input).expect("empty context reads");
        assert_eq!(output, SpeechRecognitionRecognitionContext::new(Vec::new()));
    }

    #[test]
    fn one_invalid_phrase_fails_the_context() {
        let input = MojomSpeechRecognitionRecognitionContext {
            phrases: vec![mojom_phrase("good", 1.0), mojom_phrase("", 1.0)],
        };
        assert!(read_recognition_context(&input).is_none());
    }
}
