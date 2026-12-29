// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_stream_parser.{h,cc}`: the WebM
//! `StreamParser`. It reads the Header, Info and Tracks elements, then the
//! Clusters, and hands the buffers to the caller's callbacks.
//!
//! The C++ class creates its audio, video and content-encodings clients for
//! each `Tracks` element. Here the caller supplies them through
//! [`WebMStreamClients`], together with the buffer type of the clusters. The
//! clusters and tracks are generic over the same kind of traits, as in
//! `media-formats-s4` and `media-formats-s2`. A production video client is in
//! no crate (`webm_video_client.cc`), so no default is given.
//!
//! The byte queue is a [`ByteQueue`] that is taken out of the parser while
//! `parse` runs, so the parsing functions can take `&mut self`.
//!
//! The `DVLOG` calls are not ported. `MEDIA_LOG` messages are kept.

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use media_base_s1::timestamp_constants::INFINITE_DURATION;
use media_base_s3::eme_constants::EmeInitDataType;
use media_base_s5::stream_parser::{
    BufferQueueMap, EncryptedMediaInitDataCb, InitParameters, MergeBuffer, NewBuffersCb,
    ParseStatus, StreamParser,
};
use media_base_s6::media_log::MediaLog;
use media_base_s8::media_tracks::MediaTracks;
use media_formats_s2::byte_queue::ByteQueue;
use media_formats_s2::webm_tracks_parser::{
    WebMAudioClient, WebMContentEncodingsClient, WebMTracksParser, WebMVideoClient,
};
use media_formats_s4::webm_cluster_parser::{WebMClusterParser, WebMStreamBuffer};
use media_parsers_s1::webm_info_parser::WebMInfoParser;
use webm_parser::constants::{
    ID_ATTACHMENTS, ID_CHAPTERS, ID_CLUSTER, ID_CRC32, ID_CUES, ID_EBML_HEADER, ID_INFO,
    ID_SEEK_HEAD, ID_SEGMENT, ID_TAGS, ID_VOID, UNKNOWN_SIZE,
};
use webm_parser::parser::parse_element_header;

/// `kWebMUnknownSize` as an `int64_t`.
const UNKNOWN_SIZE_I64: i64 = UNKNOWN_SIZE as i64;

/// The clients and the buffer type that a [`WebMStreamParser`] works with.
///
/// `new_audio_client` and `new_video_client` are called once for each `Tracks`
/// element that is parsed, as the C++ tracks parser creates its clients.
pub trait WebMStreamClients {
    /// The stream parser buffer of the clusters. The C++ type is
    /// `StreamParserBuffer`.
    type Buffer: WebMStreamBuffer + MergeBuffer + 'static;
    /// The audio client of the tracks parser.
    type Audio: WebMAudioClient;
    /// The video client of the tracks parser.
    type Video: WebMVideoClient;
    /// The content encodings client of the tracks parser.
    type Encodings: WebMContentEncodingsClient;

    /// `WebMAudioClient(media_log)`.
    fn new_audio_client(media_log: Option<&MediaLog>) -> Self::Audio;
    /// `WebMVideoClient(media_log)`.
    fn new_video_client(media_log: Option<&MediaLog>) -> Self::Video;
}

/// The state of the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    WaitingForInit,
    ParsingHeaders,
    ParsingClusters,
    Error,
}

/// The `init` callback of the stream parser, which is run once.
type InitCb = Box<dyn FnOnce(&InitParameters)>;

/// The `config` callback of the stream parser: it receives the tracks.
type ConfigCb = Box<dyn FnMut(Box<MediaTracks>) -> bool>;

/// The callbacks given to [`StreamParser::init`]. Until `init` is called they
/// do nothing, which is never observed because `parse` is not called before
/// `init`.
struct Callbacks<B> {
    init_cb: Option<InitCb>,
    config_cb: ConfigCb,
    new_buffers_cb: NewBuffersCb<B>,
    encrypted_media_init_data_cb: EncryptedMediaInitDataCb,
    new_segment_cb: Box<dyn FnMut()>,
    end_of_segment_cb: Box<dyn FnMut()>,
}

impl<B: 'static> Default for Callbacks<B> {
    fn default() -> Self {
        Self {
            init_cb: None,
            config_cb: Box::new(|_: Box<MediaTracks>| false),
            new_buffers_cb: Box::new(|_: &BufferQueueMap<B>| false),
            encrypted_media_init_data_cb: Box::new(|_: EmeInitDataType, _: &[u8]| {}),
            new_segment_cb: Box::new(|| {}),
            end_of_segment_cb: Box::new(|| {}),
        }
    }
}

/// `media::WebMStreamParser`.
pub struct WebMStreamParser<C: WebMStreamClients> {
    state: State,
    callbacks: Callbacks<C::Buffer>,
    media_log: Option<MediaLog>,
    unknown_segment_size: bool,
    cluster_parser: Option<WebMClusterParser<C::Buffer>>,
    /// Bytes of `byte_queue` that have not been inspected by `parse` yet.
    uninspected_pending_bytes: i32,
    byte_queue: ByteQueue,
    clients: std::marker::PhantomData<C>,
}

impl<C: WebMStreamClients> Default for WebMStreamParser<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: WebMStreamClients> WebMStreamParser<C> {
    /// `WebMStreamParser()`.
    pub fn new() -> Self {
        Self {
            state: State::WaitingForInit,
            callbacks: Callbacks::default(),
            media_log: None,
            unknown_segment_size: false,
            cluster_parser: None,
            uninspected_pending_bytes: 0,
            byte_queue: ByteQueue::new(),
            clients: std::marker::PhantomData,
        }
    }

    /// `ChangeState(new_state)`.
    fn change_state(&mut self, new_state: State) {
        self.state = new_state;
    }

    /// Parses the Header, Info and Tracks elements, and skips the other level 1
    /// elements that are not used. Once the Info and Tracks elements are
    /// parsed, the state moves from parsing headers to parsing clusters.
    ///
    /// Returns less than 0 if the parse fails, 0 if more data is needed, and
    /// more than 0 for the number of bytes parsed.
    fn parse_info_and_tracks(&mut self, data: &[u8]) -> i32 {
        let header = match parse_element_header(data) {
            Ok(Some(header)) => header,
            Ok(None) => return 0,
            Err(_) => return -1,
        };
        let header_size = i32::try_from(header.header_size).unwrap_or(-1);
        let element_size = header.size.map_or(UNKNOWN_SIZE_I64, |size| {
            i64::try_from(size).unwrap_or(i64::MAX)
        });

        match header.id {
            ID_EBML_HEADER | ID_SEEK_HEAD | ID_VOID | ID_CRC32 | ID_CUES | ID_CHAPTERS
            | ID_TAGS | ID_ATTACHMENTS => {
                let total = i64::from(header_size).saturating_add(element_size);
                if data_len_i64(data) < total {
                    return 0;
                }
                return i32::try_from(total).unwrap_or(-1);
            }
            ID_CLUSTER => {
                if self.cluster_parser.is_none() {
                    self.log_error("Found Cluster element before Info.");
                    return -1;
                }
                self.change_state(State::ParsingClusters);
                (self.callbacks.new_segment_cb)();
                return 0;
            }
            ID_SEGMENT => {
                // A segment of unknown size marks a live stream.
                if element_size == UNKNOWN_SIZE_I64 {
                    self.unknown_segment_size = true;
                }
                // Only the segment header is consumed.
                return header_size;
            }
            ID_INFO => {}
            other => {
                self.log_error(&format!("Unexpected element ID 0x{other:x}"));
                return -1;
            }
        }

        let mut info_parser = WebMInfoParser::new();
        let info_result = match info_parser.parse(data) {
            Ok(used) => i32::try_from(used).unwrap_or(-1),
            Err(_) => -1,
        };
        if info_result <= 0 {
            return info_result;
        }
        let mut bytes_parsed = info_result;
        let data = skip_bytes(data, info_result);

        let media_log = self.media_log.as_ref();
        let mut tracks_parser: WebMTracksParser<C::Audio, C::Video, C::Encodings> =
            WebMTracksParser::new(
                media_log,
                C::new_audio_client(media_log),
                C::new_video_client(media_log),
            );
        let tracks_result = tracks_parser.parse(data);
        if tracks_result <= 0 {
            return tracks_result;
        }
        bytes_parsed = bytes_parsed.saturating_add(tracks_result);

        let timecode_scale_in_ns = info_parser.timecode_scale_ns().unwrap_or(-1);
        let timecode_scale_in_us = timecode_scale_in_ns as f64 / 1000.0;
        let duration = info_parser.duration().unwrap_or(-1.0);
        let mut params = InitParameters::new(INFINITE_DURATION);

        if duration > 0.0 {
            let duration_in_us = (duration * timecode_scale_in_us) as i64;
            params.duration = TimeDelta::from_micros(duration_in_us);
        }

        params.timeline_offset = time_from_system_time(info_parser.date_utc());

        if self.unknown_segment_size && duration <= 0.0 && !params.timeline_offset.is_null() {
            params.liveness = media_base_s3::demuxer_stream::StreamLiveness::Live;
        } else if duration >= 0.0 {
            params.liveness = media_base_s3::demuxer_stream::StreamLiveness::Recorded;
        } else {
            params.liveness = media_base_s3::demuxer_stream::StreamLiveness::Unknown;
        }

        let audio_encrypted = tracks_parser.audio_decoder_config().is_encrypted();
        let audio_codec = tracks_parser.audio_decoder_config().codec();
        if audio_encrypted {
            self.on_encrypted_media_init_data(tracks_parser.audio_encryption_key_id());
        }

        let video_encrypted = tracks_parser.video_decoder_config().is_encrypted();
        if video_encrypted {
            self.on_encrypted_media_init_data(tracks_parser.video_encryption_key_id());
        }

        let audio_track_num = track_id_from(tracks_parser.audio_track_num());
        let video_track_num = track_id_from(tracks_parser.video_track_num());
        let audio_default_duration = tracks_parser.get_audio_default_duration(timecode_scale_in_ns);
        let video_default_duration = tracks_parser.get_video_default_duration(timecode_scale_in_ns);
        let detected_audio_track_count = tracks_parser.detected_audio_track_count();
        let detected_video_track_count = tracks_parser.detected_video_track_count();
        let ignored_tracks: BTreeSet<i64> = tracks_parser.ignored_tracks().clone();
        let audio_key_id = tracks_parser.audio_encryption_key_id().to_vec();
        let video_key_id = tracks_parser.video_encryption_key_id().to_vec();

        let media_tracks = tracks_parser.media_tracks();
        if !(self.callbacks.config_cb)(media_tracks) {
            return -1;
        }

        self.cluster_parser = Some(WebMClusterParser::new(
            timecode_scale_in_ns,
            audio_track_num,
            audio_default_duration,
            video_track_num,
            video_default_duration,
            &ignored_tracks,
            &audio_key_id,
            &video_key_id,
            audio_codec,
            self.media_log.as_ref(),
        ));

        if let Some(init_cb) = self.callbacks.init_cb.take() {
            params.detected_audio_track_count = detected_audio_track_count;
            params.detected_video_track_count = detected_video_track_count;
            init_cb(&params);
        }

        bytes_parsed
    }

    /// Incrementally parses cluster elements. Returns less than 0 on a failure,
    /// 0 when more data is needed, and the number of bytes parsed otherwise.
    fn parse_cluster(&mut self, data: &[u8]) -> i32 {
        let Some(cluster_parser) = self.cluster_parser.as_mut() else {
            return -1;
        };

        let bytes_parsed = cluster_parser.parse(data);
        if bytes_parsed < 0 {
            return bytes_parsed;
        }

        let mut buffer_queue_map: BufferQueueMap<C::Buffer> = BufferQueueMap::new();
        cluster_parser.get_buffers(&mut buffer_queue_map);
        let cluster_ended = cluster_parser.cluster_ended();

        if !buffer_queue_map.is_empty() && !(self.callbacks.new_buffers_cb)(&buffer_queue_map) {
            return -1;
        }

        if cluster_ended {
            self.change_state(State::ParsingHeaders);
            (self.callbacks.end_of_segment_cb)();
        }

        bytes_parsed
    }

    /// Parses the bytes of `cur` in turn, in the current state. Returns the
    /// number of bytes parsed, or `None` on a failure.
    fn parse_buffered(&mut self, mut cur: &[u8]) -> Option<i32> {
        let mut bytes_parsed: i32 = 0;
        while !cur.is_empty() {
            let old_state = self.state;
            let result = match self.state {
                State::ParsingHeaders => self.parse_info_and_tracks(cur),
                State::ParsingClusters => self.parse_cluster(cur),
                State::WaitingForInit | State::Error => return None,
            };

            if result < 0 {
                self.change_state(State::Error);
                return None;
            }

            if self.state == old_state && result == 0 {
                break;
            }

            cur = skip_bytes(cur, result);
            bytes_parsed = bytes_parsed.saturating_add(result);
        }
        Some(bytes_parsed)
    }

    /// `OnEncryptedMediaInitData(key_id)`: passes the key id as WebM init data.
    fn on_encrypted_media_init_data(&mut self, key_id: &[u8]) {
        (self.callbacks.encrypted_media_init_data_cb)(EmeInitDataType::WebM, key_id);
    }

    /// `MEDIA_LOG(ERROR, media_log_)`. Does nothing without a log.
    fn log_error(&self, message: &str) {
        if let Some(log) = self.media_log.as_ref() {
            media_base_s6::media_log!(Error, log, "{}", message);
        }
    }
}

impl<C: WebMStreamClients> StreamParser for WebMStreamParser<C> {
    type Buffer = C::Buffer;
    type MediaTracks = MediaTracks;
    type MediaLog = media_base_s6::media_log::MediaLog;

    /// `Init(...)`. The callbacks are stored and the state moves to parsing
    /// headers. The media log is cloned.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the parser was already initialized.
    fn init(
        &mut self,
        init_cb: InitCb,
        config_cb: ConfigCb,
        new_buffers_cb: NewBuffersCb<C::Buffer>,
        encrypted_media_init_data_cb: EncryptedMediaInitDataCb,
        new_segment_cb: Box<dyn FnMut()>,
        end_of_segment_cb: Box<dyn FnMut()>,
        media_log: &mut MediaLog,
    ) {
        debug_assert_eq!(self.state, State::WaitingForInit);

        self.change_state(State::ParsingHeaders);
        self.callbacks = Callbacks {
            init_cb: Some(init_cb),
            config_cb,
            new_buffers_cb,
            encrypted_media_init_data_cb,
            new_segment_cb,
            end_of_segment_cb,
        };
        self.media_log = MediaLog::clone_safely(Some(&*media_log));
    }

    /// `Flush()`: drops the queued bytes and the cluster parser state. The
    /// state moves back to parsing headers if it was parsing clusters.
    fn flush(&mut self) {
        debug_assert_ne!(self.state, State::WaitingForInit);

        self.byte_queue.reset();
        self.uninspected_pending_bytes = 0;
        if let Some(cluster_parser) = self.cluster_parser.as_mut() {
            cluster_parser.reset();
        }

        if self.state == State::ParsingClusters {
            self.change_state(State::ParsingHeaders);
        }
    }

    fn get_generate_timestamps_flag(&self) -> bool {
        false
    }

    /// `AppendToParseBuffer(buf)`. After an error the data is accepted and
    /// dropped, and the next `parse` reports the failure.
    ///
    /// # Panics
    ///
    /// Panics if the bytes of the last append were not all inspected yet, as
    /// the C++ `CHECK_EQ` does.
    fn append_to_parse_buffer(&mut self, buf: &[u8]) -> bool {
        debug_assert_ne!(self.state, State::WaitingForInit);

        if self.state == State::Error {
            return true;
        }

        assert_eq!(
            self.uninspected_pending_bytes, 0,
            "a parse of the previous data is still in progress"
        );

        if !self.byte_queue.push(buf) {
            return false;
        }

        self.uninspected_pending_bytes = i32::try_from(buf.len()).unwrap_or(i32::MAX);
        true
    }

    /// `Parse(max_pending_bytes_to_inspect)`.
    fn parse(&mut self, max_pending_bytes_to_inspect: i32) -> ParseStatus {
        debug_assert_ne!(self.state, State::WaitingForInit);
        debug_assert!(max_pending_bytes_to_inspect >= 0);

        if self.state == State::Error {
            return ParseStatus::Failed;
        }

        // The queue is taken out of the parser while it is parsed, so the
        // parsing functions can borrow the parser mutably. It is put back on
        // every path.
        let mut queue = std::mem::take(&mut self.byte_queue);
        let queue_len = i32::try_from(queue.data().len()).unwrap_or(i32::MAX);

        // Bytes that were inspected by earlier calls and are not popped yet,
        // plus up to `max_pending_bytes_to_inspect` more.
        let already_inspected = queue_len.saturating_sub(self.uninspected_pending_bytes);
        let inspection_increment = max_pending_bytes_to_inspect.min(self.uninspected_pending_bytes);
        let cur_size = already_inspected.saturating_add(inspection_increment);
        self.uninspected_pending_bytes -= inspection_increment;

        let data = queue.data();
        let cur_len = usize::try_from(cur_size).unwrap_or(0);
        let cur = data.get(..cur_len).unwrap_or(data);

        let status = match self.parse_buffered(cur) {
            None => ParseStatus::Failed,
            Some(bytes_parsed) => {
                queue.pop(bytes_parsed);
                if self.uninspected_pending_bytes > 0 {
                    ParseStatus::SuccessHasMoreData
                } else {
                    ParseStatus::Success
                }
            }
        };

        self.byte_queue = queue;
        status
    }
}

/// The byte count `n` of `data` as an `i64`.
fn data_len_i64(data: &[u8]) -> i64 {
    i64::try_from(data.len()).unwrap_or(i64::MAX)
}

/// `data.subspan(n)` for a count that is not negative. Counts past the end
/// give an empty slice.
fn skip_bytes(data: &[u8], n: i32) -> &[u8] {
    let n = usize::try_from(n).unwrap_or(0);
    data.get(n..).unwrap_or(&[])
}

/// A track number from the tracks parser, as the `int` track number of the
/// cluster parser. The C++ conversion from `int64_t` keeps the low 32 bits.
fn track_id_from(track_num: i64) -> i32 {
    track_num as i32
}

/// Converts the creation date of the Info element to a `Time`. A date that was
/// not parsed is the null time.
fn time_from_system_time(date: Option<SystemTime>) -> Time {
    let Some(date) = date else {
        return Time::default();
    };
    let micros = match date.duration_since(UNIX_EPOCH) {
        Ok(since_epoch) => i64::try_from(since_epoch.as_micros()).ok(),
        Err(before_epoch) => i64::try_from(before_epoch.duration().as_micros())
            .ok()
            .and_then(i64::checked_neg),
    };
    match micros {
        Some(micros) => Time::UNIX_EPOCH + TimeDelta::from_micros(micros),
        None => Time::default(),
    }
}

#[cfg(test)]
#[path = "webm_stream_parser_tests.rs"]
mod tests;
