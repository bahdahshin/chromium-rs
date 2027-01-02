// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/speech_recognition_result_mojom_traits.h` and
//! `.cc`.
//!
//! The C++ traits convert the `media` speech recognition types to and from the
//! mojom types of `speech_recognition.mojom`. The generated types are not in
//! any crate, so the data views below have the fields that the generated
//! reader gives to `Read`. The nested structs are data views too, so a nested
//! `Read` that fails makes the outer `Read` fail, as in C++. The wire encoding
//! of mojo is not ported.

use chromium_base::time::TimeDelta;
use media_mojo_s1::speech_recognition_result::{
    HypothesisParts, MediaTimestampRange, SpeechRecognitionResult, TimingInformation,
};

/// The data views of `media.mojom` that this file reads.
pub mod mojom {
    use chromium_base::time::TimeDelta;

    /// `media.mojom.HypothesisParts`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HypothesisPartsDataView {
        pub text: Vec<String>,
        pub hypothesis_part_offset: TimeDelta,
    }

    /// `media.mojom.MediaTimestampRange`.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct MediaTimestampRangeDataView {
        pub start: TimeDelta,
        pub end: TimeDelta,
    }

    /// `media.mojom.TimingInformation`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TimingInformationDataView {
        pub audio_start_time: TimeDelta,
        pub audio_end_time: TimeDelta,
        pub hypothesis_parts: Option<Vec<HypothesisPartsDataView>>,
        pub originating_media_timestamps: Option<Vec<MediaTimestampRangeDataView>>,
    }

    /// `media.mojom.SpeechRecognitionResult`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SpeechRecognitionResultDataView {
        pub transcription: String,
        pub is_final: bool,
        pub timing_information: Option<TimingInformationDataView>,
    }
}

use mojom::{
    HypothesisPartsDataView, MediaTimestampRangeDataView, SpeechRecognitionResultDataView,
    TimingInformationDataView,
};

/// The time that a start or an offset may not go below: `base::Seconds(0)`.
const ZERO_TIME: TimeDelta = TimeDelta::from_secs(0);

/// `StructTraits<HypothesisPartsDataView, HypothesisParts>`.
pub struct HypothesisPartsStructTraits;

impl HypothesisPartsStructTraits {
    /// The words or characters of the part.
    pub fn text(input: &HypothesisParts) -> &[String] {
        &input.text
    }

    /// The offset of the part from the start of the audio.
    pub fn hypothesis_part_offset(input: &HypothesisParts) -> TimeDelta {
        input.hypothesis_part_offset
    }

    /// `Read`: returns `None` for a negative offset.
    pub fn read(data: &HypothesisPartsDataView) -> Option<HypothesisParts> {
        if data.hypothesis_part_offset < ZERO_TIME {
            return None;
        }
        Some(HypothesisParts {
            text: data.text.clone(),
            hypothesis_part_offset: data.hypothesis_part_offset,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &HypothesisParts) -> HypothesisPartsDataView {
        HypothesisPartsDataView {
            text: Self::text(input).to_vec(),
            hypothesis_part_offset: Self::hypothesis_part_offset(input),
        }
    }
}

/// `StructTraits<MediaTimestampRangeDataView, MediaTimestampRange>`.
pub struct MediaTimestampRangeStructTraits;

impl MediaTimestampRangeStructTraits {
    /// The start of the range.
    pub fn start(input: &MediaTimestampRange) -> TimeDelta {
        input.start
    }

    /// The end of the range.
    pub fn end(input: &MediaTimestampRange) -> TimeDelta {
        input.end
    }

    /// `Read`: returns `None` unless `start` is before `end`.
    pub fn read(data: &MediaTimestampRangeDataView) -> Option<MediaTimestampRange> {
        if data.start >= data.end {
            return None;
        }
        Some(MediaTimestampRange {
            start: data.start,
            end: data.end,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &MediaTimestampRange) -> MediaTimestampRangeDataView {
        MediaTimestampRangeDataView {
            start: Self::start(input),
            end: Self::end(input),
        }
    }
}

/// `StructTraits<TimingInformationDataView, TimingInformation>`.
pub struct TimingInformationStructTraits;

impl TimingInformationStructTraits {
    /// The start of the audio of the result.
    pub fn audio_start_time(input: &TimingInformation) -> TimeDelta {
        input.audio_start_time
    }

    /// The end of the audio of the result.
    pub fn audio_end_time(input: &TimingInformation) -> TimeDelta {
        input.audio_end_time
    }

    /// The timing of each word or character, when the result has it.
    pub fn hypothesis_parts(input: &TimingInformation) -> Option<&[HypothesisParts]> {
        input.hypothesis_parts.as_deref()
    }

    /// The media timestamps that the transcription came from, when the result
    /// has them.
    pub fn originating_media_timestamps(
        input: &TimingInformation,
    ) -> Option<&[MediaTimestampRange]> {
        input.originating_media_timestamps.as_deref()
    }

    /// `Read`: every nested struct must read, the start and end times must not
    /// be negative, the end must not be before the start, and the offsets of
    /// the hypothesis parts must not go back or leave the audio range.
    pub fn read(data: &TimingInformationDataView) -> Option<TimingInformation> {
        if data.audio_start_time < ZERO_TIME || data.audio_end_time < data.audio_start_time {
            return None;
        }

        let hypothesis_parts = match &data.hypothesis_parts {
            None => None,
            Some(parts) => Some(
                parts
                    .iter()
                    .map(HypothesisPartsStructTraits::read)
                    .collect::<Option<Vec<_>>>()?,
            ),
        };
        let originating_media_timestamps = match &data.originating_media_timestamps {
            None => None,
            Some(ranges) => Some(
                ranges
                    .iter()
                    .map(MediaTimestampRangeStructTraits::read)
                    .collect::<Option<Vec<_>>>()?,
            ),
        };

        if let Some(parts) = hypothesis_parts.as_ref().filter(|parts| !parts.is_empty()) {
            let mut prev_offset = ZERO_TIME;
            let max_offset = data.audio_end_time - data.audio_start_time;
            for part in parts {
                if part.hypothesis_part_offset < prev_offset
                    || part.hypothesis_part_offset > max_offset
                {
                    return None;
                }
                prev_offset = part.hypothesis_part_offset;
            }
        }

        // The originating media timestamps were checked by their own `Read`.
        Some(TimingInformation {
            audio_start_time: data.audio_start_time,
            audio_end_time: data.audio_end_time,
            hypothesis_parts,
            originating_media_timestamps,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &TimingInformation) -> TimingInformationDataView {
        TimingInformationDataView {
            audio_start_time: Self::audio_start_time(input),
            audio_end_time: Self::audio_end_time(input),
            hypothesis_parts: Self::hypothesis_parts(input).map(|parts| {
                parts
                    .iter()
                    .map(HypothesisPartsStructTraits::to_data_view)
                    .collect()
            }),
            originating_media_timestamps: Self::originating_media_timestamps(input).map(|ranges| {
                ranges
                    .iter()
                    .map(MediaTimestampRangeStructTraits::to_data_view)
                    .collect()
            }),
        }
    }
}

/// `StructTraits<SpeechRecognitionResultDataView, SpeechRecognitionResult>`.
pub struct SpeechRecognitionResultStructTraits;

impl SpeechRecognitionResultStructTraits {
    /// The text of the result.
    pub fn transcription(input: &SpeechRecognitionResult) -> &str {
        &input.transcription
    }

    /// Whether the result is final.
    pub fn is_final(input: &SpeechRecognitionResult) -> bool {
        input.is_final
    }

    /// The timing of the result, when it has one.
    pub fn timing_information(input: &SpeechRecognitionResult) -> Option<&TimingInformation> {
        input.timing_information.as_ref()
    }

    /// `Read`: the timing information, when present, must read.
    pub fn read(data: &SpeechRecognitionResultDataView) -> Option<SpeechRecognitionResult> {
        let timing_information = match &data.timing_information {
            None => None,
            Some(timing) => Some(TimingInformationStructTraits::read(timing)?),
        };
        Some(SpeechRecognitionResult {
            transcription: data.transcription.clone(),
            is_final: data.is_final,
            timing_information,
        })
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &SpeechRecognitionResult) -> SpeechRecognitionResultDataView {
        SpeechRecognitionResultDataView {
            transcription: Self::transcription(input).to_owned(),
            is_final: Self::is_final(input),
            timing_information: Self::timing_information(input)
                .map(TimingInformationStructTraits::to_data_view),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    /// The round trip of a result through its data view.
    fn round_trip(input: &SpeechRecognitionResult) -> Option<SpeechRecognitionResult> {
        SpeechRecognitionResultStructTraits::read(
            &SpeechRecognitionResultStructTraits::to_data_view(input),
        )
    }

    #[test]
    fn no_timing_information() {
        let result = SpeechRecognitionResult::new("hello world".to_string(), true);
        let output = round_trip(&result).expect("valid");
        assert_eq!(result, output);
    }

    #[test]
    fn with_timing_information() {
        let mut invalid = SpeechRecognitionResult::new("hello world".to_string(), true);
        invalid.timing_information = Some(TimingInformation {
            audio_start_time: ZERO_TIME,
            audio_end_time: seconds(-1),
            ..Default::default()
        });
        assert_eq!(round_trip(&invalid), None);

        let mut valid = SpeechRecognitionResult::new("hello world".to_string(), true);
        valid.timing_information = Some(TimingInformation {
            audio_start_time: ZERO_TIME,
            audio_end_time: seconds(1),
            ..Default::default()
        });
        let output = round_trip(&valid).expect("valid");
        assert_eq!(valid, output);
    }

    #[test]
    fn partial_result_with_timing_information() {
        let mut partial = SpeechRecognitionResult::new("hello world".to_string(), false);
        partial.timing_information = Some(TimingInformation {
            audio_start_time: seconds(1),
            audio_end_time: seconds(2),
            originating_media_timestamps: Some(vec![MediaTimestampRange {
                start: seconds(10),
                end: seconds(11),
            }]),
            ..Default::default()
        });
        let output = round_trip(&partial).expect("valid");
        assert_eq!(partial, output);
    }

    #[test]
    fn with_invalid_hypothesis_parts() {
        let mut invalid = SpeechRecognitionResult::new("hello world".to_string(), true);
        invalid.timing_information = Some(TimingInformation {
            audio_start_time: ZERO_TIME,
            audio_end_time: seconds(1),
            hypothesis_parts: Some(vec![
                HypothesisParts::new(vec!["hello".to_string()], seconds(-1)),
                HypothesisParts::new(vec!["world".to_string()], seconds(2)),
            ]),
            ..Default::default()
        });
        assert_eq!(round_trip(&invalid), None);
    }

    #[test]
    fn with_valid_hypothesis_parts() {
        let mut valid = SpeechRecognitionResult::new("hello world".to_string(), true);
        valid.timing_information = Some(TimingInformation {
            audio_start_time: ZERO_TIME,
            audio_end_time: seconds(1),
            hypothesis_parts: Some(vec![
                HypothesisParts::new(vec!["hello".to_string()], seconds(0)),
                HypothesisParts::new(vec!["world".to_string()], seconds(1)),
            ]),
            ..Default::default()
        });
        let output = round_trip(&valid).expect("valid");
        assert_eq!(valid, output);
    }

    #[test]
    fn hypothesis_parts_must_not_go_back_in_time() {
        let mut backwards = SpeechRecognitionResult::new("hello world".to_string(), true);
        backwards.timing_information = Some(TimingInformation {
            audio_start_time: ZERO_TIME,
            audio_end_time: seconds(5),
            hypothesis_parts: Some(vec![
                HypothesisParts::new(vec!["hello".to_string()], seconds(3)),
                HypothesisParts::new(vec!["world".to_string()], seconds(2)),
            ]),
            ..Default::default()
        });
        assert_eq!(round_trip(&backwards), None);
    }

    #[test]
    fn with_invalid_originating_media_timestamps() {
        let verify_round_trip_fails = |invalid_range: MediaTimestampRange| {
            let mut invalid = SpeechRecognitionResult::new("hello world".to_string(), true);
            invalid.timing_information = Some(TimingInformation {
                audio_start_time: ZERO_TIME,
                audio_end_time: seconds(1),
                originating_media_timestamps: Some(vec![invalid_range]),
                ..Default::default()
            });
            assert_eq!(round_trip(&invalid), None);
        };

        // `start` should always be before `end`.
        verify_round_trip_fails(MediaTimestampRange {
            start: seconds(10),
            end: seconds(5),
        });

        // A 0 duration range is technically legal, but senders should have removed
        // this range beforehand.
        verify_round_trip_fails(MediaTimestampRange {
            start: seconds(10),
            end: seconds(10),
        });
    }

    #[test]
    fn with_valid_originating_media_timestamps() {
        let first_range = MediaTimestampRange {
            start: seconds(5),
            end: seconds(10),
        };
        // Overlapping ranges are allowed.
        let second_range = MediaTimestampRange {
            start: seconds(6),
            end: seconds(11),
        };
        let mut valid = SpeechRecognitionResult::new("hello world".to_string(), true);
        valid.timing_information = Some(TimingInformation {
            audio_start_time: ZERO_TIME,
            audio_end_time: seconds(1),
            originating_media_timestamps: Some(vec![first_range, second_range]),
            ..Default::default()
        });

        let output = round_trip(&valid).expect("valid");
        let ranges = output
            .timing_information
            .as_ref()
            .and_then(|timing| timing.originating_media_timestamps.as_deref())
            .expect("ranges");
        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0], first_range);
        assert_eq!(ranges[1], second_range);
    }
}
