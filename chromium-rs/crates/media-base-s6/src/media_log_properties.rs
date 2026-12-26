// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_log_properties.h` and `media_log_properties.cc`.
//!
//! [`MediaLogProperty`] names the properties that a media log records. Each
//! property has a marker type that gives its value type, as the C++
//! `MediaLogPropertyTypeSupport<P, T>` specialisations do. A
//! `MediaLog::set_property` call takes the marker, so only the right value
//! type compiles.

use crate::media_serializers::MediaSerialize;
use chromium_base::time::TimeDelta;
use media_base_s1::cdm_config::CdmConfig;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::ranges::Ranges;
use media_base_s5::decoder::{AudioDecoderType, VideoDecoderType};
use media_base_s5::renderer::RendererType;
use ui_gfx_s1::geometry::size::Size;

/// `media::MediaLogProperty`. The names are the C++ names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaLogProperty {
    /// Video resolution.
    Resolution,
    /// Size of the media content in bytes.
    TotalBytes,
    /// How many bits per second this media uses.
    Bitrate,
    /// The maximum duration of the media in seconds.
    MaxDuration,
    /// The time at which the media starts, in seconds.
    StartTime,
    /// The CDM to be attached to the player, with its `CdmConfig`.
    SetCdm,
    /// Whether a CDM has been attached to the player.
    IsCdmAttached,
    /// Whether the media source does not support range requests.
    IsStreaming,
    /// The url of the frame that contains the document.
    FrameUrl,
    /// The title of the frame that contains the document.
    FrameTitle,
    /// Whether the URL that loads the data supports the range header.
    IsRangeHeaderSupported,
    /// The name of the `Renderer` that plays the stream.
    RendererName,
    /// The name of the video decoder.
    VideoDecoderName,
    /// The name of the audio decoder.
    AudioDecoderName,
    /// Whether the video decoder uses hardware-accelerated decoding.
    IsPlatformVideoDecoder,
    /// Whether the audio decoder uses hardware-accelerated decoding.
    IsPlatformAudioDecoder,
    /// The name of the video encoder.
    VideoEncoderName,
    /// Whether the video encoder uses hardware-accelerated encoding.
    IsPlatformVideoEncoder,
    /// Whether the player uses a decrypting demuxer for the video stream.
    IsVideoDecryptingDemuxerStream,
    /// Whether the player uses a decrypting demuxer for the audio stream.
    IsAudioDecryptingDemuxerStream,
    /// Audio track metadata.
    AudioTracks,
    /// Video track metadata. Its typed marker needs the serializer of
    /// `VideoDecoderConfig`, which is not ported yet.
    VideoTracks,
    /// Effective video playback frame rate, adjusted for the playback speed.
    Framerate,
    /// A playback quality metric from `VideoPlaybackRoughnessReporter`.
    VideoPlaybackRoughness,
    /// The ratio of excess on-screen duration to the intended frame duration.
    VideoPlaybackFreezingRatio,
    /// The buffered ranges, changed whenever they change.
    HlsBufferedRanges,
}

/// `MediaLogPropertyKeyToString`: the C++ name of the property, such as
/// `kResolution`. These are the keys of the log records.
pub fn media_log_property_key_to_string(property: MediaLogProperty) -> &'static str {
    match property {
        MediaLogProperty::Resolution => "kResolution",
        MediaLogProperty::TotalBytes => "kTotalBytes",
        MediaLogProperty::Bitrate => "kBitrate",
        MediaLogProperty::MaxDuration => "kMaxDuration",
        MediaLogProperty::StartTime => "kStartTime",
        MediaLogProperty::SetCdm => "kSetCdm",
        MediaLogProperty::IsCdmAttached => "kIsCdmAttached",
        MediaLogProperty::IsStreaming => "kIsStreaming",
        MediaLogProperty::FrameUrl => "kFrameUrl",
        MediaLogProperty::FrameTitle => "kFrameTitle",
        MediaLogProperty::RendererName => "kRendererName",
        MediaLogProperty::VideoDecoderName => "kVideoDecoderName",
        MediaLogProperty::IsPlatformVideoDecoder => "kIsPlatformVideoDecoder",
        MediaLogProperty::IsRangeHeaderSupported => "kIsRangeHeaderSupported",
        MediaLogProperty::IsVideoDecryptingDemuxerStream => "kIsVideoDecryptingDemuxerStream",
        MediaLogProperty::IsAudioDecryptingDemuxerStream => "kIsAudioDecryptingDemuxerStream",
        MediaLogProperty::VideoEncoderName => "kVideoEncoderName",
        MediaLogProperty::IsPlatformVideoEncoder => "kIsPlatformVideoEncoder",
        MediaLogProperty::AudioDecoderName => "kAudioDecoderName",
        MediaLogProperty::IsPlatformAudioDecoder => "kIsPlatformAudioDecoder",
        MediaLogProperty::AudioTracks => "kAudioTracks",
        MediaLogProperty::VideoTracks => "kVideoTracks",
        MediaLogProperty::Framerate => "kFramerate",
        MediaLogProperty::VideoPlaybackRoughness => "kVideoPlaybackRoughness",
        MediaLogProperty::VideoPlaybackFreezingRatio => "kVideoPlaybackFreezingRatio",
        MediaLogProperty::HlsBufferedRanges => "kHlsBufferedRanges",
    }
}

/// The C++ `MediaLogPropertyTypeSupport<P, T>`: the property that a marker
/// type stands for, and the type of its value.
pub trait MediaLogPropertyTypeSupport {
    /// The property `P`.
    const PROPERTY: MediaLogProperty;
    /// The value type `T`. Its serialized form is the log value.
    type Value: MediaSerialize + ?Sized;
}

/// Declares a marker type for a property, with its value type.
macro_rules! media_log_property {
    ($(#[$doc:meta])* $marker:ident, $property:ident, $value:ty) => {
        $(#[$doc])*
        pub struct $marker;

        impl MediaLogPropertyTypeSupport for $marker {
            const PROPERTY: MediaLogProperty = MediaLogProperty::$property;
            type Value = $value;
        }
    };
}

media_log_property!(
    /// `kResolution` with a `gfx::Size`.
    ResolutionProperty, Resolution, Size);
media_log_property!(
    /// `kTotalBytes` with an `int64_t`. The value serializes as hex.
    TotalBytesProperty, TotalBytes, i64);
media_log_property!(
    /// `kBitrate` with an `int`.
    BitrateProperty, Bitrate, i32);
media_log_property!(
    /// `kMaxDuration` with a `float`.
    MaxDurationProperty, MaxDuration, f32);
media_log_property!(
    /// `kStartTime` with a `float`.
    StartTimeProperty, StartTime, f32);
media_log_property!(
    /// `kSetCdm` with a `CdmConfig`.
    SetCdmProperty, SetCdm, CdmConfig);
media_log_property!(
    /// `kIsCdmAttached` with a `bool`.
    IsCdmAttachedProperty, IsCdmAttached, bool);
media_log_property!(
    /// `kIsStreaming` with a `bool`.
    IsStreamingProperty, IsStreaming, bool);
media_log_property!(
    /// `kFrameUrl` with a `std::string`.
    FrameUrlProperty, FrameUrl, str);
media_log_property!(
    /// `kFrameTitle` with a `std::string`.
    FrameTitleProperty, FrameTitle, str);
media_log_property!(
    /// `kRendererName` with a `RendererType`.
    RendererNameProperty, RendererName, RendererType);
media_log_property!(
    /// `kVideoDecoderName` with a `VideoDecoderType`.
    VideoDecoderNameProperty, VideoDecoderName, VideoDecoderType);
media_log_property!(
    /// `kIsPlatformVideoDecoder` with a `bool`.
    IsPlatformVideoDecoderProperty, IsPlatformVideoDecoder, bool);
media_log_property!(
    /// `kIsRangeHeaderSupported` with a `bool`.
    IsRangeHeaderSupportedProperty, IsRangeHeaderSupported, bool);
media_log_property!(
    /// `kIsVideoDecryptingDemuxerStream` with a `bool`.
    IsVideoDecryptingDemuxerStreamProperty, IsVideoDecryptingDemuxerStream, bool);
media_log_property!(
    /// `kAudioDecoderName` with an `AudioDecoderType`.
    AudioDecoderNameProperty, AudioDecoderName, AudioDecoderType);
media_log_property!(
    /// `kIsPlatformAudioDecoder` with a `bool`.
    IsPlatformAudioDecoderProperty, IsPlatformAudioDecoder, bool);
media_log_property!(
    /// `kVideoEncoderName` with a `std::string`.
    VideoEncoderNameProperty, VideoEncoderName, str);
media_log_property!(
    /// `kIsPlatformVideoEncoder` with a `bool`.
    IsPlatformVideoEncoderProperty, IsPlatformVideoEncoder, bool);
media_log_property!(
    /// `kIsAudioDecryptingDemuxerStream` with a `bool`.
    IsAudioDecryptingDemuxerStreamProperty, IsAudioDecryptingDemuxerStream, bool);
media_log_property!(
    /// `kAudioTracks` with a `std::vector<AudioDecoderConfig>`.
    AudioTracksProperty, AudioTracks, Vec<AudioDecoderConfig>);
media_log_property!(
    /// `kFramerate` with a `double`.
    FramerateProperty, Framerate, f64);
media_log_property!(
    /// `kVideoPlaybackRoughness` with a `double`.
    VideoPlaybackRoughnessProperty, VideoPlaybackRoughness, f64);
media_log_property!(
    /// `kVideoPlaybackFreezingRatio` with a `double`.
    VideoPlaybackFreezingRatioProperty, VideoPlaybackFreezingRatio, f64);
media_log_property!(
    /// `kHlsBufferedRanges` with a `Ranges<base::TimeDelta>`.
    HlsBufferedRangesProperty, HlsBufferedRanges, Ranges<TimeDelta>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_tracks_has_its_c_name() {
        assert_eq!(
            media_log_property_key_to_string(MediaLogProperty::VideoTracks),
            "kVideoTracks"
        );
    }
}
