// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/webm/webm_tracks_parser.h` and `.cc`: reads the `Tracks`
//! element and picks the first audio and the first video track.
//!
//! The C++ class owns three helpers that are not in any crate: the audio and
//! video clients (`webm_audio_client`, `webm_video_client`) turn the codec
//! data of a track into a decoder config, and the content encodings client
//! (`webm_content_encodings_client`) reads the encryption of a track. The
//! parser takes them as the traits [`WebMAudioClient`], [`WebMVideoClient`]
//! and [`WebMContentEncodingsClient`], with the methods that the parser calls.
//! The caller supplies the implementations.

use std::collections::BTreeSet;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::media_track::{MediaTrackKind, MediaTrackLabel, MediaTrackLanguage};
use media_base_s5::stream_parser::TrackId;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log::MediaLog;
use media_base_s8::media_tracks::MediaTracks;
use media_parsers_s1::webm_content_encodings::ContentEncoding;
use webm_parser::constants::{
    ID_AUDIO, ID_CODEC_DELAY, ID_CODEC_ID, ID_CODEC_PRIVATE, ID_CONTENT_ENCODINGS,
    ID_DEFAULT_DURATION, ID_LANGUAGE, ID_NAME, ID_SEEK_PRE_ROLL, ID_TRACKS, ID_TRACK_ENTRY,
    ID_TRACK_NUMBER, ID_TRACK_TYPE, ID_VIDEO, TRACK_TYPE_AUDIO,
    TRACK_TYPE_DESCRIPTIONS_OR_METADATA, TRACK_TYPE_SUBTITLES_OR_CAPTIONS, TRACK_TYPE_VIDEO,
};
use webm_parser::{WebMListParser, WebMParserClient};

use crate::byte_queue::ExpectChecked;

/// Logs at `$level` when there is a media log. It is `MEDIA_LOG(level,
/// media_log_)` of the C++ class, which does nothing without a log.
macro_rules! tracks_log {
    ($log:expr, $level:ident, $($arg:tt)*) => {
        if let Some(log) = $log.as_ref() {
            media_base_s6::media_log!($level, log, $($arg)*);
        }
    };
}

/// The part of `WebMAudioClient` that the tracks parser uses. The client also
/// reads the child elements of `Audio`, through [`WebMParserClient`].
pub trait WebMAudioClient: WebMParserClient {
    /// `Reset()`: forgets the data of the track that was read.
    fn reset(&mut self);

    /// `InitializeConfig(codec_id, codec_private, seek_preroll, codec_delay,
    /// encryption_scheme, config)`: fills `config` from the track, and returns
    /// false when the track cannot be decoded.
    fn initialize_config(
        &mut self,
        codec_id: &str,
        codec_private: &[u8],
        seek_preroll: i64,
        codec_delay: i64,
        encryption_scheme: EncryptionScheme,
        config: &mut AudioDecoderConfig,
    ) -> bool;
}

/// The part of `WebMVideoClient` that the tracks parser uses.
pub trait WebMVideoClient: WebMParserClient {
    /// `Reset()`: forgets the data of the track that was read.
    fn reset(&mut self);

    /// `InitializeConfig(codec_id, codec_private, encryption_scheme, config)`.
    fn initialize_config(
        &mut self,
        codec_id: &str,
        codec_private: &[u8],
        encryption_scheme: EncryptionScheme,
        config: &mut VideoDecoderConfig,
    ) -> bool;
}

/// The part of `WebMContentEncodingsClient` that the tracks parser uses.
pub trait WebMContentEncodingsClient: WebMParserClient {
    /// `WebMContentEncodingsClient(media_log)`.
    fn new(media_log: Option<&MediaLog>) -> Self
    where
        Self: Sized;

    /// `content_encodings()`: the encodings of the track, in order.
    fn content_encodings(&self) -> &[ContentEncoding];
}

/// `media::WebMTracksParser`.
pub struct WebMTracksParser<A, V, E> {
    reset_on_next_parse: bool,
    track_type: i64,
    track_num: i64,
    track_name: String,
    track_language: String,
    codec_id: String,
    codec_private: Vec<u8>,
    seek_preroll: i64,
    codec_delay: i64,
    default_duration: i64,
    track_content_encodings_client: Option<E>,
    audio_track_num: i64,
    audio_default_duration: i64,
    video_track_num: i64,
    video_default_duration: i64,
    ignored_tracks: BTreeSet<i64>,
    audio_encryption_key_id: Vec<u8>,
    video_encryption_key_id: Vec<u8>,
    media_log: Option<MediaLog>,
    audio_client: A,
    audio_decoder_config: AudioDecoderConfig,
    video_client: V,
    video_decoder_config: VideoDecoderConfig,
    detected_audio_track_count: i32,
    detected_video_track_count: i32,
    media_tracks: Option<Box<MediaTracks>>,
}

impl<A, V, E> WebMTracksParser<A, V, E>
where
    A: WebMAudioClient,
    V: WebMVideoClient,
    E: WebMContentEncodingsClient,
{
    /// `WebMTracksParser(media_log)`. The clients are the ones that the C++
    /// constructor makes from the same log.
    pub fn new(media_log: Option<&MediaLog>, audio_client: A, video_client: V) -> Self {
        let mut parser = Self {
            reset_on_next_parse: false,
            track_type: -1,
            track_num: -1,
            track_name: String::new(),
            track_language: String::new(),
            codec_id: String::new(),
            codec_private: Vec::new(),
            seek_preroll: -1,
            codec_delay: -1,
            default_duration: -1,
            track_content_encodings_client: None,
            audio_track_num: -1,
            audio_default_duration: -1,
            video_track_num: -1,
            video_default_duration: -1,
            ignored_tracks: BTreeSet::new(),
            audio_encryption_key_id: Vec::new(),
            video_encryption_key_id: Vec::new(),
            media_log: MediaLog::clone_safely(media_log),
            audio_client,
            audio_decoder_config: AudioDecoderConfig::default(),
            video_client,
            video_decoder_config: VideoDecoderConfig::default(),
            detected_audio_track_count: 0,
            detected_video_track_count: 0,
            media_tracks: None,
        };
        parser.reset();
        parser
    }

    /// `PrecisionCappedDefaultDuration(timecode_scale_in_ns, duration_in_ns)`:
    /// the duration in whole timecode intervals, in microseconds. No timestamp
    /// when the duration is not positive or is less than a microsecond.
    ///
    /// # Panics
    ///
    /// Panics when `timecode_scale_in_ns` is not positive and `duration_in_ns`
    /// is positive, since the division then needs a positive scale. The C++
    /// `DCHECK_GT` is checked in debug builds only, and it is also checked in
    /// release builds here, but only when the division runs.
    pub fn precision_capped_default_duration(
        &self,
        timecode_scale_in_ns: i64,
        duration_in_ns: i64,
    ) -> TimeDelta {
        if duration_in_ns <= 0 {
            return NO_TIMESTAMP;
        }
        assert!(timecode_scale_in_ns > 0, "the timecode scale is positive");
        let intervals = duration_in_ns / timecode_scale_in_ns;
        // `intervals * scale` is at most `duration_in_ns`, so it does not overflow.
        let result_us = (intervals * timecode_scale_in_ns) / 1000;
        if result_us == 0 {
            return NO_TIMESTAMP;
        }
        TimeDelta::from_micros(result_us)
    }

    /// `Reset()`: forgets all tracks. The media tracks are made again.
    fn reset(&mut self) {
        self.reset_track_entry();
        self.reset_on_next_parse = false;
        self.audio_track_num = -1;
        self.audio_default_duration = -1;
        self.audio_decoder_config = AudioDecoderConfig::default();
        self.video_track_num = -1;
        self.video_default_duration = -1;
        self.video_decoder_config = VideoDecoderConfig::default();
        self.ignored_tracks.clear();
        self.detected_audio_track_count = 0;
        self.detected_video_track_count = 0;
        self.media_tracks = Some(Box::new(MediaTracks::new()));
    }

    /// `ResetTrackEntry()`: forgets the data of the `TrackEntry` that is being
    /// read.
    fn reset_track_entry(&mut self) {
        self.track_type = -1;
        self.track_num = -1;
        self.track_name.clear();
        self.track_language.clear();
        self.codec_id.clear();
        self.codec_private.clear();
        self.seek_preroll = -1;
        self.codec_delay = -1;
        self.default_duration = -1;
        self.audio_client.reset();
        self.video_client.reset();
    }

    /// `Parse(buf)`: parses the `Tracks` element from `buf`. Returns the bytes
    /// used, 0 when more data is needed, or -1 on an error. The parser starts
    /// again from the beginning when called after a complete parse.
    pub fn parse(&mut self, buf: &[u8]) -> i32 {
        if self.reset_on_next_parse {
            self.reset();
        }
        self.reset_on_next_parse = true;

        let Some(mut parser) = WebMListParser::new(ID_TRACKS, self) else {
            return -1;
        };
        let result = match parser.parse(buf) {
            Ok(used) => i32::try_from(used).unwrap_or(-1),
            Err(_) => -1,
        };
        if result <= 0 {
            return result;
        }
        if parser.is_parsing_complete() {
            result
        } else {
            0
        }
    }

    /// `GetAudioDefaultDuration(timecode_scale_in_ns)`.
    pub fn get_audio_default_duration(&self, timecode_scale_in_ns: i64) -> TimeDelta {
        self.precision_capped_default_duration(timecode_scale_in_ns, self.audio_default_duration)
    }

    /// `GetVideoDefaultDuration(timecode_scale_in_ns)`.
    pub fn get_video_default_duration(&self, timecode_scale_in_ns: i64) -> TimeDelta {
        self.precision_capped_default_duration(timecode_scale_in_ns, self.video_default_duration)
    }

    /// `audio_track_num()`: the number of the first audio track, or -1.
    pub fn audio_track_num(&self) -> i64 {
        self.audio_track_num
    }

    /// `video_track_num()`: the number of the first video track, or -1.
    pub fn video_track_num(&self) -> i64 {
        self.video_track_num
    }

    /// `ignored_tracks()`: the numbers of the tracks that were not used.
    pub fn ignored_tracks(&self) -> &BTreeSet<i64> {
        &self.ignored_tracks
    }

    /// `audio_encryption_key_id()`: the key ID of the audio track, or empty.
    /// The ID is binary, so it is bytes.
    pub fn audio_encryption_key_id(&self) -> &[u8] {
        &self.audio_encryption_key_id
    }

    /// `audio_decoder_config()`.
    pub fn audio_decoder_config(&self) -> &AudioDecoderConfig {
        &self.audio_decoder_config
    }

    /// `video_encryption_key_id()`: the key ID of the video track, or empty.
    pub fn video_encryption_key_id(&self) -> &[u8] {
        &self.video_encryption_key_id
    }

    /// `video_decoder_config()`.
    pub fn video_decoder_config(&self) -> &VideoDecoderConfig {
        &self.video_decoder_config
    }

    /// `detected_audio_track_count()`: all audio tracks, used or not.
    pub fn detected_audio_track_count(&self) -> i32 {
        self.detected_audio_track_count
    }

    /// `detected_video_track_count()`: all video tracks, used or not.
    pub fn detected_video_track_count(&self) -> i32 {
        self.detected_video_track_count
    }

    /// `media_tracks()`: takes the media tracks that were found.
    ///
    /// # Panics
    ///
    /// Panics when the tracks were already taken (the C++ `CHECK`).
    pub fn media_tracks(&mut self) -> Box<MediaTracks> {
        self.media_tracks
            .take()
            .expect_checked("media tracks were taken already")
    }
}

impl<A, V, E> WebMParserClient for WebMTracksParser<A, V, E>
where
    A: WebMAudioClient,
    V: WebMVideoClient,
    E: WebMContentEncodingsClient,
{
    fn on_list_start(&mut self, id: u32) -> bool {
        if id == ID_CONTENT_ENCODINGS {
            if self.track_content_encodings_client.is_some() {
                tracks_log!(self.media_log, Error, "Multiple ContentEncodings lists");
                return false;
            }
            let mut client = E::new(self.media_log.as_ref());
            let accepted = client.on_list_start(id);
            self.track_content_encodings_client = Some(client);
            return accepted;
        }
        if id == ID_TRACK_ENTRY {
            self.reset_track_entry();
        }
        true
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        if id == ID_CONTENT_ENCODINGS {
            let Some(client) = self.track_content_encodings_client.as_mut() else {
                return false;
            };
            return client.on_list_end(id);
        }
        if id == ID_AUDIO {
            return self.audio_client.on_list_end(id);
        }
        if id == ID_VIDEO {
            return self.video_client.on_list_end(id);
        }
        if id != ID_TRACK_ENTRY {
            return true;
        }

        if self.track_type == -1 || self.track_num == -1 {
            tracks_log!(
                self.media_log,
                Error,
                "Missing TrackEntry data for  TrackType {} TrackNum {}",
                self.track_type,
                self.track_num
            );
            return false;
        }
        if self.track_type != TRACK_TYPE_AUDIO
            && self.track_type != TRACK_TYPE_VIDEO
            && self.track_type != TRACK_TYPE_SUBTITLES_OR_CAPTIONS
            && self.track_type != TRACK_TYPE_DESCRIPTIONS_OR_METADATA
        {
            tracks_log!(
                self.media_log,
                Error,
                "Unexpected TrackType {}",
                self.track_type
            );
            return false;
        }

        // The C++ code takes the first encoding, which the parser checks is
        // there (`DCHECK`). With no encodings the track is not encrypted.
        let encryption_key_id: Vec<u8> = self
            .track_content_encodings_client
            .as_ref()
            .and_then(|client| client.content_encodings().first())
            .map(|encoding| encoding.encryption_key_id().to_vec())
            .unwrap_or_default();
        let encryption_scheme = if encryption_key_id.is_empty() {
            EncryptionScheme::Unencrypted
        } else {
            EncryptionScheme::Cenc
        };

        if self.track_type == TRACK_TYPE_AUDIO {
            self.detected_audio_track_count += 1;
            if self.audio_track_num == -1 {
                self.audio_track_num = self.track_num;
                self.audio_encryption_key_id = encryption_key_id;
                if self.default_duration == 0 {
                    tracks_log!(
                        self.media_log,
                        Error,
                        "Illegal 0ns audio TrackEntry DefaultDuration"
                    );
                    return false;
                }
                self.audio_default_duration = self.default_duration;
                debug_assert!(!self.audio_decoder_config.is_valid_config());
                if !self.audio_client.initialize_config(
                    &self.codec_id,
                    &self.codec_private,
                    self.seek_preroll,
                    self.codec_delay,
                    encryption_scheme,
                    &mut self.audio_decoder_config,
                ) {
                    return false;
                }
                if let Some(tracks) = self.media_tracks.as_mut() {
                    tracks.add_audio_track(
                        &self.audio_decoder_config,
                        true,
                        self.track_num as TrackId,
                        &MediaTrackKind::new("main"),
                        &MediaTrackLabel::new(self.track_name.as_str()),
                        &MediaTrackLanguage::new(self.track_language.as_str()),
                        true,
                    );
                }
            } else {
                tracks_log!(
                    self.media_log,
                    Debug,
                    "Ignoring audio track {}",
                    self.track_num
                );
                self.ignored_tracks.insert(self.track_num);
            }
        } else if self.track_type == TRACK_TYPE_VIDEO {
            self.detected_video_track_count += 1;
            if self.video_track_num == -1 {
                self.video_track_num = self.track_num;
                self.video_encryption_key_id = encryption_key_id;
                if self.default_duration == 0 {
                    tracks_log!(
                        self.media_log,
                        Error,
                        "Illegal 0ns video TrackEntry DefaultDuration"
                    );
                    return false;
                }
                self.video_default_duration = self.default_duration;
                debug_assert!(!self.video_decoder_config.is_valid_config());
                if !self.video_client.initialize_config(
                    &self.codec_id,
                    &self.codec_private,
                    encryption_scheme,
                    &mut self.video_decoder_config,
                ) {
                    return false;
                }
                if let Some(tracks) = self.media_tracks.as_mut() {
                    tracks.add_video_track(
                        &self.video_decoder_config,
                        true,
                        self.track_num as TrackId,
                        &MediaTrackKind::new("main"),
                        &MediaTrackLabel::new(self.track_name.as_str()),
                        &MediaTrackLanguage::new(self.track_language.as_str()),
                    );
                }
            } else {
                tracks_log!(
                    self.media_log,
                    Debug,
                    "Ignoring video track {}",
                    self.track_num
                );
                self.ignored_tracks.insert(self.track_num);
            }
        } else if self.track_type == TRACK_TYPE_SUBTITLES_OR_CAPTIONS
            || self.track_type == TRACK_TYPE_DESCRIPTIONS_OR_METADATA
        {
            tracks_log!(
                self.media_log,
                Debug,
                "Ignoring text track {}",
                self.track_num
            );
            self.ignored_tracks.insert(self.track_num);
        } else {
            tracks_log!(
                self.media_log,
                Error,
                "Unexpected TrackType {}",
                self.track_type
            );
            return false;
        }

        self.track_type = -1;
        self.track_num = -1;
        self.default_duration = -1;
        self.track_name.clear();
        self.track_language.clear();
        self.codec_id.clear();
        self.codec_private.clear();
        self.track_content_encodings_client = None;
        self.audio_client.reset();
        self.video_client.reset();
        true
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        let dst = match id {
            ID_TRACK_NUMBER => &mut self.track_num,
            ID_TRACK_TYPE => &mut self.track_type,
            ID_SEEK_PRE_ROLL => &mut self.seek_preroll,
            ID_CODEC_DELAY => &mut self.codec_delay,
            ID_DEFAULT_DURATION => &mut self.default_duration,
            _ => return true,
        };
        if *dst != -1 {
            tracks_log!(
                self.media_log,
                Error,
                "Multiple values for id {:x} specified",
                id
            );
            return false;
        }
        *dst = value;
        true
    }

    fn on_float(&mut self, _id: u32, _value: f64) -> bool {
        true
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        if id == ID_CODEC_PRIVATE {
            if !self.codec_private.is_empty() {
                tracks_log!(
                    self.media_log,
                    Error,
                    "Multiple CodecPrivate fields in a track."
                );
                return false;
            }
            self.codec_private = data.to_vec();
            return true;
        }
        true
    }

    fn on_string(&mut self, id: u32, value: &[u8]) -> bool {
        if id == ID_CODEC_ID {
            if !self.codec_id.is_empty() {
                tracks_log!(self.media_log, Error, "Multiple CodecID fields in a track");
                return false;
            }
            if !value.is_ascii() {
                tracks_log!(
                    self.media_log,
                    Error,
                    "Tracks CodecID element value must be an ASCII string"
                );
                return false;
            }
            self.codec_id = ascii_string(value);
            return true;
        }
        if id == ID_NAME {
            if !value.is_ascii() {
                tracks_log!(
                    self.media_log,
                    Error,
                    "Tracks Name element value must be an ASCII string"
                );
                return false;
            }
            self.track_name = ascii_string(value);
            return true;
        }
        if id == ID_LANGUAGE {
            // Only ISO 639-2 codes are kept: three lower-case letters.
            if value.len() != 3 || !value.iter().all(u8::is_ascii_lowercase) {
                tracks_log!(
                    self.media_log,
                    Debug,
                    "Ignoring kWebMIdLanguage (not ISO 639-2 compliant): {}",
                    String::from_utf8_lossy(value)
                );
                self.track_language = "und".to_owned();
            } else {
                self.track_language = ascii_string(value);
            }
            return true;
        }
        true
    }

    fn list_client(&mut self, id: u32) -> Option<&mut dyn WebMParserClient> {
        match id {
            ID_CONTENT_ENCODINGS => self
                .track_content_encodings_client
                .as_mut()
                .map(|client| client as &mut dyn WebMParserClient),
            ID_AUDIO => Some(&mut self.audio_client),
            ID_VIDEO => Some(&mut self.video_client),
            _ => None,
        }
    }
}

/// The bytes of an ASCII string, as a `String`.
fn ascii_string(bytes: &[u8]) -> String {
    // The callers check that the bytes are ASCII, which is valid UTF-8.
    String::from_utf8_lossy(bytes).into_owned()
}
