// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/speech_recognition_result.h` and `.cc`.

use chromium_base::time::TimeDelta;

/// `media::HypothesisParts`: a section of the final transcription text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HypothesisParts {
    /// Either an entire word or single character (depending on the language)
    /// with adjacent punctuation. There will usually only be one value here.
    /// If formatting is enabled in the speech recognition, then the raw text
    /// will be included as the second element.
    pub text: Vec<String>,
    /// Time offset from this event's `audio_start_time`.
    pub hypothesis_part_offset: TimeDelta,
}

impl HypothesisParts {
    /// `HypothesisParts(const std::vector<std::string> part, base::TimeDelta offset)`.
    pub fn new(part: Vec<String>, offset: TimeDelta) -> Self {
        Self {
            text: part,
            hypothesis_part_offset: offset,
        }
    }
}

/// `media::MediaTimestampRange`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaTimestampRange {
    /// Inclusive start of the range.
    pub start: TimeDelta,
    /// Exclusive end of the range.
    pub end: TimeDelta,
}

/// `media::TimingInformation`.
#[derive(Clone, Debug, Default)]
pub struct TimingInformation {
    /// Start time in audio time from the start of the SODA session.
    pub audio_start_time: TimeDelta,
    /// Elapsed processed audio from first frame after preamble.
    pub audio_end_time: TimeDelta,
    /// The timing information for each word/letter in the transcription.
    pub hypothesis_parts: Option<Vec<HypothesisParts>>,
    /// The presentation timestamps of media that originated the transcription.
    /// This field is not part of `operator==`.
    pub originating_media_timestamps: Option<Vec<MediaTimestampRange>>,
}

impl PartialEq for TimingInformation {
    /// Like the C++ `operator==`, this compares the start and end times and the
    /// hypothesis parts only. `originating_media_timestamps` is not compared.
    fn eq(&self, rhs: &Self) -> bool {
        self.audio_start_time == rhs.audio_start_time
            && self.audio_end_time == rhs.audio_end_time
            && self.hypothesis_parts == rhs.hypothesis_parts
    }
}

/// `media::SpeechRecognitionResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpeechRecognitionResult {
    pub transcription: String,
    /// If true, the result is locked in and the next result returned will not
    /// overlap with the previous final result.
    pub is_final: bool,
    /// Timing information for the current transcription.
    pub timing_information: Option<TimingInformation>,
}

impl SpeechRecognitionResult {
    /// `SpeechRecognitionResult(transcript, is_final)`.
    pub fn new(transcript: String, is_final: bool) -> Self {
        Self::with_timing(transcript, is_final, None)
    }

    /// `SpeechRecognitionResult(transcript, is_final, timing_info)`.
    pub fn with_timing(
        transcript: String,
        is_final: bool,
        timing_information: Option<TimingInformation>,
    ) -> Self {
        Self {
            transcription: transcript,
            is_final,
            timing_information,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing(start_ms: i64, end_ms: i64) -> TimingInformation {
        TimingInformation {
            audio_start_time: TimeDelta::from_millis(start_ms),
            audio_end_time: TimeDelta::from_millis(end_ms),
            hypothesis_parts: None,
            originating_media_timestamps: None,
        }
    }

    #[test]
    fn default_result_is_empty_and_not_final() {
        let result = SpeechRecognitionResult::default();
        assert_eq!(result.transcription, "");
        assert!(!result.is_final);
        assert!(result.timing_information.is_none());
    }

    #[test]
    fn two_argument_constructor_has_no_timing() {
        let result = SpeechRecognitionResult::new("hello".to_string(), true);
        assert_eq!(result.transcription, "hello");
        assert!(result.is_final);
        assert!(result.timing_information.is_none());
    }

    #[test]
    fn three_argument_constructor_keeps_timing() {
        let result =
            SpeechRecognitionResult::with_timing("hi".to_string(), false, Some(timing(10, 20)));
        assert_eq!(result.timing_information, Some(timing(10, 20)));
    }

    #[test]
    fn hypothesis_parts_constructor_copies_arguments() {
        let part = HypothesisParts::new(
            vec!["word".to_string(), "Word.".to_string()],
            TimeDelta::from_millis(5),
        );
        assert_eq!(part.text, vec!["word".to_string(), "Word.".to_string()]);
        assert_eq!(part.hypothesis_part_offset, TimeDelta::from_millis(5));
    }

    #[test]
    fn timing_equality_ignores_originating_media_timestamps() {
        let a = TimingInformation {
            originating_media_timestamps: Some(vec![MediaTimestampRange {
                start: TimeDelta::ZERO,
                end: TimeDelta::from_millis(1),
            }]),
            ..timing(1, 2)
        };
        let b = timing(1, 2);
        assert_eq!(a, b);
    }

    #[test]
    fn timing_equality_compares_hypothesis_parts() {
        let a = TimingInformation {
            hypothesis_parts: Some(vec![]),
            ..timing(1, 2)
        };
        let b = timing(1, 2);
        // An empty vector and an absent optional are different.
        assert_ne!(a, b);
        assert_ne!(timing(1, 2), timing(1, 3));
    }

    #[test]
    fn result_equality_uses_timing_equality() {
        let mut a = SpeechRecognitionResult::with_timing("x".to_string(), true, Some(timing(0, 4)));
        let b = a.clone();
        assert_eq!(a, b);
        a.is_final = false;
        assert_ne!(a, b);
    }

    #[test]
    fn media_timestamp_range_equality() {
        let a = MediaTimestampRange {
            start: TimeDelta::from_millis(1),
            end: TimeDelta::from_millis(2),
        };
        assert_eq!(a, a);
        assert_ne!(
            a,
            MediaTimestampRange {
                start: TimeDelta::from_millis(1),
                end: TimeDelta::from_millis(3),
            }
        );
    }
}
