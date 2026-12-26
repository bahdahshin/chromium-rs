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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::sync::Arc;

    use chromium_base::time::TimeDelta;
    use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s3::eme_constants::EmeInitDataType;
    use media_base_s5::stream_parser::MAX_PENDING_BYTES_PER_PARSE;

    /// What the parser did, in the order of the calls.
    #[derive(Clone, Debug, PartialEq)]
    enum Event {
        /// `config_cb_`: the track IDs of the audio and video configs.
        Config {
            audio: Vec<TrackId>,
            video: Vec<TrackId>,
        },
        /// `init_cb_`: the detected track counts and the duration.
        Init {
            audio: i32,
            video: i32,
            duration: TimeDelta,
        },
        NewSegment,
        /// `new_buffers_cb_`: each track ID with the number of buffers.
        NewBuffers(Vec<(TrackId, usize)>),
        EndOfSegment,
    }

    type Events = Rc<RefCell<Vec<Event>>>;

    fn audio_config() -> Box<AudioDecoderConfig> {
        Box::new(AudioDecoderConfig::new(
            AudioCodec::Aac,
            SampleFormat::F32,
            ChannelLayoutConfig::new(ChannelLayout::Stereo, 2),
            48000,
            &[],
            EncryptionScheme::Unencrypted,
        ))
    }

    /// Calls `init` with callbacks that record into `events`. `config_cb`
    /// returns `accept_config`.
    fn init_parser(
        parser: &mut WebCodecsEncodedChunkStreamParser,
        events: &Events,
        accept_config: bool,
    ) {
        let mut media_log = MediaLog::new();
        let init_events = Rc::clone(events);
        let config_events = Rc::clone(events);
        let buffers_events = Rc::clone(events);
        let segment_events = Rc::clone(events);
        let end_events = Rc::clone(events);
        let encrypted: EncryptedMediaInitDataCb = Box::new(|_: EmeInitDataType, _: &[u8]| {});
        parser.init(
            Box::new(move |params: &InitParameters| {
                init_events.borrow_mut().push(Event::Init {
                    audio: params.detected_audio_track_count,
                    video: params.detected_video_track_count,
                    duration: params.duration,
                });
            }),
            Box::new(move |tracks: Box<MediaTracks>| {
                config_events.borrow_mut().push(Event::Config {
                    audio: tracks.get_audio_configs().keys().copied().collect(),
                    video: tracks.get_video_configs().keys().copied().collect(),
                });
                accept_config
            }),
            Box::new(move |buffers: &BufferQueueMap<WebCodecsEncodedChunk>| {
                let counts = buffers
                    .iter()
                    .map(|(track_id, queue)| (*track_id, queue.len()))
                    .collect();
                buffers_events.borrow_mut().push(Event::NewBuffers(counts));
                true
            }),
            encrypted,
            Box::new(move || segment_events.borrow_mut().push(Event::NewSegment)),
            Box::new(move || end_events.borrow_mut().push(Event::EndOfSegment)),
            &mut media_log,
        );
    }

    /// A valid VideoDecoderConfig, as the MediaTracks tests build one.
    fn video_config() -> Box<VideoDecoderConfig> {
        use media_base_s2::video_transformation::VideoTransformation;
        use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
        use media_base_s4::video_color_space::VideoColorSpace;
        use media_base_s5::video_decoder_config::AlphaMode;
        use ui_gfx_s1::geometry::size::Size;
        use ui_gfx_s2::geometry::rect::Rect;

        let mut config = VideoDecoderConfig::default();
        config.initialize(
            VideoCodec::VP9,
            VideoCodecProfile::Vp9Profile0,
            AlphaMode::IsOpaque,
            VideoColorSpace::default(),
            VideoTransformation::default(),
            Size::new(320, 240),
            Rect::from_xywh(0, 0, 320, 240),
            Size::new(320, 240),
            &[],
            EncryptionScheme::Unencrypted,
        );
        Box::new(config)
    }

    /// A chunk for the test queue. `BufferQueue` holds `Arc`s, as in
    /// `media-base-s5`. The test runs on one thread.
    #[allow(clippy::arc_with_non_send_sync)]
    fn chunk(type_: DemuxerStreamType, track_id: TrackId) -> Arc<WebCodecsEncodedChunk> {
        let buffer = StreamParserBuffer::from_array(vec![0x01], true, type_, track_id);
        Arc::new(WebCodecsEncodedChunk(buffer))
    }

    fn queue_of(chunks: Vec<Arc<WebCodecsEncodedChunk>>) -> BufferQueue<WebCodecsEncodedChunk> {
        chunks.into_iter().collect()
    }

    #[test]
    fn init_emits_config_and_runs_init_callback_before_the_buffers() {
        let events: Events = Rc::default();
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        init_parser(&mut parser, &events, true);
        assert_eq!(parser.state, State::WaitingForConfigEmission);
        assert!(events.borrow().is_empty(), "init emits nothing");

        assert!(parser.process_chunks(VecDeque::new()));
        assert_eq!(parser.state, State::WaitingForEncodedChunks);
        assert_eq!(
            *events.borrow(),
            [
                Event::Config {
                    audio: vec![1],
                    video: vec![],
                },
                Event::Init {
                    audio: 1,
                    video: 0,
                    duration: INFINITE_DURATION,
                },
                Event::NewSegment,
                Event::NewBuffers(vec![(1, 0)]),
                Event::EndOfSegment,
            ]
        );
    }

    #[test]
    fn video_config_uses_the_video_track_id() {
        let events: Events = Rc::default();
        let mut parser = WebCodecsEncodedChunkStreamParser::with_video_config(video_config());
        init_parser(&mut parser, &events, true);

        let queue = queue_of(vec![chunk(DemuxerStreamType::Video, 2)]);
        assert!(parser.process_chunks(queue));
        assert_eq!(
            *events.borrow(),
            [
                Event::Config {
                    audio: vec![],
                    video: vec![2],
                },
                Event::Init {
                    audio: 0,
                    video: 1,
                    duration: INFINITE_DURATION,
                },
                Event::NewSegment,
                Event::NewBuffers(vec![(2, 1)]),
                Event::EndOfSegment,
            ]
        );
    }

    #[test]
    fn flush_restarts_config_emission_only_after_chunks() {
        let events: Events = Rc::default();
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        init_parser(&mut parser, &events, true);

        // Flush before any chunk leaves the state alone.
        parser.flush();
        assert_eq!(parser.state, State::WaitingForConfigEmission);

        assert!(parser.process_chunks(VecDeque::new()));
        events.borrow_mut().clear();

        // After chunks, flush makes the parser emit the config again. The init
        // callback has already run, so it does not run again.
        parser.flush();
        assert_eq!(parser.state, State::WaitingForConfigEmission);
        assert!(parser.process_chunks(VecDeque::new()));
        assert_eq!(
            *events.borrow(),
            [
                Event::Config {
                    audio: vec![1],
                    video: vec![],
                },
                Event::NewSegment,
                Event::NewBuffers(vec![(1, 0)]),
                Event::EndOfSegment,
            ]
        );
    }

    #[test]
    fn process_chunks_passes_every_buffer_on_the_track() {
        let events: Events = Rc::default();
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        init_parser(&mut parser, &events, true);

        let queue = queue_of(vec![
            chunk(DemuxerStreamType::Audio, 1),
            chunk(DemuxerStreamType::Audio, 1),
        ]);
        assert!(parser.process_chunks(queue));
        assert!(events.borrow().contains(&Event::NewBuffers(vec![(1, 2)])));
    }

    #[test]
    fn wrong_chunk_type_is_an_error_and_stays_one() {
        let events: Events = Rc::default();
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        init_parser(&mut parser, &events, true);

        // The config and init run before the chunks are checked. A video chunk
        // on an audio parser is rejected before any buffer is delivered.
        let queue = queue_of(vec![chunk(DemuxerStreamType::Video, 2)]);
        assert!(!parser.process_chunks(queue));
        assert_eq!(parser.state, State::Error);
        assert_eq!(
            *events.borrow(),
            [
                Event::Config {
                    audio: vec![1],
                    video: vec![],
                },
                Event::Init {
                    audio: 1,
                    video: 0,
                    duration: INFINITE_DURATION,
                },
            ]
        );

        // In the error state, every call fails without a callback.
        events.borrow_mut().clear();
        assert!(!parser.process_chunks(VecDeque::new()));
        assert!(events.borrow().is_empty());
    }

    #[test]
    fn rejected_config_is_an_error_and_stays_one() {
        let events: Events = Rc::default();
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        init_parser(&mut parser, &events, false);

        assert!(!parser.process_chunks(VecDeque::new()));
        assert_eq!(parser.state, State::Error);
        // The init callback does not run when the config is rejected.
        assert_eq!(
            *events.borrow(),
            [Event::Config {
                audio: vec![1],
                video: vec![],
            }]
        );

        // The error state returns before the config is emitted again.
        assert!(!parser.process_chunks(VecDeque::new()));
        assert_eq!(events.borrow().len(), 1);
    }

    #[test]
    fn generate_timestamps_flag_is_false() {
        let parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        assert!(!parser.get_generate_timestamps_flag());
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn append_to_parse_buffer_is_not_reached() {
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        let _ = parser.append_to_parse_buffer(&[0x00]);
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn parse_is_not_reached() {
        let mut parser = WebCodecsEncodedChunkStreamParser::with_audio_config(audio_config());
        let _ = parser.parse(MAX_PENDING_BYTES_PER_PARSE);
    }
}
