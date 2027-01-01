// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/webrtc_video_stats_db.h` and `.cc`.
//!
//! [`WebrtcVideoStatsDB`] is the interface of the stats database. The C++
//! static functions that read the field trial parameters of
//! `WebrtcMediaCapabilitiesParameters` take the feature list as an argument:
//! the Rust feature state is not global, so the caller passes the one to use.
//! The C++ `base::Days` is `TimeDelta::from_days`.

use std::collections::BTreeMap;

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::strings::string_to_int;
use chromium_base::time::TimeDelta;
use media_base_s2::media_switches::WEBRTC_MEDIA_CAPABILITIES_PARAMETERS;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_capture_s1::bucket_utility::get_webrtc_pixels_bucket;

/// Default value for maximum number of days until a stats entry is considered
/// expired.
const MAX_DAYS_TO_KEEP_STATS_DEFAULT: i32 = 30;

/// Default value for maximum number of stats entries per config.
const MAX_ENTRIES_PER_CONFIG_DEFAULT: i32 = 10;

/// Field trial parameter names. The name of the entries per config parameter
/// is misspelt in the C++, and is kept as it is, since it is the name of the
/// field trial parameter.
const MAX_DAYS_TO_KEEP_STATS_PARAM_NAME: &str = "db_days_to_keep_stats";
const MAX_ENTRIES_PER_CONFIG_PARAM_NAME: &str = "db_max_entries_per_cpnfig";

const MAX_DAYS_TO_KEEP_STATS: FeatureParam<i32> = FeatureParam {
    feature: &WEBRTC_MEDIA_CAPABILITIES_PARAMETERS,
    name: MAX_DAYS_TO_KEEP_STATS_PARAM_NAME,
    default: MAX_DAYS_TO_KEEP_STATS_DEFAULT,
};

const MAX_ENTRIES_PER_CONFIG: FeatureParam<i32> = FeatureParam {
    feature: &WEBRTC_MEDIA_CAPABILITIES_PARAMETERS,
    name: MAX_ENTRIES_PER_CONFIG_PARAM_NAME,
    default: MAX_ENTRIES_PER_CONFIG_DEFAULT,
};

/// Group similar codec profiles to the same entry. Returns
/// `VIDEO_CODEC_PROFILE_UNKNOWN` if `codec_profile` is outside the valid range or
/// not tracked. The reason to not track all codec profiles is to limit the
/// fingerprinting surface.
fn get_webrtc_codec_profile_bucket(codec_profile: VideoCodecProfile) -> VideoCodecProfile {
    // The values of the profile ranges of media/base/video_codecs.h.
    let profile = codec_profile as i32;
    // H264PROFILE_MIN ..= H264PROFILE_MAX
    if (VideoCodecProfile::H264Baseline as i32..=VideoCodecProfile::H264MultiviewHigh as i32)
        .contains(&profile)
    {
        return VideoCodecProfile::H264Baseline;
    }
    // VP8PROFILE_MIN ..= VP8PROFILE_MAX
    if profile == VideoCodecProfile::Vp8Any as i32 {
        return VideoCodecProfile::Vp8Any;
    }
    if profile == VideoCodecProfile::Vp9Profile0 as i32 {
        return VideoCodecProfile::Vp9Profile0;
    }
    if profile == VideoCodecProfile::Vp9Profile2 as i32 {
        return VideoCodecProfile::Vp9Profile2;
    }
    // AV1PROFILE_MIN ..= AV1PROFILE_MAX
    if (VideoCodecProfile::Av1ProfileMain as i32..=VideoCodecProfile::Av1ProfilePro as i32)
        .contains(&profile)
    {
        return VideoCodecProfile::Av1ProfileMain;
    }
    VideoCodecProfile::Unknown
}

/// Simple description of video encode/decode complexity, serving as a key to
/// look up associated VideoStatsEntries in the database. The C++
/// `WebrtcVideoStatsDB::VideoDescKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoDescKey {
    pub is_decode_stats: bool,
    pub codec_profile: VideoCodecProfile,
    pub hardware_accelerated: bool,
    pub pixels: i32,
}

impl VideoDescKey {
    /// All keys are "bucketed" using `make_bucketed_key`.
    fn new(
        is_decode_stats: bool,
        codec_profile: VideoCodecProfile,
        hardware_accelerated: bool,
        pixels: i32,
    ) -> Self {
        Self {
            is_decode_stats,
            codec_profile,
            hardware_accelerated,
            pixels,
        }
    }

    /// `VideoDescKey::MakeBucketedKey()`. Buckets the pixel size to prevent an
    /// explosion of one-off values in the database, and adds basic guards against
    /// fingerprinting.
    pub fn make_bucketed_key(
        is_decode_stats: bool,
        codec_profile: VideoCodecProfile,
        hardware_accelerated: bool,
        pixels: i32,
    ) -> Self {
        Self::new(
            is_decode_stats,
            get_webrtc_codec_profile_bucket(codec_profile),
            hardware_accelerated,
            get_webrtc_pixels_bucket(pixels),
        )
    }

    /// Returns a concise string representation of the key for storing in DB.
    pub fn serialize(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.is_decode_stats as i32,
            self.codec_profile as i32,
            self.hardware_accelerated as i32,
            self.pixels
        )
    }

    /// Returns a concise string representation of the key without pixels for
    /// querying the DB.
    pub fn serialize_without_pixels(&self) -> String {
        format!(
            "{}|{}|{}|",
            self.is_decode_stats as i32,
            self.codec_profile as i32,
            self.hardware_accelerated as i32
        )
    }

    /// For debug logging. NOT interchangeable with [`Self::serialize`].
    pub fn to_log_string_for_debug(&self) -> String {
        format!("Key {{{}}}", self.serialize())
    }

    /// `ParsePixelsFromKey()`: the number after the last `|` of `key`, if the last
    /// separator is at index 5 or later, is not the last byte, and the text after
    /// it is an integer.
    pub fn parse_pixels_from_key(key: &[u8]) -> Option<i32> {
        const MINIMUM_INDEX_OF_LAST_SEPARATOR: usize = 5;
        let last_separator_index = key.iter().rposition(|&byte| byte == b'|')?;
        if last_separator_index < MINIMUM_INDEX_OF_LAST_SEPARATOR
            || last_separator_index + 1 >= key.len()
        {
            return None;
        }
        // The C++ parses from the character after the separator to the end of the
        // string. Text that is not UTF-8 is not a number.
        let pixels_text = std::str::from_utf8(&key[last_separator_index + 1..]).ok()?;
        string_to_int::<i32>(pixels_text)
    }
}

/// The statistics of one encode or decode run. The C++
/// `WebrtcVideoStatsDB::VideoStats`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoStats {
    pub timestamp: f64,
    pub frames_processed: u32,
    pub key_frames_processed: u32,
    pub p99_processing_time_ms: f32,
}

impl VideoStats {
    /// `VideoStats(timestamp, frames_processed, key_frames_processed,
    /// p99_processing_time_ms)`.
    pub fn new_with_timestamp(
        timestamp: f64,
        frames_processed: u32,
        key_frames_processed: u32,
        p99_processing_time_ms: f32,
    ) -> Self {
        debug_assert!(p99_processing_time_ms >= 0.0);
        Self {
            timestamp,
            frames_processed,
            key_frames_processed,
            p99_processing_time_ms,
        }
    }

    /// `VideoStats(frames_processed, key_frames_processed,
    /// p99_processing_time_ms)`, with a timestamp of `0.0`.
    pub fn new(
        frames_processed: u32,
        key_frames_processed: u32,
        p99_processing_time_ms: f32,
    ) -> Self {
        Self::new_with_timestamp(
            0.0,
            frames_processed,
            key_frames_processed,
            p99_processing_time_ms,
        )
    }

    /// For debug logging.
    pub fn to_log_string(&self) -> String {
        format!(
            "VideoStats {{Frames processed:{}, key frames processed:{}, p99 processing time:{:.2}}}",
            self.frames_processed, self.key_frames_processed, self.p99_processing_time_ms
        )
    }
}

/// VideoStatsEntry saved to identify the capabilities related to a given
/// `VideoDescKey`.
pub type VideoStatsEntry = Vec<VideoStats>;

/// VideoStatsCollection is used to return a collection of entries corresponding
/// to a certain key except for the number of pixels used. The number of pixels is
/// instead used as a key in the map for each VideoStatsEntry.
pub type VideoStatsCollection = BTreeMap<i32, VideoStatsEntry>;

/// The maximum number of pixels that a stats key can have without being
/// considered out of range. This is used in sanity checks and is higher than the
/// maximum pixels value that can be saved to the database.
pub const PIXELS_ABSOLUTE_MAX_VALUE: i32 = 10 * 3840 * 2160;

/// The minimum number of pixels that a stats key can have to be considered to be
/// saved to the database. Set to 80% of the minimum pixels bucket.
pub const PIXELS_MIN_VALUE_TO_SAVE: i32 = (0.8 * 1280.0 * 720.0) as i32;

/// The maximum number of pixels that a stats key can have to be considered to be
/// saved to the database. Set to 120% of the largest pixels bucket.
pub const PIXELS_MAX_VALUE_TO_SAVE: i32 = (1.2 * 3840.0 * 2160.0) as i32;

/// The minimum number of frames processed that a stats entry is based on. The
/// 99th percentile is not useful for anything less than 100 samples.
pub const FRAMES_PROCESSED_MIN_VALUE: u32 = 100;

/// The maximum number of frames processed that a stats entry is based on. Expected
/// max number is around 30000.
pub const FRAMES_PROCESSED_MAX_VALUE: u32 = 60000;

/// Minimum valid 99th percentile of the processing time, which is either the time
/// needed for encoding or decoding.
pub const P99_PROCESSING_TIME_MIN_VALUE_MS: f32 = 0.0;

/// Maximum valid 99th percentile of the processing time, which is either the time
/// needed for encoding or decoding.
pub const P99_PROCESSING_TIME_MAX_VALUE_MS: f32 = 10000.0;

/// `WebrtcVideoStatsDB::GetMaxEntriesPerConfig()`: the number of stats entries that
/// are stored per configuration. The oldest stats entry is discarded when new stats
/// are added if the list is already full.
pub fn get_max_entries_per_config(features: &FeatureList) -> i32 {
    MAX_ENTRIES_PER_CONFIG.get(features)
}

/// `WebrtcVideoStatsDB::GetMaxTimeToKeepStats()`: the number of days after which a
/// stats entry is discarded. This avoids users getting stuck with a bad
/// capability prediction that may have been due to one-off circumstances.
pub fn get_max_time_to_keep_stats(features: &FeatureList) -> TimeDelta {
    TimeDelta::from_days(i64::from(MAX_DAYS_TO_KEEP_STATS.get(features)))
}

/// The interface that the media capabilities services use to store and retrieve
/// video encoding and decoding performance statistics.
pub trait WebrtcVideoStatsDB {
    /// Runs the asynchronous initialization of the database. Initialization must
    /// complete before the other methods are called. `init_cb` receives whether
    /// the initialization succeeded.
    fn initialize(&mut self, init_cb: Box<dyn FnOnce(bool)>);

    /// Appends `video_stats` to the existing entry associated with `key`, and
    /// creates a new entry if none exists. The operation is asynchronous, so the
    /// caller must be aware of race conditions when calling this for the same
    /// `key` close to other calls. `append_done_cb` receives whether the save
    /// succeeded.
    fn append_video_stats(
        &mut self,
        key: &VideoDescKey,
        video_stats: &VideoStats,
        append_done_cb: Box<dyn FnOnce(bool)>,
    );

    /// Returns the stats associated with `key`. `get_stats_cb` receives whether the
    /// call was successful, and the entry, which is `None` if there was no data
    /// associated with `key`.
    fn get_video_stats(
        &mut self,
        key: &VideoDescKey,
        get_stats_cb: Box<dyn FnOnce(bool, Option<VideoStatsEntry>)>,
    );

    /// Returns a collection of stats associated with `key` disregarding pixels.
    /// `get_stats_cb` receives whether the call was successful, and the collection,
    /// which is `None` if there was no data associated with `key`.
    fn get_video_stats_collection(
        &mut self,
        key: &VideoDescKey,
        get_stats_cb: Box<dyn FnOnce(bool, Option<VideoStatsCollection>)>,
    );

    /// Clears all statistics from the DB, then runs `clear_done_cb`.
    fn clear_stats(&mut self, clear_done_cb: Box<dyn FnOnce()>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_keys() {
        let key = VideoDescKey::new(true, VideoCodecProfile::H264High, false, 921_600);
        assert_eq!(key.serialize(), "1|3|0|921600");
        assert_eq!(key.serialize_without_pixels(), "1|3|0|");
        assert_eq!(key.to_log_string_for_debug(), "Key {1|3|0|921600}");
    }

    #[test]
    fn parse_pixels_from_key_reads_the_last_field() {
        let key = VideoDescKey::new(false, VideoCodecProfile::Vp8Any, true, 921_600);
        assert_eq!(
            VideoDescKey::parse_pixels_from_key(key.serialize().as_bytes()),
            Some(921_600)
        );
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"0|11|1|"), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"0|11|1|x"), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"1|2|3|+7"), Some(7));
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"0|1|"), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"|||||12|\xff"), None);
    }

    #[test]
    fn make_bucketed_key_groups_profiles() {
        let key =
            VideoDescKey::make_bucketed_key(true, VideoCodecProfile::H264High, true, 1280 * 720);
        assert_eq!(key.codec_profile, VideoCodecProfile::H264Baseline);
        assert!(key.hardware_accelerated);
        let unknown = VideoDescKey::make_bucketed_key(false, VideoCodecProfile::HevcMain, false, 0);
        assert_eq!(unknown.codec_profile, VideoCodecProfile::Unknown);
        let av1 =
            VideoDescKey::make_bucketed_key(false, VideoCodecProfile::Av1ProfileHigh, false, 0);
        assert_eq!(av1.codec_profile, VideoCodecProfile::Av1ProfileMain);
    }

    #[test]
    fn video_stats_constructors_and_log_string() {
        let stats = VideoStats::new(1000, 10, 2.5);
        assert_eq!(stats.timestamp, 0.0);
        assert_eq!(
            stats.to_log_string(),
            "VideoStats {Frames processed:1000, key frames processed:10, p99 processing time:2.50}"
        );
        let stamped = VideoStats::new_with_timestamp(5.0, 1, 0, 0.0);
        assert_eq!(stamped.timestamp, 5.0);
    }

    #[test]
    fn constants_match_the_cpp_values() {
        assert_eq!(PIXELS_ABSOLUTE_MAX_VALUE, 82_944_000);
        assert_eq!(PIXELS_MIN_VALUE_TO_SAVE, 737_280);
        assert_eq!(PIXELS_MAX_VALUE_TO_SAVE, 9_953_280);
        assert_eq!(FRAMES_PROCESSED_MIN_VALUE, 100);
        assert_eq!(FRAMES_PROCESSED_MAX_VALUE, 60_000);
    }

    #[test]
    fn field_trial_defaults() {
        let features = FeatureList::default();
        assert_eq!(get_max_entries_per_config(&features), 10);
        assert_eq!(
            get_max_time_to_keep_stats(&features),
            TimeDelta::from_days(30)
        );
    }
}

#[cfg(test)]
mod unittest {
    use super::*;

    /// `WebrtcVideoStatsDB::VideoDescKey::MakeBucketedKey`, with the arguments of
    /// the test.
    fn make_key(
        is_decode_stats: bool,
        codec_profile: VideoCodecProfile,
        hardware_accelerated: bool,
        pixels: i32,
    ) -> VideoDescKey {
        VideoDescKey::make_bucketed_key(
            is_decode_stats,
            codec_profile,
            hardware_accelerated,
            pixels,
        )
    }

    /// The H264 profiles, from `H264PROFILE_MIN` to `H264PROFILE_MAX`.
    const H264_PROFILES: [VideoCodecProfile; 11] = [
        VideoCodecProfile::H264Baseline,
        VideoCodecProfile::H264Main,
        VideoCodecProfile::H264Extended,
        VideoCodecProfile::H264High,
        VideoCodecProfile::H264High10,
        VideoCodecProfile::H264High422,
        VideoCodecProfile::H264High444Predictive,
        VideoCodecProfile::H264ScalableBaseline,
        VideoCodecProfile::H264ScalableHigh,
        VideoCodecProfile::H264StereoHigh,
        VideoCodecProfile::H264MultiviewHigh,
    ];

    /// The AV1 profiles, from `AV1PROFILE_MIN` to `AV1PROFILE_MAX`.
    const AV1_PROFILES: [VideoCodecProfile; 3] = [
        VideoCodecProfile::Av1ProfileMain,
        VideoCodecProfile::Av1ProfileHigh,
        VideoCodecProfile::Av1ProfilePro,
    ];

    #[test]
    fn key_serialization() {
        let key_a = make_key(true, VideoCodecProfile::H264Baseline, true, 1280 * 720);
        assert_eq!(key_a.serialize(), "1|0|1|921600");
        // No hardware acceleration.
        let key_b = make_key(true, VideoCodecProfile::H264Baseline, false, 1280 * 720);
        assert_eq!(key_b.serialize(), "1|0|0|921600");
        // VP9 Profile 2.
        let key_c = make_key(true, VideoCodecProfile::Vp9Profile2, false, 1280 * 720);
        assert_eq!(key_c.serialize(), "1|14|0|921600");
        // Full HD.
        let key_d = make_key(true, VideoCodecProfile::Vp9Profile2, false, 1920 * 1080);
        assert_eq!(key_d.serialize(), "1|14|0|2073600");
        // Encode.
        let key_e = make_key(false, VideoCodecProfile::Vp9Profile2, false, 1920 * 1080);
        assert_eq!(key_e.serialize(), "0|14|0|2073600");
        // 4K.
        let key_f = make_key(true, VideoCodecProfile::Vp9Profile2, false, 3840 * 2160);
        assert_eq!(key_f.serialize(), "1|14|0|8294400");
    }

    #[test]
    fn operator_equals() {
        let key_a = make_key(true, VideoCodecProfile::Vp9Profile0, true, 1280 * 720);
        assert_eq!(key_a, key_a);
        let key_b = key_a;
        assert_eq!(key_a, key_b);
        // Vary each of the fields in `key_a` and verify != `key_a`.
        assert_ne!(
            key_a,
            make_key(false, VideoCodecProfile::Vp9Profile0, true, 1280 * 720)
        );
        assert_ne!(
            key_a,
            make_key(true, VideoCodecProfile::Vp9Profile2, true, 1280 * 720)
        );
        assert_ne!(
            key_a,
            make_key(true, VideoCodecProfile::Vp9Profile0, true, 1920 * 1080)
        );
        assert_ne!(
            key_a,
            make_key(true, VideoCodecProfile::Vp9Profile0, false, 1280 * 720)
        );
    }

    #[test]
    fn pixel_size_bucketting() {
        let key_a = make_key(true, VideoCodecProfile::Vp9Profile0, true, 1280 * 720);
        // Verify that keys are equal even if the pixel size varies slightly.
        for pixel_size_delta in (-10000..=10000).step_by(1000) {
            assert_eq!(
                key_a,
                make_key(
                    true,
                    VideoCodecProfile::Vp9Profile0,
                    true,
                    1280 * 720 + pixel_size_delta
                )
            );
        }
        // Even 0 and negative number of pixels are quantized to the first bucket.
        assert_eq!(
            key_a,
            make_key(true, VideoCodecProfile::Vp9Profile0, true, 0)
        );
        assert_eq!(
            key_a,
            make_key(true, VideoCodecProfile::Vp9Profile0, true, -10)
        );
        // A high number of pixels is quantized to the last bucket.
        let key_b = make_key(true, VideoCodecProfile::Vp9Profile0, true, 3840 * 2160);
        assert_eq!(
            key_b,
            make_key(true, VideoCodecProfile::Vp9Profile0, true, 1_000_000_000)
        );
    }

    #[test]
    fn codec_profile_bucketting() {
        // All H264 profiles are mapped to the same key.
        let key_a = make_key(true, VideoCodecProfile::H264Baseline, true, 1280 * 720);
        for profile in H264_PROFILES {
            assert_eq!(key_a, make_key(true, profile, true, 1280 * 720));
        }
        // VP9 is not mapped to the same key as H264.
        assert_ne!(
            key_a,
            make_key(true, VideoCodecProfile::Vp9Profile0, true, 1280 * 720)
        );
        // All AV1 profiles are mapped to the same key.
        let key_b = make_key(true, VideoCodecProfile::Av1ProfileMain, true, 1280 * 720);
        for profile in AV1_PROFILES {
            assert_eq!(key_b, make_key(true, profile, true, 1280 * 720));
        }
        // Verify that the standard profiles are correctly returned.
        let key_c = make_key(true, VideoCodecProfile::Vp8Any, true, 1280 * 720);
        assert_eq!(key_c.codec_profile, VideoCodecProfile::Vp8Any);
        let key_d = make_key(true, VideoCodecProfile::Vp9Profile0, true, 1280 * 720);
        assert_eq!(key_d.codec_profile, VideoCodecProfile::Vp9Profile0);
        let key_e = make_key(true, VideoCodecProfile::Vp9Profile2, true, 1280 * 720);
        assert_eq!(key_e.codec_profile, VideoCodecProfile::Vp9Profile2);
        // Dolby vision is currently not supported by WebRTC and therefore not
        // tracked.
        let key_f = make_key(
            true,
            VideoCodecProfile::DolbyVisionProfile8,
            true,
            1280 * 720,
        );
        assert_eq!(key_f.codec_profile, VideoCodecProfile::Unknown);
    }

    #[test]
    fn parse_pixels_from_key() {
        // Valid formats on the form: "0|XX|1|YYY"
        // HD
        let key_a = make_key(true, VideoCodecProfile::H264Baseline, true, 1280 * 720);
        assert_eq!(
            Some(key_a.pixels),
            VideoDescKey::parse_pixels_from_key(key_a.serialize().as_bytes())
        );
        // Full HD.
        let key_b = make_key(true, VideoCodecProfile::Vp9Profile2, false, 1920 * 1080);
        assert_eq!(
            Some(key_b.pixels),
            VideoDescKey::parse_pixels_from_key(key_b.serialize().as_bytes())
        );
        // 4K.
        let key_c = make_key(true, VideoCodecProfile::Vp9Profile2, false, 3840 * 2160);
        assert_eq!(
            Some(key_c.pixels),
            VideoDescKey::parse_pixels_from_key(key_c.serialize().as_bytes())
        );
        // Invalid key serializations.
        assert_eq!(VideoDescKey::parse_pixels_from_key(b""), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"|||"), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"|||123"), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"0|1|0|"), None);
        assert_eq!(VideoDescKey::parse_pixels_from_key(b"0|12|0|"), None);
    }
}
