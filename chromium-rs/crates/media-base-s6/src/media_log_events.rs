// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_log_events.h` and `media_log_events.cc`.
//!
//! [`MediaLogEvent`] names the events that a media log records. Each event has
//! a marker type, as the C++ `MediaLogEventTypeSupport<E, T>` specialisations
//! do. The marker gives the type of the event's data, and the key that the
//! data is stored under. An event with no data uses `()`.
//!
//! The C++ `kMediaLogCreated` event holds a `base::Time`. There is no
//! `base::Time` formatting in this port, so that event is not here.

use crate::media_serializers::MediaSerialize;
use chromium_base::time::TimeDelta;
use chromium_base::value::Dict;
use media_base_s2::buffering_state::{
    AudioKind, PipelineKind, SerializableBufferingState, VideoKind,
};
use media_base_s2::media_serializers_base::serialize_string;
use media_base_s4::picture_in_picture_events_info::AutoPipInfo;
use media_base_s5::media_track::MediaTrackId;
use ui_gfx_s1::geometry::size::Size;

/// `kMaxUrlLength`: the longest URL that a log keeps.
pub const MAX_URL_LENGTH: usize = 1000;

/// `media::MediaLogEvent`. The names are the C++ names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaLogEvent {
    /// The media player has started playing.
    Play,
    /// The media player has entered a paused state.
    Pause,
    /// The media player has started a seek operation.
    Seek,
    /// The pipeline state has changed.
    PipelineStateChange,
    /// The media stack of the player has been created.
    WebMediaPlayerCreated,
    /// The media player has been destroyed. No events come after this one.
    WebMediaPlayerDestroyed,
    /// A web request has finished and the pipeline starts soon.
    Load,
    /// The video size has changed.
    VideoSizeChanged,
    /// The duration of the video was changed by the demuxer.
    DurationChanged,
    /// There is no more content to consume.
    Ended,
    /// The buffering state of the video has changed.
    BufferingStateChanged,
    /// The player has been suspended to save resources.
    Suspended,
    /// The log was created. The C++ event carries a `base::Time`.
    MediaLogCreated,
    /// The video occlusion state has changed.
    VideoOcclusionState,
    /// The audio track has changed.
    AudioTrackChange,
    /// The video track has changed.
    VideoTrackChange,
    /// An HLS segment fetch started or finished.
    HlsSegmentFetch,
    /// The auto picture in picture information has changed.
    AutoPictureInPictureInfoChanged,
}

/// The C++ name of the event, such as `kPlay`. This is what
/// `MediaLogEventTypeSupport<E>::TypeName()` returns.
pub fn media_log_event_name(event: MediaLogEvent) -> &'static str {
    match event {
        MediaLogEvent::Play => "kPlay",
        MediaLogEvent::Pause => "kPause",
        MediaLogEvent::Seek => "kSeek",
        MediaLogEvent::PipelineStateChange => "kPipelineStateChange",
        MediaLogEvent::WebMediaPlayerCreated => "kWebMediaPlayerCreated",
        MediaLogEvent::WebMediaPlayerDestroyed => "kWebMediaPlayerDestroyed",
        MediaLogEvent::Load => "kLoad",
        MediaLogEvent::VideoSizeChanged => "kVideoSizeChanged",
        MediaLogEvent::DurationChanged => "kDurationChanged",
        MediaLogEvent::Ended => "kEnded",
        MediaLogEvent::BufferingStateChanged => "kBufferingStateChanged",
        MediaLogEvent::Suspended => "kSuspended",
        MediaLogEvent::MediaLogCreated => "kMediaLogCreated",
        MediaLogEvent::VideoOcclusionState => "kVideoOcclusionState",
        MediaLogEvent::AudioTrackChange => "kAudioTrackChange",
        MediaLogEvent::VideoTrackChange => "kVideoTrackChange",
        MediaLogEvent::HlsSegmentFetch => "kHlsSegmentFetch",
        MediaLogEvent::AutoPictureInPictureInfoChanged => "kAutoPictureInPictureInfoChanged",
    }
}

/// `TruncateUrlString`: a URL longer than [`MAX_URL_LENGTH`] bytes keeps its
/// first 997 bytes and then `...`. The cut is by bytes, as in C++, so it may
/// split a UTF-8 sequence. The result is bytes, not text.
pub fn truncate_url_string(url: &[u8]) -> Vec<u8> {
    if url.len() > MAX_URL_LENGTH {
        // Take the first 1000 bytes, then replace from byte 997 with "...".
        let mut out = url[..MAX_URL_LENGTH - 3].to_vec();
        out.extend_from_slice(b"...");
        out
    } else {
        url.to_vec()
    }
}

/// The C++ `MediaLogEventTypeSupport<E, T>`: the data of an event, and how it
/// is stored in the parameters of the record.
pub trait MediaLogEventTypeSupport {
    /// The event `E`.
    const EVENT: MediaLogEvent;
    /// The type of the data `T`. `()` for an event with no data.
    type Data: ?Sized;

    /// `TypeName()`: the C++ name of the event.
    fn type_name() -> &'static str {
        media_log_event_name(Self::EVENT)
    }

    /// `AddExtraData(params, data)`: stores `data` in `params`.
    fn add_extra_data(params: &mut Dict, data: &Self::Data);
}

/// Declares an event with data stored under `$key`, serialized with
/// `MediaSerialize`.
macro_rules! media_log_event_data {
    ($(#[$doc:meta])* $marker:ident, $event:ident, $key:expr, $data:ty) => {
        $(#[$doc])*
        pub struct $marker;

        impl MediaLogEventTypeSupport for $marker {
            const EVENT: MediaLogEvent = MediaLogEvent::$event;
            type Data = $data;

            fn add_extra_data(params: &mut Dict, data: &$data) {
                params.insert($key.to_owned(), data.media_serialize());
            }
        }
    };
}

/// Declares an event with no data.
macro_rules! media_log_event_typeless {
    ($(#[$doc:meta])* $marker:ident, $event:ident) => {
        $(#[$doc])*
        pub struct $marker;

        impl MediaLogEventTypeSupport for $marker {
            const EVENT: MediaLogEvent = MediaLogEvent::$event;
            type Data = ();

            fn add_extra_data(_params: &mut Dict, _data: &()) {}
        }
    };
}

media_log_event_typeless!(
    /// `kPlay`, with no data.
    PlayEvent, Play);
media_log_event_typeless!(
    /// `kPause`, with no data.
    PauseEvent, Pause);
media_log_event_typeless!(
    /// `kWebMediaPlayerDestroyed`, with no data.
    WebMediaPlayerDestroyedEvent, WebMediaPlayerDestroyed);
media_log_event_typeless!(
    /// `kEnded`, with no data.
    EndedEvent, Ended);
media_log_event_typeless!(
    /// `kSuspended`, with no data.
    SuspendedEvent, Suspended);
media_log_event_typeless!(
    /// `kWebMediaPlayerCreated`, with no data.
    WebMediaPlayerCreatedEvent, WebMediaPlayerCreated);

media_log_event_data!(
    /// `kSeek` with a `double` under `seek_target`.
    SeekEvent, Seek, "seek_target", f64);
media_log_event_data!(
    /// `kVideoSizeChanged` with a `gfx::Size` under `dimensions`.
    VideoSizeChangedEvent, VideoSizeChanged, "dimensions", Size);
media_log_event_data!(
    /// `kDurationChanged` with a `base::TimeDelta` under `duration`.
    DurationChangedEvent, DurationChanged, "duration", TimeDelta);
media_log_event_data!(
    /// `kPipelineStateChange` with a `std::string` under `pipeline_state`.
    PipelineStateChangeEvent, PipelineStateChange, "pipeline_state", str);
media_log_event_data!(
    /// `kVideoOcclusionState` with a `std::string` under
    /// `video_occlusion_state`.
    VideoOcclusionStateEvent, VideoOcclusionState, "video_occlusion_state", str);
media_log_event_data!(
    /// `kAutoPictureInPictureInfoChanged` under `auto_picture_in_picture_info`.
    AutoPictureInPictureInfoChangedEvent, AutoPictureInPictureInfoChanged,
    "auto_picture_in_picture_info", AutoPipInfo);
media_log_event_data!(
    /// `kBufferingStateChanged` for the video buffering state.
    VideoBufferingStateChangedEvent, BufferingStateChanged, "video_buffering_state",
    SerializableBufferingState<VideoKind>);
media_log_event_data!(
    /// `kBufferingStateChanged` for the audio buffering state.
    AudioBufferingStateChangedEvent, BufferingStateChanged, "audio_buffering_state",
    SerializableBufferingState<AudioKind>);
media_log_event_data!(
    /// `kBufferingStateChanged` for the pipeline buffering state.
    PipelineBufferingStateChangedEvent, BufferingStateChanged, "pipeline_buffering_state",
    SerializableBufferingState<PipelineKind>);
media_log_event_data!(
    /// `kAudioTrackChange` with the enabled audio track, under
    /// `audio_tracks_enabled`. `None` is serialized as "unset".
    AudioTrackChangeEvent, AudioTrackChange, "audio_tracks_enabled", Option<MediaTrackId>);
media_log_event_data!(
    /// `kVideoTrackChange` with the selected video track, under
    /// `video_track_selected`. `None` is serialized as "unset".
    VideoTrackChangeEvent, VideoTrackChange, "video_track_selected", Option<MediaTrackId>);

/// `kLoad` with a URL under `url`. The URL is cut by [`truncate_url_string`].
pub struct LoadEvent;

impl MediaLogEventTypeSupport for LoadEvent {
    const EVENT: MediaLogEvent = MediaLogEvent::Load;
    type Data = [u8];

    fn add_extra_data(params: &mut Dict, data: &[u8]) {
        params.insert(
            "url".to_owned(),
            serialize_string(&truncate_url_string(data)),
        );
    }
}

/// `kWebMediaPlayerCreated` with an origin URL under `origin_url`. The URL is
/// cut by [`truncate_url_string`].
pub struct WebMediaPlayerCreatedOriginEvent;

impl MediaLogEventTypeSupport for WebMediaPlayerCreatedOriginEvent {
    const EVENT: MediaLogEvent = MediaLogEvent::WebMediaPlayerCreated;
    type Data = [u8];

    fn add_extra_data(params: &mut Dict, data: &[u8]) {
        params.insert(
            "origin_url".to_owned(),
            serialize_string(&truncate_url_string(data)),
        );
    }
}

/// `kHlsSegmentFetch` with a segment URL under `hls_segment_url`. The URL is
/// cut by [`truncate_url_string`].
pub struct HlsSegmentFetchEvent;

impl MediaLogEventTypeSupport for HlsSegmentFetchEvent {
    const EVENT: MediaLogEvent = MediaLogEvent::HlsSegmentFetch;
    type Data = [u8];

    fn add_extra_data(params: &mut Dict, data: &[u8]) {
        params.insert(
            "hls_segment_url".to_owned(),
            serialize_string(&truncate_url_string(data)),
        );
    }
}
