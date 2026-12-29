// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `webm_stream_parser`. They use byte strings of single elements,
//! which are checked against the parse rules of the C++ class, and fake
//! clients. The C++ `WebMStreamParserTest` cases need WebM files from
//! `media/test/data`, which are not in the source tree; see `lib.rs`.

use super::*;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s3::demuxer_stream::DemuxerStreamType;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer_side_data::DiscardPadding;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s5::stream_parser::MAX_PENDING_BYTES_PER_PARSE;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::stream_parser_buffer::{DecodeTimestamp, TrackId, NO_DECODE_TIMESTAMP};
use media_parsers_s1::webm_content_encodings::ContentEncoding;
use std::time::Duration;
use webm_parser::WebMParserClient;

/// A buffer that keeps its type, timestamps and duration. The cluster parser
/// makes no buffers in these tests, so the other setters have no effect.
struct FakeBuffer {
    type_: DemuxerStreamType,
    timestamp: TimeDelta,
    duration: TimeDelta,
    decode_timestamp: DecodeTimestamp,
}

impl WebMStreamBuffer for FakeBuffer {
    fn copy_from(
        _data: &[u8],
        _is_key_frame: bool,
        type_: DemuxerStreamType,
        _track_id: TrackId,
    ) -> Self {
        Self {
            type_,
            timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            decode_timestamp: NO_DECODE_TIMESTAMP,
        }
    }

    fn timestamp(&self) -> TimeDelta {
        self.timestamp
    }

    fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.timestamp = timestamp;
    }

    fn duration(&self) -> TimeDelta {
        self.duration
    }

    fn set_duration(&mut self, duration: TimeDelta) {
        self.duration = duration;
    }

    fn set_is_duration_estimated(&mut self, _is_estimated: bool) {}

    fn get_decode_timestamp(&self) -> DecodeTimestamp {
        self.decode_timestamp
    }

    fn set_decrypt_config(&mut self, _decrypt_config: DecryptConfig) {}

    fn set_discard_padding(&mut self, _discard_padding: DiscardPadding) {}

    fn set_alpha_data(&mut self, _data: &[u8]) {}

    fn set_agtm_from_t35(&mut self, _t35_payload: &[u8]) {}
}

impl MergeBuffer for FakeBuffer {
    type Timestamp = DecodeTimestamp;

    const NO_DECODE_TIMESTAMP: DecodeTimestamp = NO_DECODE_TIMESTAMP;

    fn decode_timestamp(&self) -> DecodeTimestamp {
        self.decode_timestamp
    }

    fn stream_type(&self) -> DemuxerStreamType {
        self.type_
    }
}

/// An audio client that reads no tracks.
struct FakeAudio;

impl WebMParserClient for FakeAudio {}

impl WebMAudioClient for FakeAudio {
    fn reset(&mut self) {}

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

/// A video client that reads no tracks.
struct FakeVideo;

impl WebMParserClient for FakeVideo {}

impl WebMVideoClient for FakeVideo {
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

/// A content encodings client without encodings.
struct FakeEncodings;

impl WebMParserClient for FakeEncodings {}

impl WebMContentEncodingsClient for FakeEncodings {
    fn new(_media_log: Option<&MediaLog>) -> Self {
        Self
    }

    fn content_encodings(&self) -> &[ContentEncoding] {
        &[]
    }
}

struct FakeClients;

impl WebMStreamClients for FakeClients {
    type Buffer = FakeBuffer;
    type Audio = FakeAudio;
    type Video = FakeVideo;
    type Encodings = FakeEncodings;

    fn new_audio_client(_media_log: Option<&MediaLog>) -> FakeAudio {
        FakeAudio
    }

    fn new_video_client(_media_log: Option<&MediaLog>) -> FakeVideo {
        FakeVideo
    }
}

/// A parser that is initialized with callbacks which accept everything.
fn new_parser() -> WebMStreamParser<FakeClients> {
    let mut parser = WebMStreamParser::<FakeClients>::new();
    let mut media_log = MediaLog::new();
    parser.init(
        Box::new(|_: &InitParameters| {}),
        Box::new(|_: Box<MediaTracks>| true),
        Box::new(|_: &BufferQueueMap<FakeBuffer>| true),
        Box::new(|_: EmeInitDataType, _: &[u8]| {}),
        Box::new(|| {}),
        Box::new(|| {}),
        &mut media_log,
    );
    parser
}

#[test]
fn does_not_generate_timestamps() {
    let parser = new_parser();
    assert!(!parser.get_generate_timestamps_flag());
}

#[test]
fn parse_with_no_data_succeeds_and_consumes_nothing() {
    let mut parser = new_parser();
    assert_eq!(
        parser.parse(MAX_PENDING_BYTES_PER_PARSE),
        ParseStatus::Success
    );
    assert!(parser.byte_queue.data().is_empty());
    assert_eq!(parser.state, State::ParsingHeaders);
}

#[test]
fn void_element_is_skipped() {
    let mut parser = new_parser();
    assert!(parser.append_to_parse_buffer(&[0xEC, 0x81, 0x00]));
    assert_eq!(
        parser.parse(MAX_PENDING_BYTES_PER_PARSE),
        ParseStatus::Success
    );
    assert!(parser.byte_queue.data().is_empty());
    assert_eq!(parser.state, State::ParsingHeaders);
}

#[test]
fn incomplete_void_element_waits_for_more_data() {
    let mut parser = new_parser();
    // A Void element of size 1 needs three bytes.
    assert!(parser.append_to_parse_buffer(&[0xEC, 0x81]));
    assert_eq!(
        parser.parse(MAX_PENDING_BYTES_PER_PARSE),
        ParseStatus::Success
    );
    assert_eq!(parser.byte_queue.data(), &[0xEC, 0x81]);
    assert_eq!(parser.state, State::ParsingHeaders);
}

#[test]
fn each_parse_inspects_only_the_requested_bytes() {
    let mut parser = new_parser();
    assert!(parser.append_to_parse_buffer(&[0xEC, 0x81, 0x00, 0xEC, 0x81, 0x00]));

    // One byte is inspected; the first element is incomplete.
    assert_eq!(parser.parse(1), ParseStatus::SuccessHasMoreData);
    assert_eq!(parser.byte_queue.data().len(), 6);

    // The rest is inspected, and both Void elements are consumed.
    assert_eq!(parser.parse(100), ParseStatus::Success);
    assert!(parser.byte_queue.data().is_empty());
}

#[test]
fn unknown_element_fails_the_parser() {
    let mut parser = new_parser();
    // A SimpleBlock is not a top level element of the header.
    assert!(parser.append_to_parse_buffer(&[0xA3, 0x81, 0x00]));
    assert_eq!(
        parser.parse(MAX_PENDING_BYTES_PER_PARSE),
        ParseStatus::Failed
    );
    assert_eq!(parser.state, State::Error);

    // After the error, data is accepted and the next parse fails again.
    assert!(parser.append_to_parse_buffer(&[0x01]));
    assert_eq!(
        parser.parse(MAX_PENDING_BYTES_PER_PARSE),
        ParseStatus::Failed
    );
}

#[test]
fn cluster_before_info_fails_the_parser() {
    let mut parser = new_parser();
    // A Cluster of size 0.
    assert!(parser.append_to_parse_buffer(&[0x1F, 0x43, 0xB6, 0x75, 0x80]));
    assert_eq!(
        parser.parse(MAX_PENDING_BYTES_PER_PARSE),
        ParseStatus::Failed
    );
    assert_eq!(parser.state, State::Error);
}

#[test]
fn flush_drops_queued_bytes() {
    let mut parser = new_parser();
    assert!(parser.append_to_parse_buffer(&[0xEC, 0x81]));
    assert_eq!(parser.parse(10), ParseStatus::Success);
    assert_eq!(parser.byte_queue.data().len(), 2);

    parser.flush();
    assert!(parser.byte_queue.data().is_empty());
    assert_eq!(parser.uninspected_pending_bytes, 0);
    assert_eq!(parser.state, State::ParsingHeaders);
    assert_eq!(parser.parse(10), ParseStatus::Success);
}

#[test]
fn time_from_system_time_keeps_the_date() {
    assert!(time_from_system_time(None).is_null());
    assert_eq!(time_from_system_time(Some(UNIX_EPOCH)), Time::UNIX_EPOCH);
    assert_eq!(
        time_from_system_time(Some(UNIX_EPOCH + Duration::from_micros(1_500_000))),
        Time::UNIX_EPOCH + TimeDelta::from_micros(1_500_000)
    );
    assert_eq!(
        time_from_system_time(Some(UNIX_EPOCH - Duration::from_secs(1))),
        Time::UNIX_EPOCH - TimeDelta::from_secs(1)
    );
}

#[test]
fn skip_bytes_drops_the_leading_count() {
    assert_eq!(skip_bytes(&[1, 2, 3], 2), &[3]);
    assert!(skip_bytes(&[1], 5).is_empty());
}

#[test]
fn track_numbers_keep_the_low_32_bits() {
    assert_eq!(track_id_from(3), 3);
    assert_eq!(track_id_from((1 << 32) + 3), 3);
    assert_eq!(track_id_from(i64::MAX), -1);
}
