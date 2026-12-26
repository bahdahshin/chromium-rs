// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_serializers.h`. The header has only templates.
//!
//! The C++ `MediaSerializer<T>::Serialize` turns a value into a
//! `base::Value` for the media logs. Here that is the trait
//! [`MediaSerialize`], which each serializable type implements. The C++
//! specialisations for `const T`, `T&`, `std::unique_ptr`, `std::optional`
//! and `std::vector` are the impls for `&T`, `Box<T>`, `Option<T>` and
//! `Vec<T>`. Floats that are not finite serialize as `"unknown"`, and
//! integers as hexadecimal strings, as in the C++.
//!
//! The field helper `FIELD_SERIALIZE(name, value)` is [`set_field`].
//!
//! Types whose Rust crate does not give a serializable value, or whose
//! C++ accessor is private, are not here. See `PORTED.tsv`.

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use media_base_s2::buffering_state::{
    BufferingState, BufferingStateChangeReason, SerializableBufferingState,
    SerializableBufferingStateType, SerializableKind,
};
use media_base_s2::media_serializers_base::serialize_string;
use media_base_s4::picture_in_picture_events_info::{AutoPipInfo, PictureInPictureEventsInfo};
use media_base_s4::status::{status_data_to_value, StatusConstants, StatusData};

/// `internal::MediaSerializer<T>`: a type that can be serialized for the logs.
pub trait MediaSerialize {
    /// `MediaSerializer<T>::Serialize(value)`.
    fn media_serialize(&self) -> Value;
}

/// `MediaSerialize(value)`: serializes `value` with its [`MediaSerialize`]
/// impl.
pub fn media_serialize<T: MediaSerialize + ?Sized>(value: &T) -> Value {
    value.media_serialize()
}

/// `FIELD_SERIALIZE(NAME, CONSTEXPR)`: sets `name` in `result` to the
/// serialized `value`.
pub fn set_field<T: MediaSerialize + ?Sized>(result: &mut Dict, name: &str, value: &T) {
    result.insert(name.to_owned(), value.media_serialize());
}

impl<T: MediaSerialize + ?Sized> MediaSerialize for &T {
    fn media_serialize(&self) -> Value {
        (**self).media_serialize()
    }
}

impl MediaSerialize for Value {
    fn media_serialize(&self) -> Value {
        self.clone()
    }
}

impl MediaSerialize for bool {
    fn media_serialize(&self) -> Value {
        Value::Bool(*self)
    }
}

impl MediaSerialize for i32 {
    fn media_serialize(&self) -> Value {
        Value::Int(*self)
    }
}

/// `MediaSerializer<int64_t>`: the value as `0x` and hexadecimal digits. The
/// C++ prints negative values in two's complement.
impl MediaSerialize for i64 {
    fn media_serialize(&self) -> Value {
        Value::String(format!("0x{:x}", self))
    }
}

/// `MediaSerializer<uint32_t>`: the value as `0x` and hexadecimal digits.
impl MediaSerialize for u32 {
    fn media_serialize(&self) -> Value {
        Value::String(format!("0x{:x}", self))
    }
}

/// `MediaSerializer<double>`: the value, or `"unknown"` if it is not finite.
impl MediaSerialize for f64 {
    fn media_serialize(&self) -> Value {
        if self.is_finite() {
            Value::Double(*self)
        } else {
            Value::String("unknown".to_owned())
        }
    }
}

/// `MediaSerializer<float>`: as `double`.
impl MediaSerialize for f32 {
    fn media_serialize(&self) -> Value {
        f64::from(*self).media_serialize()
    }
}

/// `MediaSerializer<std::string>`. Bytes that are not UTF-8 serialize as "".
impl MediaSerialize for str {
    fn media_serialize(&self) -> Value {
        serialize_string(self.as_bytes())
    }
}

/// `MediaSerializer<std::string>`. Bytes that are not UTF-8 serialize as "".
impl MediaSerialize for String {
    fn media_serialize(&self) -> Value {
        serialize_string(self.as_bytes())
    }
}

/// `MediaSerializer<std::vector<T>>`: a list of the serialized elements.
impl<T: MediaSerialize> MediaSerialize for Vec<T> {
    fn media_serialize(&self) -> Value {
        let result: List = self.iter().map(MediaSerialize::media_serialize).collect();
        Value::List(result)
    }
}

/// `MediaSerializer<MediaTrack::Id>`: the ID text.
impl MediaSerialize for media_base_s5::media_track::MediaTrackId {
    fn media_serialize(&self) -> Value {
        Value::String(self.value().to_owned())
    }
}

/// `MediaSerializer<std::optional<T>>`: `"unset"` for an empty optional.
/// `std::unique_ptr` has no counterpart: a null pointer is `None` in Rust, and
/// it serializes as `"unset"` here.
impl<T: MediaSerialize> MediaSerialize for Option<T> {
    fn media_serialize(&self) -> Value {
        match self {
            Some(value) => value.media_serialize(),
            None => Value::String("unset".to_owned()),
        }
    }
}

/// `MediaSerializer<base::TimeDelta>`: the number of seconds.
impl MediaSerialize for TimeDelta {
    fn media_serialize(&self) -> Value {
        self.in_secs_f64().media_serialize()
    }
}

/// `MediaSerializer<media::internal::StatusData>`.
impl MediaSerialize for StatusData {
    fn media_serialize(&self) -> Value {
        status_data_to_value(self)
    }
}

/// `MediaSerializer<media::PictureInPictureEventsInfo::AutoPipInfo>`.
impl MediaSerialize for AutoPipInfo {
    fn media_serialize(&self) -> Value {
        let mut result = Dict::new();
        set_field(
            &mut result,
            "reason",
            PictureInPictureEventsInfo::auto_pip_reason_to_string(self.auto_pip_reason),
        );
        set_field(&mut result, "has_audio_focus", &self.has_audio_focus);
        set_field(&mut result, "is_playing", &self.is_playing);
        set_field(
            &mut result,
            "was_recently_audible",
            &self.was_recently_audible,
        );
        set_field(&mut result, "has_safe_url", &self.has_safe_url);
        set_field(
            &mut result,
            "meets_media_engagement_conditions",
            &self.meets_media_engagement_conditions,
        );
        set_field(
            &mut result,
            "blocked_due_to_content_setting",
            &self.blocked_due_to_content_setting,
        );
        Value::Dict(result)
    }
}

/// `MediaSerializer<BufferingState>`.
impl MediaSerialize for BufferingState {
    fn media_serialize(&self) -> Value {
        let name = match self {
            BufferingState::HaveEnough => "BUFFERING_HAVE_ENOUGH",
            _ => "BUFFERING_HAVE_NOTHING",
        };
        Value::String(name.to_owned())
    }
}

/// `MediaSerializer<BufferingStateChangeReason>`.
impl MediaSerialize for BufferingStateChangeReason {
    fn media_serialize(&self) -> Value {
        let name = match self {
            BufferingStateChangeReason::DemuxerUnderflow => "DEMUXER_UNDERFLOW",
            BufferingStateChangeReason::DecoderUnderflow => "DECODER_UNDERFLOW",
            BufferingStateChangeReason::RemotingNetworkCongestion => "REMOTING_NETWORK_CONGESTION",
            BufferingStateChangeReason::Unknown => "BUFFERING_CHANGE_REASON_UNKNOWN",
        };
        Value::String(name.to_owned())
    }
}

/// `MediaSerializer<SerializableBufferingState<T>>`. The reason is written
/// only if it is known. `for_suspended_start` is written only for the
/// pipeline kind.
impl<T: SerializableKind> MediaSerialize for SerializableBufferingState<T> {
    fn media_serialize(&self) -> Value {
        let mut result = Dict::new();
        set_field(&mut result, "state", &self.state);
        match self.reason {
            BufferingStateChangeReason::Unknown => {}
            reason => set_field(&mut result, "reason", &reason),
        }
        if self.kind() == SerializableBufferingStateType::Pipeline {
            result.insert(
                "for_suspended_start".to_owned(),
                Value::Bool(self.suspended_start),
            );
        }
        Value::Dict(result)
    }
}

/// `MediaSerializer<gfx::Size>`: `ToString()`, as `WxH`.
impl MediaSerialize for ui_gfx_s1::geometry::size::Size {
    fn media_serialize(&self) -> Value {
        Value::String(self.to_string())
    }
}

/// `MediaSerializer<Ranges<T>>`: a list of `[start, end]` pairs.
impl<T: MediaSerialize + Copy + PartialOrd> MediaSerialize for media_base_s4::ranges::Ranges<T> {
    fn media_serialize(&self) -> Value {
        let mut result = List::new();
        for i in 0..self.size() {
            let mut tuple = List::new();
            if let Some(start) = self.start(i) {
                tuple.push(start.media_serialize());
            }
            if let Some(end) = self.end(i) {
                tuple.push(end.media_serialize());
            }
            result.push(Value::List(tuple));
        }
        Value::List(result)
    }
}

/// `MediaSerializer<CdmConfig>`.
impl MediaSerialize for media_base_s1::cdm_config::CdmConfig {
    fn media_serialize(&self) -> Value {
        let mut result = Dict::new();
        set_field(&mut result, "key_system", &self.key_system);
        set_field(
            &mut result,
            "allow_distinctive_identifier",
            &self.allow_distinctive_identifier,
        );
        set_field(
            &mut result,
            "allow_persistent_state",
            &self.allow_persistent_state,
        );
        set_field(
            &mut result,
            "use_hw_secure_codecs",
            &self.use_hw_secure_codecs,
        );
        Value::Dict(result)
    }
}

/// `MediaSerializer<ChannelLayout>`.
impl MediaSerialize for media_base_s1::channel_layout::ChannelLayout {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s1::channel_layout::channel_layout_to_string(*self).to_owned())
    }
}

/// `MediaSerializer<SampleFormat>`.
impl MediaSerialize for media_base_s1::sample_format::SampleFormat {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s1::sample_format::sample_format_to_string(*self).to_owned())
    }
}

/// `MediaSerializer<RendererType>`: `GetRendererName`.
impl MediaSerialize for media_base_s5::renderer::RendererType {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s5::renderer::get_renderer_name(*self).to_owned())
    }
}

/// `MediaSerializer<VideoDecoderType>`: `GetDecoderName`.
impl MediaSerialize for media_base_s5::decoder::VideoDecoderType {
    fn media_serialize(&self) -> Value {
        Value::String(self.get_decoder_name().to_owned())
    }
}

/// `MediaSerializer<AudioDecoderType>`: `GetDecoderName`.
impl MediaSerialize for media_base_s5::decoder::AudioDecoderType {
    fn media_serialize(&self) -> Value {
        Value::String(self.get_decoder_name().to_owned())
    }
}

/// `MediaSerializer<AudioCodec>`: `GetCodecName`.
impl MediaSerialize for media_base_s2::audio_codecs::AudioCodec {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s2::audio_codecs::get_codec_name(*self))
    }
}

/// `MediaSerializer<AudioCodecProfile>`: `GetProfileName`.
impl MediaSerialize for media_base_s2::audio_codecs::AudioCodecProfile {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s2::audio_codecs::get_profile_name(*self))
    }
}

/// `MediaSerializer<VideoCodec>`: `GetCodecName`.
impl MediaSerialize for media_base_s3::video_codecs::VideoCodec {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s3::video_codecs::get_codec_name(*self).to_owned())
    }
}

/// `MediaSerializer<VideoCodecProfile>`: `GetProfileName`.
impl MediaSerialize for media_base_s3::video_codecs::VideoCodecProfile {
    fn media_serialize(&self) -> Value {
        Value::String(media_base_s3::video_codecs::get_profile_name(*self).to_owned())
    }
}

/// `MediaSerializer<AudioDecoderConfig>`.
impl MediaSerialize for media_base_s4::audio_decoder_config::AudioDecoderConfig {
    fn media_serialize(&self) -> Value {
        let mut result = Dict::new();
        set_field(&mut result, "codec", &self.codec());
        set_field(&mut result, "profile", &self.profile());
        set_field(&mut result, "bytes per channel", &self.bytes_per_channel());
        set_field(&mut result, "channel layout", &self.channel_layout());
        set_field(&mut result, "channels", &self.channels());
        set_field(
            &mut result,
            "samples per second",
            &self.samples_per_second(),
        );
        set_field(&mut result, "sample format", &self.sample_format());
        set_field(&mut result, "bytes per frame", &self.bytes_per_frame());
        set_field(&mut result, "codec delay", &self.codec_delay());
        set_field(
            &mut result,
            "has extra data",
            &!self.extra_data().is_empty(),
        );
        set_field(
            &mut result,
            "encryption scheme",
            &self.encryption_scheme().to_string(),
        );
        set_field(
            &mut result,
            "discard decoder delay",
            &self.should_discard_decoder_delay(),
        );
        // The unit is kept in the text, as the C++ does.
        result.insert(
            "seek preroll".to_owned(),
            Value::String(format!("{}us", self.seek_preroll().in_micros())),
        );
        Value::Dict(result)
    }
}

/// `MediaSerializer<PictureInPictureEventsInfo::AutoPipReason>`: the name of
/// the reason.
impl MediaSerialize for media_base_s4::picture_in_picture_events_info::AutoPipReason {
    fn media_serialize(&self) -> Value {
        Value::String(PictureInPictureEventsInfo::auto_pip_reason_to_string(*self).to_owned())
    }
}

/// `MediaSerializer<EncryptionScheme>`: the text of the `operator<<`.
impl MediaSerialize for media_base_s2::encryption_scheme::EncryptionScheme {
    fn media_serialize(&self) -> Value {
        Value::String(self.to_string())
    }
}

/// `MediaSerializer<VideoDecoderConfig::AlphaMode>`.
impl MediaSerialize for media_base_s5::video_decoder_config::AlphaMode {
    fn media_serialize(&self) -> Value {
        let name = match self {
            media_base_s5::video_decoder_config::AlphaMode::HasAlpha => "has_alpha",
            media_base_s5::video_decoder_config::AlphaMode::IsOpaque => "is_opaque",
        };
        Value::String(name.to_owned())
    }
}

/// `MediaSerializer<VideoTransformation>`: the rotation name, and
/// `, mirrored` if the video is mirrored.
impl MediaSerialize for media_base_s2::video_transformation::VideoTransformation {
    fn media_serialize(&self) -> Value {
        let mut rotation =
            media_base_s2::video_transformation::video_rotation_to_string(self.rotation).to_owned();
        if self.mirrored {
            rotation.push_str(", mirrored");
        }
        Value::String(rotation)
    }
}

/// `MediaSerializer<base::Location>`: the file, or "unknown", and the line.
impl MediaSerialize for std::panic::Location<'_> {
    fn media_serialize(&self) -> Value {
        let mut result = Dict::new();
        set_field(&mut result, StatusConstants::FILE_KEY, self.file());
        set_field(
            &mut result,
            StatusConstants::LINE_KEY,
            &(self.line() as i32),
        );
        Value::Dict(result)
    }
}
