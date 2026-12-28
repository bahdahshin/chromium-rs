// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/synthesis_response_parser.{h,cc}`.
//!
//! The C++ takes a `mojo_base::BigBuffer`. Here the caller passes the bytes:
//! a shared-memory buffer has to be mapped by the mojo layer first. The C++
//! `UmaHistogram*` calls are recorded into a [`Histograms`].

use std::rc::Rc;

use chrome_installer_s1::chrome::services::readaloud::word_timing::WordTiming;
use chrome_services_s1::readaloud::chunking::text_chunker::TextChunk;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::features::read_aloud_synthesize::ReadAloudSynthesizeResponse;
use chromium_proto::wire::Message;
use media_base_s10::read_aloud_constants::MAX_MOJO_PAYLOAD_SIZE_BYTES;
use media_base_s5::decoder_buffer::DecoderBuffer;

/// `kParseErrorHistogram`.
const PARSE_ERROR_HISTOGRAM: &str = "ReadAloud.Synthesis.ParseError";
/// `kTimingErrorHistogram`.
const TIMING_ERROR_HISTOGRAM: &str = "ReadAloud.Highlighting.TimingError";

/// `readaloud::SynthesisParseError`. Persisted to logs: do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthesisParseError {
    EmptyBuffer = 0,
    PayloadTooLarge = 1,
    ParseFailed = 2,
    EmptyAudio = 3,
}

/// `readaloud::HighlightingTimingError`. Persisted to logs: do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HighlightingTimingError {
    CorrectionApplied = 0,
    Missing = 1,
}

/// `readaloud::ParsedSynthesisResult`.
#[derive(Clone, Default)]
pub struct ParsedSynthesisResult {
    /// `success`.
    pub success: bool,
    /// `audio_buffer`. `None` is the null `scoped_refptr`.
    pub audio_buffer: Option<Rc<DecoderBuffer>>,
    /// `timings`.
    pub timings: Vec<WordTiming>,
}

/// `readaloud::TimingBounds`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimingBounds {
    pub start_time: TimeDelta,
    pub end_time: TimeDelta,
}

/// `CalculateMonotonicTimingBounds(raw_start_ms, raw_next_start_ms)`.
///
/// Invariant 1: `start_time >= 0`. Invariant 2: `end_time >= start_time + 1 ms`
/// when a next start is known, and `start_time + 100 ms` when it is not.
/// The additions saturate at the limits of `i64`.
pub fn calculate_monotonic_timing_bounds(
    raw_start_ms: i64,
    raw_next_start_ms: Option<i64>,
) -> TimingBounds {
    let start_ms = raw_start_ms.max(0);
    let start_time = TimeDelta::from_millis(start_ms);

    // Default 100 ms duration fallback.
    let mut end_ms = start_ms.saturating_add(100);
    if let Some(next) = raw_next_start_ms {
        end_ms = start_ms.saturating_add(1).max(next);
    }
    let end_time = TimeDelta::from_millis(end_ms);
    TimingBounds {
        start_time,
        end_time,
    }
}

/// `ExtractWordTimingsAndRecordErrors(response, chunk)`.
pub fn extract_word_timings_and_record_errors(
    response: &ReadAloudSynthesizeResponse,
    chunk: &TextChunk<'_>,
    histograms: &Histograms,
) -> Vec<WordTiming> {
    let mut timings = Vec::new();
    if response.timings.is_empty() {
        histograms.record(
            TIMING_ERROR_HISTOGRAM,
            HighlightingTimingError::Missing as i64,
        );
        return timings;
    }

    let mut timing_correction_needed = false;
    timings.reserve(response.timings.len());
    for (i, timing) in response.timings.iter().enumerate() {
        let next_start_ms = response
            .timings
            .get(i + 1)
            .map(|next| i64::from(next.time_offset_ms()));

        let time_offset = i64::from(timing.time_offset_ms());
        if time_offset < 0 || next_start_ms.is_some_and(|next| next <= time_offset) {
            timing_correction_needed = true;
        }

        let bounds = calculate_monotonic_timing_bounds(time_offset, next_start_ms);
        // The C++ casts the chunk length to int32_t.
        let max_offset = chunk.text.len() as i32;
        let start = timing.start_offset().clamp(0, max_offset);
        let end = timing.end_offset().clamp(start, max_offset);
        timings.push(WordTiming {
            start_time: bounds.start_time,
            end_time: bounds.end_time,
            start_character_offset: character_offset(chunk.start_code_unit_offset, start),
            end_character_offset: character_offset(chunk.start_code_unit_offset, end),
        });
    }

    if timing_correction_needed {
        histograms.record(
            TIMING_ERROR_HISTOGRAM,
            HighlightingTimingError::CorrectionApplied as i64,
        );
    }
    timings
}

/// `static_cast<uint32_t>(chunk.start_code_unit_offset + offset)`: the sum is
/// computed in 64 bits, then truncated to 32 bits as in C++.
fn character_offset(start_code_unit_offset: usize, offset: i32) -> u32 {
    (start_code_unit_offset as u64).wrapping_add(offset as u64) as u32
}

/// `ParseAndValidateSynthesisResponse(response_bytes, chunk)`.
///
/// Returns `success == false` with a recorded error for an empty or oversized
/// payload, an unparseable payload, or a payload without audio. Otherwise the
/// audio is copied into a decoder buffer, and the word timings are extracted.
pub fn parse_and_validate_synthesis_response(
    response_bytes: &[u8],
    chunk: &TextChunk<'_>,
    histograms: &Histograms,
) -> ParsedSynthesisResult {
    let mut result = ParsedSynthesisResult::default();
    if response_bytes.is_empty() {
        histograms.record(
            PARSE_ERROR_HISTOGRAM,
            SynthesisParseError::EmptyBuffer as i64,
        );
        return result;
    }
    if response_bytes.len() > MAX_MOJO_PAYLOAD_SIZE_BYTES {
        histograms.record(
            PARSE_ERROR_HISTOGRAM,
            SynthesisParseError::PayloadTooLarge as i64,
        );
        return result;
    }

    let Ok(response) = ReadAloudSynthesizeResponse::decode(response_bytes) else {
        histograms.record(
            PARSE_ERROR_HISTOGRAM,
            SynthesisParseError::ParseFailed as i64,
        );
        return result;
    };
    if response.audio_bytes().is_empty() {
        histograms.record(
            PARSE_ERROR_HISTOGRAM,
            SynthesisParseError::EmptyAudio as i64,
        );
        return result;
    }

    result.audio_buffer = Some(Rc::new(DecoderBuffer::copy_from(response.audio_bytes())));
    result.timings = extract_word_timings_and_record_errors(&response, chunk, histograms);
    result.success = true;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::chrome::common::readaloud::read_aloud::Speaker;
    use chromium_proto::components::optimization_guide::proto::features::read_aloud_synthesize::WordTiming as ProtoWordTiming;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn chunk<'a>(text: &'a [u16], start_code_unit_offset: usize) -> TextChunk<'a> {
        TextChunk {
            text,
            start_code_unit_offset,
            speaker: Speaker::default(),
        }
    }

    fn proto_timing(start: i32, end: i32, time_offset_ms: i32) -> ProtoWordTiming {
        ProtoWordTiming {
            start_offset: Some(start),
            end_offset: Some(end),
            time_offset_ms: Some(time_offset_ms),
            ..Default::default()
        }
    }

    fn response_with(audio: Option<&[u8]>, timings: Vec<ProtoWordTiming>) -> Vec<u8> {
        ReadAloudSynthesizeResponse {
            audio_bytes: audio.map(<[u8]>::to_vec),
            timings,
            ..Default::default()
        }
        .encode()
    }

    fn samples(histograms: &Histograms, name: &str) -> Vec<i64> {
        histograms.samples(name)
    }

    #[test]
    fn calculate_monotonic_timing_bounds_valid() {
        let bounds = calculate_monotonic_timing_bounds(100, Some(250));
        assert_eq!(bounds.start_time, TimeDelta::from_millis(100));
        assert_eq!(bounds.end_time, TimeDelta::from_millis(250));
    }

    #[test]
    fn calculate_monotonic_timing_bounds_negative_clamping() {
        let bounds = calculate_monotonic_timing_bounds(-500, Some(-100));
        assert_eq!(bounds.start_time, TimeDelta::from_millis(0));
        assert!(bounds.end_time > bounds.start_time);
    }

    #[test]
    fn calculate_monotonic_timing_bounds_non_monotonic_fallback() {
        let bounds = calculate_monotonic_timing_bounds(300, Some(150));
        assert_eq!(bounds.start_time, TimeDelta::from_millis(300));
        assert!(bounds.end_time > bounds.start_time);
    }

    #[test]
    fn parse_word_timings_negative_offsets_clamped() {
        let histograms = Histograms::default();
        let bytes = response_with(Some(b"valid_bytes"), vec![proto_timing(-10, -5, 0)]);
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 0), &histograms);
        assert!(result.success);
        assert_eq!(result.timings.len(), 1);
        assert_eq!(result.timings[0].start_character_offset, 0);
        assert_eq!(result.timings[0].end_character_offset, 0);
    }

    #[test]
    fn parse_word_timings_inverted_offsets_normalized() {
        let histograms = Histograms::default();
        // Inverted: end < start.
        let bytes = response_with(Some(b"valid_bytes"), vec![proto_timing(100, 20, 0)]);
        let text = vec![u16::from(b'a'); 120];
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 0), &histograms);
        assert!(result.success);
        assert_eq!(result.timings.len(), 1);
        assert_eq!(result.timings[0].start_character_offset, 100);
        assert_eq!(result.timings[0].end_character_offset, 100);
    }

    #[test]
    fn parse_word_timings_base_offset_applied() {
        let histograms = Histograms::default();
        let bytes = response_with(Some(b"valid_bytes"), vec![proto_timing(0, 5, 0)]);
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 100), &histograms);
        assert!(result.success);
        assert_eq!(result.timings.len(), 1);
        assert_eq!(result.timings[0].start_character_offset, 100);
        assert_eq!(result.timings[0].end_character_offset, 105);
    }

    #[test]
    fn parse_word_timings_exceeding_chunk_length_clamped() {
        let histograms = Histograms::default();
        let bytes = response_with(Some(b"valid_bytes"), vec![proto_timing(2, 50, 0)]);
        let text = utf16("Hello");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 10), &histograms);
        assert!(result.success);
        assert_eq!(result.timings.len(), 1);
        assert_eq!(result.timings[0].start_character_offset, 12);
        assert_eq!(result.timings[0].end_character_offset, 15);
    }

    #[test]
    fn parse_empty_buffer() {
        let histograms = Histograms::default();
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&[], &chunk(&text, 0), &histograms);
        assert!(!result.success);
        assert_eq!(
            samples(&histograms, PARSE_ERROR_HISTOGRAM),
            vec![SynthesisParseError::EmptyBuffer as i64]
        );
    }

    #[test]
    fn parse_payload_too_large() {
        let histograms = Histograms::default();
        let oversized = vec![b'a'; MAX_MOJO_PAYLOAD_SIZE_BYTES + 1];
        let text = utf16("Hello world");
        let result =
            parse_and_validate_synthesis_response(&oversized, &chunk(&text, 0), &histograms);
        assert!(!result.success);
        assert_eq!(
            samples(&histograms, PARSE_ERROR_HISTOGRAM),
            vec![SynthesisParseError::PayloadTooLarge as i64]
        );
    }

    #[test]
    fn parse_empty_audio_bytes() {
        let histograms = Histograms::default();
        let bytes = response_with(Some(b""), Vec::new());
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 0), &histograms);
        assert!(!result.success);
        assert_eq!(
            samples(&histograms, PARSE_ERROR_HISTOGRAM),
            vec![SynthesisParseError::EmptyAudio as i64]
        );
    }

    #[test]
    fn parse_valid_protobuf() {
        let histograms = Histograms::default();
        let bytes = response_with(Some(b"valid_opus_bytes"), vec![proto_timing(0, 5, 0)]);
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 0), &histograms);
        assert!(result.success);
        let audio = result.audio_buffer.as_ref().expect("audio");
        assert_eq!(audio.size(), "valid_opus_bytes".len());
        assert_eq!(result.timings.len(), 1);
        assert_eq!(result.timings[0].start_character_offset, 0);
        assert_eq!(result.timings[0].end_character_offset, 5);
        // Success must not emit to the error histograms.
        assert_eq!(histograms.total(PARSE_ERROR_HISTOGRAM), 0);
        assert_eq!(histograms.total(TIMING_ERROR_HISTOGRAM), 0);
    }

    #[test]
    fn parse_valid_protobuf_without_timings() {
        let histograms = Histograms::default();
        let bytes = response_with(Some(b"valid_opus_bytes"), Vec::new());
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 0), &histograms);
        assert!(result.success);
        assert!(result.audio_buffer.is_some());
        assert!(result.timings.is_empty());
        assert_eq!(
            samples(&histograms, TIMING_ERROR_HISTOGRAM),
            vec![HighlightingTimingError::Missing as i64]
        );
    }

    #[test]
    fn parse_word_timings_needing_correction() {
        let histograms = Histograms::default();
        // A negative time offset requires correction.
        let bytes = response_with(Some(b"valid_opus_bytes"), vec![proto_timing(0, 5, -10)]);
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(&bytes, &chunk(&text, 0), &histograms);
        assert!(result.success);
        assert_eq!(
            samples(&histograms, TIMING_ERROR_HISTOGRAM),
            vec![HighlightingTimingError::CorrectionApplied as i64]
        );
    }

    #[test]
    fn parse_malformed_protobuf() {
        let histograms = Histograms::default();
        let text = utf16("Hello world");
        let result = parse_and_validate_synthesis_response(
            b"not_a_valid_protobuf_payload",
            &chunk(&text, 0),
            &histograms,
        );
        assert!(!result.success);
        assert!(result.audio_buffer.is_none());
        assert!(result.timings.is_empty());
        assert_eq!(
            samples(&histograms, PARSE_ERROR_HISTOGRAM),
            vec![SynthesisParseError::ParseFailed as i64]
        );
    }
}
