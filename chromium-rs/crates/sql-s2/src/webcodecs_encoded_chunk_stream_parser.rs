// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webcodecs/webcodecs_encoded_chunk_stream_parser.{h,cc}`.
//!
//! The parser takes already encoded chunks, through [`StreamParser::process_chunks`],
//! for a single audio or video track. The byte-oriented methods are not used
//! with it. In C++ they are `NOTREACHED()`, and here they panic.

use std::collections::BTreeMap;

use media_base_s1::timestamp_constants::INFINITE_DURATION;
use media_base_s3::demuxer_stream::DemuxerStreamType;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::media_track::{MediaTrackKind, MediaTrackLabel, MediaTrackLanguage};
use media_base_s5::stream_parser::{
    BufferQueue, BufferQueueMap, EncryptedMediaInitDataCb, InitParameters, MergeBuffer,
    NewBuffersCb, ParseStatus, StreamParser, TrackId,
};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log;
use media_base_s6::media_log::MediaLog;
use media_base_s6::stream_parser_buffer::{
    DecodeTimestamp, StreamParserBuffer, NO_DECODE_TIMESTAMP,
};
use media_base_s8::media_tracks::MediaTracks;

/// The track ID of the audio track: `kWebCodecsAudioTrackId`.
const WEBCODECS_AUDIO_TRACK_ID: TrackId = 1;
/// The track ID of the video track: `kWebCodecsVideoTrackId`.
const WEBCODECS_VIDEO_TRACK_ID: TrackId = 2;

/// An encoded chunk that the parser takes. `StreamParserBuffer` is a foreign
/// type and `MergeBuffer` is a foreign trait, so the buffer is wrapped here to
/// give it the `MergeBuffer` interface that `StreamParser` needs.
pub struct WebCodecsEncodedChunk(pub StreamParserBuffer);

impl MergeBuffer for WebCodecsEncodedChunk {
    type Timestamp = DecodeTimestamp;
    /// The C++ `kNoDecodeTimestamp`.
    const NO_DECODE_TIMESTAMP: DecodeTimestamp = NO_DECODE_TIMESTAMP;

    /// `StreamParserBuffer::GetDecodeTimestamp`.
    fn decode_timestamp(&self) -> DecodeTimestamp {
        self.0.get_decode_timestamp()
    }

    /// `StreamParserBuffer::type`.
    fn stream_type(&self) -> DemuxerStreamType {
        self.0.type_()
    }
}

/// `StreamParser::InitCB`: the init callback, which takes the parameters.
type InitCb = Box<dyn FnOnce(&InitParameters)>;

/// `WebCodecsEncodedChunkStreamParser::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    WaitingForInit,
    WaitingForConfigEmission,
    WaitingForEncodedChunks,
    Error,
}

/// `media::WebCodecsEncodedChunkStreamParser`.
pub struct WebCodecsEncodedChunkStreamParser {
    /// `state_`.
    state: State,
    /// `audio_config_`. Exactly one of the two configs is set.
    audio_config: Option<Box<AudioDecoderConfig>>,
    /// `video_config_`.
    video_config: Option<Box<VideoDecoderConfig>>,
    /// `init_cb_`. Taken when it runs.
    init_cb: Option<InitCb>,
    /// `config_cb_`.
    config_cb: Option<Box<dyn FnMut(Box<MediaTracks>) -> bool>>,
    /// `new_buffers_cb_`.
    new_buffers_cb: Option<NewBuffersCb<WebCodecsEncodedChunk>>,
    /// `new_segment_cb_`.
    new_segment_cb: Option<Box<dyn FnMut()>>,
    /// `end_of_segment_cb_`.
    end_of_segment_cb: Option<Box<dyn FnMut()>>,
    /// `media_log_`: a copy of the log given to `init`.
    media_log: Option<MediaLog>,
}

impl WebCodecsEncodedChunkStreamParser {
    /// The constructor for audio: `WebCodecsEncodedChunkStreamParser(audio_config)`.
    pub fn with_audio_config(audio_config: Box<AudioDecoderConfig>) -> Self {
        Self {
            state: State::WaitingForInit,
            audio_config: Some(audio_config),
            video_config: None,
            ..Self::empty()
        }
    }

    /// The constructor for video: `WebCodecsEncodedChunkStreamParser(video_config)`.
    pub fn with_video_config(video_config: Box<VideoDecoderConfig>) -> Self {
        Self {
            state: State::WaitingForInit,
            audio_config: None,
            video_config: Some(video_config),
            ..Self::empty()
        }
    }

    /// A parser with no configs and no callbacks.
    fn empty() -> Self {
        Self {
            state: State::WaitingForInit,
            audio_config: None,
            video_config: None,
            init_cb: None,
            config_cb: None,
            new_buffers_cb: None,
            new_segment_cb: None,
            end_of_segment_cb: None,
            media_log: None,
        }
    }

    /// `ChangeState`.
    fn change_state(&mut self, new_state: State) {
        self.state = new_state;
    }
}

impl StreamParser for WebCodecsEncodedChunkStreamParser {
    type Buffer = WebCodecsEncodedChunk;
    type MediaTracks = MediaTracks;
    type MediaLog = MediaLog;

    /// `Init`. The encrypted media init data callback is ignored, as in C++.
    fn init(
        &mut self,
        init_cb: InitCb,
        config_cb: Box<dyn FnMut(Box<MediaTracks>) -> bool>,
        new_buffers_cb: NewBuffersCb<WebCodecsEncodedChunk>,
        _encrypted_media_init_data_cb: EncryptedMediaInitDataCb,
        new_segment_cb: Box<dyn FnMut()>,
        end_of_segment_cb: Box<dyn FnMut()>,
        media_log: &mut MediaLog,
    ) {
        debug_assert_eq!(self.state, State::WaitingForInit);
        self.change_state(State::WaitingForConfigEmission);
        self.init_cb = Some(init_cb);
        self.config_cb = Some(config_cb);
        self.new_buffers_cb = Some(new_buffers_cb);
        self.new_segment_cb = Some(new_segment_cb);
        self.end_of_segment_cb = Some(end_of_segment_cb);
        self.media_log = MediaLog::clone_safely(Some(media_log));
    }

    /// `Flush`.
    fn flush(&mut self) {
        debug_assert_ne!(self.state, State::WaitingForInit);
        if self.state == State::WaitingForEncodedChunks {
            self.change_state(State::WaitingForConfigEmission);
        }
    }

    /// `GetGenerateTimestampsFlag`: always false.
    fn get_generate_timestamps_flag(&self) -> bool {
        false
    }

    /// `AppendToParseBuffer`. C++ says `NOTREACHED()`, which crashes in every
    /// build: `process_chunks` is the method to use instead for this parser.
    ///
    /// # Panics
    ///
    /// Always, as `NOTREACHED()` does.
    fn append_to_parse_buffer(&mut self, _buf: &[u8]) -> bool {
        panic!("NOTREACHED: use process_chunks instead");
    }

    /// `Parse`. C++ says `NOTREACHED()`, which crashes in every build:
    /// `process_chunks` is the method to use.
    ///
    /// # Panics
    ///
    /// Always, as `NOTREACHED()` does.
    fn parse(&mut self, _max_pending_bytes_to_inspect: i32) -> ParseStatus {
        panic!("NOTREACHED: use process_chunks instead");
    }

    /// `ProcessChunks`.
    fn process_chunks(&mut self, buffer_queue: BufferQueue<WebCodecsEncodedChunk>) -> bool {
        debug_assert_ne!(self.state, State::WaitingForInit);
        if self.state == State::Error {
            return false;
        }

        if self.state == State::WaitingForConfigEmission {
            debug_assert!(
                (self.audio_config.is_some() && self.video_config.is_none())
                    || (self.video_config.is_some() && self.audio_config.is_none())
            );
            let mut media_tracks = Box::new(MediaTracks::new());
            if let Some(audio_config) = self.audio_config.as_deref() {
                media_tracks.add_audio_track(
                    audio_config,
                    true,
                    WEBCODECS_AUDIO_TRACK_ID,
                    &MediaTrackKind::new("main"),
                    &MediaTrackLabel::new(""),
                    &MediaTrackLanguage::new(""),
                    true,
                );
            } else if let Some(video_config) = self.video_config.as_deref() {
                media_tracks.add_video_track(
                    video_config,
                    true,
                    WEBCODECS_VIDEO_TRACK_ID,
                    &MediaTrackKind::new("main"),
                    &MediaTrackLabel::new(""),
                    &MediaTrackLanguage::new(""),
                );
            }

            let config_accepted = match self.config_cb.as_mut() {
                Some(config_cb) => config_cb(media_tracks),
                None => false,
            };
            if !config_accepted {
                self.change_state(State::Error);
                return false;
            }

            if let Some(init_cb) = self.init_cb.take() {
                let mut params = InitParameters::new(INFINITE_DURATION);
                // `liveness` is `kUnknown`, the default of `InitParameters`.
                if self.audio_config.is_some() {
                    params.detected_audio_track_count = 1;
                }
                if self.video_config.is_some() {
                    params.detected_video_track_count = 1;
                }
                init_cb(&params);
            }
            self.change_state(State::WaitingForEncodedChunks);
        }

        debug_assert_eq!(self.state, State::WaitingForEncodedChunks);
        let expected_type = if self.audio_config.is_some() {
            DemuxerStreamType::Audio
        } else {
            DemuxerStreamType::Video
        };
        if buffer_queue
            .iter()
            .any(|buffer| buffer.0.type_() != expected_type)
        {
            if let Some(log) = self.media_log.as_ref() {
                media_log!(
                    Error,
                    log,
                    "Incorrect EncodedChunk type (audio vs video) appended"
                );
            }
            self.change_state(State::Error);
            return false;
        }

        let track_id = if self.audio_config.is_some() {
            WEBCODECS_AUDIO_TRACK_ID
        } else {
            WEBCODECS_VIDEO_TRACK_ID
        };
        let mut buffers: BufferQueueMap<WebCodecsEncodedChunk> = BTreeMap::new();
        buffers.insert(track_id, buffer_queue);

        if let Some(new_segment_cb) = self.new_segment_cb.as_mut() {
            new_segment_cb();
        }
        let buffers_accepted = match self.new_buffers_cb.as_mut() {
            Some(new_buffers_cb) => new_buffers_cb(&buffers),
            None => false,
        };
        if !buffers_accepted {
            return false;
        }
        if let Some(end_of_segment_cb) = self.end_of_segment_cb.as_mut() {
            end_of_segment_cb();
        }
        true
    }
}
