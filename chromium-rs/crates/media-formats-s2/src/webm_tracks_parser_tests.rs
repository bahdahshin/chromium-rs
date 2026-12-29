// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_tracks_parser_unittest.cc`, for the tests
//! that do not need the decoder config of a track.
//!
//! The audio and video clients are not in any crate, so the tests use
//! [`AcceptingClient`], which takes every child element and gives no config. A
//! test runs only when its result does not depend on a config. Three tests of
//! the C++ file read the config, and they are not ported here.

use std::sync::{Arc, Mutex};

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::media_log_record::MediaLogRecord;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log::{MediaLog, MediaLogBackend};
use media_parsers_s1::tracks_builder::TracksBuilder;
use media_parsers_s1::webm_content_encodings::ContentEncoding;
use webm_parser::constants::CODEC_SUBTITLES;
use webm_parser::WebMParserClient;

use crate::webm_tracks_parser::{
    WebMAudioClient, WebMContentEncodingsClient, WebMTracksParser, WebMVideoClient,
};

/// A client for the tests that accepts every element, and gives no config.
#[derive(Default)]
struct AcceptingClient;

impl WebMParserClient for AcceptingClient {
    fn on_list_start(&mut self, _id: u32) -> bool {
        true
    }
    fn on_list_end(&mut self, _id: u32) -> bool {
        true
    }
    fn on_uint(&mut self, _id: u32, _value: i64) -> bool {
        true
    }
    fn on_float(&mut self, _id: u32, _value: f64) -> bool {
        true
    }
    fn on_binary(&mut self, _id: u32, _data: &[u8]) -> bool {
        true
    }
    fn on_string(&mut self, _id: u32, _value: &[u8]) -> bool {
        true
    }
}

impl WebMAudioClient for AcceptingClient {
    fn reset(&mut self) {}

    /// Never succeeds: a track that reaches this point would have its config
    /// read, which these tests do not do.
    fn initialize_config(
        &mut self,
        _codec_id: &str,
        _codec_private: &[u8],
        _seek_preroll: i64,
        _codec_delay: i64,
        _encryption_scheme: EncryptionScheme,
        _config: &mut AudioDecoderConfig,
    ) -> bool {
        false
    }
}

impl WebMVideoClient for AcceptingClient {
    fn reset(&mut self) {}

    fn initialize_config(
        &mut self,
        _codec_id: &str,
        _codec_private: &[u8],
        _encryption_scheme: EncryptionScheme,
        _config: &mut VideoDecoderConfig,
    ) -> bool {
        false
    }
}

impl WebMContentEncodingsClient for AcceptingClient {
    fn new(_media_log: Option<&MediaLog>) -> Self {
        Self
    }

    fn content_encodings(&self) -> &[ContentEncoding] {
        &[]
    }
}

type Records = Arc<Mutex<Vec<MediaLogRecord>>>;

/// Keeps every record of a log.
struct RecordingBackend {
    records: Records,
}

impl MediaLogBackend for RecordingBackend {
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        self.records
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(record);
    }
}

/// The message texts of the records, in order.
fn messages(records: &Records) -> Vec<String> {
    let records = records
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    records
        .iter()
        .flat_map(|record| record.params.values())
        .filter_map(|value| match value {
            chromium_base::value::Value::String(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// A parser with a recording log, and the records of that log.
fn parser_with_log() -> (
    WebMTracksParser<AcceptingClient, AcceptingClient, AcceptingClient>,
    Records,
    MediaLog,
) {
    let records: Records = Arc::default();
    let log = MediaLog::with_backend(Box::new(RecordingBackend {
        records: Arc::clone(&records),
    }));
    let parser = WebMTracksParser::new(Some(&log), AcceptingClient, AcceptingClient);
    (parser, records, log)
}

/// The message of the log that contains `part`: `EXPECT_MEDIA_LOG(HasSubstr)`.
fn has_message(messages: &[String], part: &str) -> bool {
    messages.iter().any(|message| message.contains(part))
}

#[test]
fn ignoring_text_tracks() {
    let mut tb = TracksBuilder::new(false);
    tb.add_text_track(1, 1, CODEC_SUBTITLES, "Subtitles", "fre");
    tb.add_text_track(2, 2, CODEC_SUBTITLES, "Commentary", "fre");
    let buf = tb.finish();

    let (mut parser, records, _log) = parser_with_log();
    let result = parser.parse(&buf);
    assert!(result > 0);
    assert_eq!(usize::try_from(result).ok(), Some(buf.len()));

    let ignored = parser.ignored_tracks();
    assert!(ignored.contains(&1));
    assert!(ignored.contains(&2));

    let messages = messages(&records);
    assert!(has_message(&messages, "Ignoring text track 1"));
    assert!(has_message(&messages, "Ignoring text track 2"));
    assert_eq!(messages.len(), 2, "{messages:?}");
}

#[test]
fn invalid_zero_default_duration_set() {
    let mut tb = TracksBuilder::new(true);
    tb.add_audio_track(1, 1, "A_VORBIS", "audio", "", 0, 2, 8000.0);
    let buf = tb.finish();

    let (mut parser, records, _log) = parser_with_log();
    assert_eq!(parser.parse(&buf), -1);
    assert!(has_message(
        &messages(&records),
        "Illegal 0ns audio TrackEntry DefaultDuration"
    ));
}

#[test]
fn invalid_tracks_codec_id_format() {
    let mut tb = TracksBuilder::new(true);
    tb.add_audio_track(1, 1, "A_VORB\u{a1}S", "audio", "", -1, 2, 8000.0);
    let buf = tb.finish();

    let (mut parser, records, _log) = parser_with_log();
    assert_eq!(parser.parse(&buf), -1);
    assert!(has_message(
        &messages(&records),
        "Tracks CodecID element value must be an ASCII string"
    ));
}

#[test]
fn invalid_tracks_name_format() {
    let mut tb = TracksBuilder::new(true);
    tb.add_audio_track(1, 1, "A_VORBIS", "aud\u{80}o", "", -1, 2, 8000.0);
    let buf = tb.finish();

    let (mut parser, records, _log) = parser_with_log();
    assert_eq!(parser.parse(&buf), -1);
    assert!(has_message(
        &messages(&records),
        "Tracks Name element value must be an ASCII string"
    ));
}

#[test]
fn precision_capping() {
    let one_ms_in_ns: i64 = 1_000_000;
    let cases: [(i64, i64, TimeDelta); 16] = [
        (one_ms_in_ns, -1, NO_TIMESTAMP),
        (one_ms_in_ns, 0, NO_TIMESTAMP),
        (one_ms_in_ns, 1, NO_TIMESTAMP),
        (one_ms_in_ns, 999_999, NO_TIMESTAMP),
        (one_ms_in_ns, 1_000_000, TimeDelta::from_millis(1)),
        (one_ms_in_ns, 1_000_001, TimeDelta::from_millis(1)),
        (one_ms_in_ns, 1_999_999, TimeDelta::from_millis(1)),
        (one_ms_in_ns, 2_000_000, TimeDelta::from_millis(2)),
        (1, -1, NO_TIMESTAMP),
        (1, 0, NO_TIMESTAMP),
        (1, 1, NO_TIMESTAMP),
        (1, 999, NO_TIMESTAMP),
        (1, 1000, TimeDelta::from_micros(1)),
        (1, 1999, TimeDelta::from_micros(1)),
        (1, 2000, TimeDelta::from_micros(2)),
        (64, 1792, TimeDelta::from_micros(1)),
    ];
    let (parser, _records, _log) = parser_with_log();
    for (index, (scale_ns, duration_ns, expected)) in cases.into_iter().enumerate() {
        assert_eq!(
            parser.precision_capped_default_duration(scale_ns, duration_ns),
            expected,
            "{index}: {scale_ns}, {duration_ns}"
        );
    }
}

#[test]
fn precision_capping_without_positive_duration_does_not_need_scale() {
    // The C++ `DCHECK_GT` on the scale is not reached when the duration is not
    // positive, so a zero scale gives no timestamp.
    let (parser, _records, _log) = parser_with_log();
    assert_eq!(
        parser.precision_capped_default_duration(0, -1),
        NO_TIMESTAMP
    );
    assert_eq!(parser.precision_capped_default_duration(0, 0), NO_TIMESTAMP);
}
