// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_tracks.h` and `media_tracks.cc`.
//!
//! [`MediaTracks`] owns the tracks of a bytestream and the decoder config of
//! each track, keyed by the stream's track id.

use std::collections::BTreeMap;

use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::media_track::{
    MediaTrack, MediaTrackId, MediaTrackKind, MediaTrackLabel, MediaTrackLanguage, MediaTrackType,
};
use media_base_s5::stream_parser::TrackId;
use media_base_s5::video_decoder_config::VideoDecoderConfig;

/// The tracks of a bytestream, in the order they were added. Each track is
/// boxed, so the pointers returned by `add_audio_track` and `add_video_track`
/// stay valid while the collection grows.
pub type MediaTracksCollection = Vec<Box<MediaTrack>>;

/// A map from the stream's track id to a decoder config.
pub type ConfigMap<T> = BTreeMap<TrackId, T>;

/// The tracks of a bytestream, with their decoder configs.
#[derive(Debug, Default)]
pub struct MediaTracks {
    tracks: MediaTracksCollection,
    audio_configs: ConfigMap<AudioDecoderConfig>,
    video_configs: ConfigMap<VideoDecoderConfig>,
    // The configs that `get_audio_config` and `get_video_config` return for an
    // unknown track id. The C++ code uses a static `NoDestructor` object.
    invalid_audio_config: AudioDecoderConfig,
    invalid_video_config: VideoDecoderConfig,
}

impl MediaTracks {
    /// Creates an empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an audio track. `stream_id` must identify the track uniquely within
    /// the bytestream.
    ///
    /// # Panics
    ///
    /// Panics if a track with the same `stream_id` already has an audio config.
    /// The C++ `CHECK` fails in the same case. A config that is not valid only
    /// fails a debug assertion.
    #[allow(clippy::too_many_arguments)]
    pub fn add_audio_track(
        &mut self,
        config: &AudioDecoderConfig,
        enabled: bool,
        stream_id: TrackId,
        kind: &MediaTrackKind,
        label: &MediaTrackLabel,
        language: &MediaTrackLanguage,
        exclusive: bool,
    ) -> &mut MediaTrack {
        debug_assert!(config.is_valid_config());
        assert!(!self.audio_configs.contains_key(&stream_id));
        let track = Box::new(MediaTrack::new(
            MediaTrackType::Audio,
            stream_id,
            MediaTrackId::new(""),
            kind.clone(),
            label.clone(),
            language.clone(),
            enabled,
            exclusive,
        ));
        self.tracks.push(track);
        self.audio_configs.insert(stream_id, config.clone());
        self.last_track_mut()
    }

    /// Adds a video track. `stream_id` must identify the track uniquely within
    /// the bytestream. Video tracks are always exclusive.
    ///
    /// # Panics
    ///
    /// Panics if a track with the same `stream_id` already has a video config.
    #[allow(clippy::too_many_arguments)]
    pub fn add_video_track(
        &mut self,
        config: &VideoDecoderConfig,
        enabled: bool,
        stream_id: TrackId,
        kind: &MediaTrackKind,
        label: &MediaTrackLabel,
        language: &MediaTrackLanguage,
    ) -> &mut MediaTrack {
        debug_assert!(config.is_valid_config());
        assert!(!self.video_configs.contains_key(&stream_id));
        let track = Box::new(MediaTrack::new(
            MediaTrackType::Video,
            stream_id,
            MediaTrackId::new(""),
            kind.clone(),
            label.clone(),
            language.clone(),
            enabled,
            true,
        ));
        self.tracks.push(track);
        self.video_configs.insert(stream_id, config.clone());
        self.last_track_mut()
    }

    /// Returns the tracks, in the order they were added.
    pub fn tracks(&self) -> &MediaTracksCollection {
        &self.tracks
    }

    /// Returns the audio configs, keyed by track id.
    pub fn get_audio_configs(&self) -> &ConfigMap<AudioDecoderConfig> {
        &self.audio_configs
    }

    /// Returns the video configs, keyed by track id.
    pub fn get_video_configs(&self) -> &ConfigMap<VideoDecoderConfig> {
        &self.video_configs
    }

    /// Returns the audio config of the track `stream_id`. For an unknown id it
    /// returns an invalid default config.
    pub fn get_audio_config(&self, stream_id: TrackId) -> &AudioDecoderConfig {
        match self.audio_configs.get(&stream_id) {
            Some(config) => config,
            None => &self.invalid_audio_config,
        }
    }

    /// Returns the video config of the track `stream_id`. For an unknown id it
    /// returns an invalid default config.
    pub fn get_video_config(&self, stream_id: TrackId) -> &VideoDecoderConfig {
        match self.video_configs.get(&stream_id) {
            Some(config) => config,
            None => &self.invalid_video_config,
        }
    }

    fn last_track_mut(&mut self) -> &mut MediaTrack {
        // A track was pushed just before this call, so the vector is not empty.
        // The `Box` keeps the track at a stable address.
        match self.tracks.last_mut() {
            Some(track) => track,
            None => unreachable!("a track is added before this is called"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s2::video_transformation::VideoTransformation;
    use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
    use media_base_s4::video_color_space::VideoColorSpace;
    use media_base_s5::video_decoder_config::AlphaMode;
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;

    fn valid_audio_config() -> AudioDecoderConfig {
        AudioDecoderConfig::new(
            AudioCodec::Aac,
            SampleFormat::F32,
            ChannelLayoutConfig::new(ChannelLayout::Stereo, 2),
            48000,
            &[],
            EncryptionScheme::Unencrypted,
        )
    }

    fn valid_video_config() -> VideoDecoderConfig {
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
        config
    }

    #[test]
    fn empty_collection() {
        let tracks = MediaTracks::new();
        assert!(tracks.tracks().is_empty());
        assert!(tracks.get_audio_configs().is_empty());
        assert!(tracks.get_video_configs().is_empty());
        assert!(!tracks.get_audio_config(1).is_valid_config());
        assert!(!tracks.get_video_config(1).is_valid_config());
    }

    #[test]
    fn add_audio_and_video_tracks() {
        let mut tracks = MediaTracks::new();
        let kind = MediaTrackKind::new("main");
        let label = MediaTrackLabel::new("label");
        let language = MediaTrackLanguage::new("en");

        let audio = tracks.add_audio_track(
            &valid_audio_config(),
            true,
            1,
            &kind,
            &label,
            &language,
            false,
        );
        assert_eq!(audio.type_(), MediaTrackType::Audio);
        assert_eq!(audio.stream_id(), 1);
        assert!(audio.enabled());
        assert!(!audio.exclusive());
        assert!(audio.track_id().is_empty());

        let video =
            tracks.add_video_track(&valid_video_config(), false, 2, &kind, &label, &language);
        assert_eq!(video.type_(), MediaTrackType::Video);
        assert_eq!(video.stream_id(), 2);
        assert!(!video.enabled());
        // Video tracks are always exclusive.
        assert!(video.exclusive());

        assert_eq!(tracks.tracks().len(), 2);
        assert_eq!(tracks.get_audio_configs().len(), 1);
        assert_eq!(tracks.get_video_configs().len(), 1);
        assert!(tracks.get_audio_config(1).is_valid_config());
        assert!(tracks.get_video_config(2).is_valid_config());
        assert!(!tracks.get_audio_config(2).is_valid_config());
        assert!(!tracks.get_video_config(1).is_valid_config());
    }

    #[test]
    #[should_panic]
    fn duplicate_audio_stream_id_panics() {
        let mut tracks = MediaTracks::new();
        let kind = MediaTrackKind::new("");
        let label = MediaTrackLabel::new("");
        let language = MediaTrackLanguage::new("");
        tracks.add_audio_track(
            &valid_audio_config(),
            true,
            5,
            &kind,
            &label,
            &language,
            true,
        );
        tracks.add_audio_track(
            &valid_audio_config(),
            true,
            5,
            &kind,
            &label,
            &language,
            true,
        );
    }
}
