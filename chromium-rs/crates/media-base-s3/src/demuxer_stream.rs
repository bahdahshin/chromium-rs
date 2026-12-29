// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/demuxer_stream.h` and `demuxer_stream.cc`.
//!
//! `DecoderBuffer`, `AudioDecoderConfig` and `VideoDecoderConfig` are in other
//! slices, so [`DemuxerStream`] has them as associated types. The C++
//! `scoped_refptr<DecoderBuffer>` is the associated `DecoderBuffer` type, and
//! the callback is a `Box<dyn FnOnce>`.

/// `media::StreamLiveness`: whether a stream is recorded or live.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamLiveness {
    #[default]
    Unknown,
    Recorded,
    Live,
}

/// `GetStreamLivenessName`.
pub fn get_stream_liveness_name(liveness: StreamLiveness) -> &'static str {
    match liveness {
        StreamLiveness::Unknown => "unknown",
        StreamLiveness::Recorded => "recorded",
        StreamLiveness::Live => "live",
    }
}

/// `DemuxerStream::Type`: the kind of the stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DemuxerStreamType {
    #[default]
    Unknown,
    Audio,
    Video,
}

impl DemuxerStreamType {
    /// `DemuxerStream::GetTypeName`: the name of a stream type.
    pub fn name(self) -> &'static str {
        match self {
            DemuxerStreamType::Audio => "audio",
            DemuxerStreamType::Video => "video",
            DemuxerStreamType::Unknown => "unknown",
        }
    }
}

/// `DemuxerStream::Status`: the status returned to a read callback.
///
/// - `Ok`: the buffers hold media data, or the end of the stream.
/// - `Aborted`: the read was aborted, for example by a flush. The buffers
///   are empty.
/// - `ConfigChanged`: the audio or video config changed. The caller asks for
///   the new config before it reads again. The buffers are empty. This is only
///   returned when [`DemuxerStream::supports_config_changes`] is true.
/// - `Error`: an unexpected fatal error. Playback should fail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DemuxerStreamStatus {
    #[default]
    Ok,
    Aborted,
    ConfigChanged,
    Error,
}

impl DemuxerStreamStatus {
    /// `DemuxerStream::GetStatusName`: the name of a status.
    pub fn name(self) -> &'static str {
        match self {
            DemuxerStreamStatus::Ok => "okay",
            DemuxerStreamStatus::Aborted => "aborted",
            DemuxerStreamStatus::ConfigChanged => "config_changed",
            DemuxerStreamStatus::Error => "error",
        }
    }
}

/// `DemuxerStream::ReadCB`: the callback that gets the result of a read.
pub type ReadCb<B> = Box<dyn FnOnce(DemuxerStreamStatus, Vec<B>)>;

/// `media::DemuxerStream`.
pub trait DemuxerStream {
    /// `scoped_refptr<DecoderBuffer>`.
    type DecoderBuffer;
    /// `AudioDecoderConfig`.
    type AudioDecoderConfig;
    /// `VideoDecoderConfig`.
    type VideoDecoderConfig;

    /// `DemuxerStream::Read`: requests up to `count` buffers, and calls
    /// `read_cb` with the result. When the status is not `Ok`, the buffers
    /// are empty. The last buffer of an `Ok` result may be the end of the
    /// stream.
    fn read(&mut self, count: u32, read_cb: ReadCb<Self::DecoderBuffer>);

    /// `DemuxerStream::audio_decoder_config`. It is an error to call this on
    /// a video stream.
    fn audio_decoder_config(&mut self) -> Self::AudioDecoderConfig;

    /// `DemuxerStream::video_decoder_config`. It is an error to call this on
    /// an audio stream.
    fn video_decoder_config(&mut self) -> Self::VideoDecoderConfig;

    /// `DemuxerStream::type`.
    fn stream_type(&self) -> DemuxerStreamType;

    /// `DemuxerStream::liveness`: unknown unless the stream says otherwise.
    fn liveness(&self) -> StreamLiveness {
        StreamLiveness::Unknown
    }

    /// `DemuxerStream::EnableBitstreamConverter`: does nothing unless the
    /// stream overrides it.
    fn enable_bitstream_converter(&mut self) {}

    /// `DemuxerStream::SupportsConfigChanges`: whether `read` may return
    /// `ConfigChanged`. When false, the configs do not change.
    fn supports_config_changes(&mut self) -> bool;

    /// `DemuxerStream::ManagesTrackSwitchesInternally`: whether the demuxer
    /// maps all tracks to a single, fixed set of streams. False unless the
    /// stream says otherwise.
    fn manages_track_switches_internally(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(get_stream_liveness_name(StreamLiveness::Unknown), "unknown");
        assert_eq!(
            get_stream_liveness_name(StreamLiveness::Recorded),
            "recorded"
        );
        assert_eq!(get_stream_liveness_name(StreamLiveness::Live), "live");
        assert_eq!(DemuxerStreamType::Audio.name(), "audio");
        assert_eq!(DemuxerStreamType::Video.name(), "video");
        assert_eq!(DemuxerStreamType::Unknown.name(), "unknown");
        assert_eq!(DemuxerStreamStatus::Ok.name(), "okay");
        assert_eq!(DemuxerStreamStatus::Aborted.name(), "aborted");
        assert_eq!(DemuxerStreamStatus::ConfigChanged.name(), "config_changed");
        assert_eq!(DemuxerStreamStatus::Error.name(), "error");
    }
}
