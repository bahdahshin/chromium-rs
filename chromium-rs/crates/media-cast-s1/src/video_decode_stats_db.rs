// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/video_decode_stats_db.{h,cc}`.

use std::ops::AddAssign;

use media_base_s3::video_codecs::VideoCodecProfile;
use media_capture_s1::bucket_utility::{get_fps_bucket, get_size_bucket};
use ui_gfx_s1::geometry::size::Size;

/// `VideoDecodeStatsDB::InitializeCB`.
pub type InitializeCb = Box<dyn FnOnce(bool)>;

/// `VideoDecodeStatsDB::AppendDecodeStatsCB`.
pub type AppendDecodeStatsCb = Box<dyn FnOnce(bool)>;

/// `VideoDecodeStatsDB::GetDecodeStatsCB`. The entry is `None` if there was no
/// data for the key.
pub type GetDecodeStatsCb = Box<dyn FnOnce(bool, Option<DecodeStatsEntry>)>;

/// `VideoDecodeStatsDB::VideoDescKey`: a simple description of video decode
/// complexity, serving as a key to look up the associated
/// [`DecodeStatsEntry`]s in the database.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoDescKey {
    pub codec_profile: VideoCodecProfile,
    pub size: Size,
    pub frame_rate: i32,
    pub key_system: String,
    pub use_hw_secure_codecs: bool,
}

impl VideoDescKey {
    /// `VideoDescKey::MakeBucketedKey`. All keys should be "bucketed" this way.
    ///
    /// The size and the frame rate are bucketed to prevent an explosion of
    /// one-off values in the database, and to add basic guards against
    /// fingerprinting.
    pub fn make_bucketed_key(
        codec_profile: VideoCodecProfile,
        size: Size,
        frame_rate: i32,
        key_system: String,
        use_hw_secure_codecs: bool,
    ) -> Self {
        Self::new(
            codec_profile,
            get_size_bucket(size),
            get_fps_bucket(f64::from(frame_rate)),
            key_system,
            use_hw_secure_codecs,
        )
    }

    /// `VideoDescKey::VideoDescKey`. Private in C++: keys are made with
    /// [`VideoDescKey::make_bucketed_key`].
    fn new(
        codec_profile: VideoCodecProfile,
        size: Size,
        frame_rate: i32,
        key_system: String,
        use_hw_secure_codecs: bool,
    ) -> Self {
        // use_hw_secure_codecs = true -> we must have a key system.
        debug_assert!(!use_hw_secure_codecs || !key_system.is_empty());
        Self {
            codec_profile,
            size,
            frame_rate,
            key_system,
            use_hw_secure_codecs,
        }
    }

    /// `VideoDescKey::Serialize`: a concise string representation of the key
    /// for storing in the database.
    pub fn serialize(&self) -> String {
        let video_part = format!(
            "{}|{}x{}|{}",
            self.codec_profile as i32,
            self.size.width(),
            self.size.height(),
            self.frame_rate
        );
        // The EME part is empty for non-EME stats, to preserve backward compat
        // with pre-EME clear stats.
        let mut eme_part = String::new();
        if !self.key_system.is_empty() {
            const IS_HW_SECURE: &str = "is_hw_secure";
            const NOT_HW_SECURE: &str = "not_hw_secure";
            eme_part = format!(
                "|{}|{}",
                self.key_system,
                if self.use_hw_secure_codecs {
                    IS_HW_SECURE
                } else {
                    NOT_HW_SECURE
                }
            );
        }
        video_part + &eme_part
    }

    /// `VideoDescKey::ToLogString`. For debug logging, not interchangeable with
    /// [`VideoDescKey::serialize`].
    pub fn to_log_string(&self) -> String {
        format!("Key {{{}}}", self.serialize())
    }
}

/// `VideoDecodeStatsDB::DecodeStatsEntry`: the stats saved for a given
/// [`VideoDescKey`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecodeStatsEntry {
    pub frames_decoded: u64,
    pub frames_dropped: u64,
    pub frames_power_efficient: u64,
}

impl DecodeStatsEntry {
    /// `DecodeStatsEntry::DecodeStatsEntry`.
    pub fn new(frames_decoded: u64, frames_dropped: u64, frames_power_efficient: u64) -> Self {
        Self {
            frames_decoded,
            frames_dropped,
            frames_power_efficient,
        }
    }

    /// `DecodeStatsEntry::ToLogString`.
    pub fn to_log_string(&self) -> String {
        format!(
            "DecodeStatsEntry {{frames decoded:{}, dropped:{}, power efficient:{}}}",
            self.frames_decoded, self.frames_dropped, self.frames_power_efficient
        )
    }
}

impl AddAssign<&DecodeStatsEntry> for DecodeStatsEntry {
    /// `DecodeStatsEntry::operator+=`: adds the stats of `right`. The counts are
    /// unsigned in C++, so they wrap around.
    fn add_assign(&mut self, right: &DecodeStatsEntry) {
        self.frames_decoded = self.frames_decoded.wrapping_add(right.frames_decoded);
        self.frames_dropped = self.frames_dropped.wrapping_add(right.frames_dropped);
        self.frames_power_efficient = self
            .frames_power_efficient
            .wrapping_add(right.frames_power_efficient);
    }
}

/// `media::VideoDecodeStatsDB`: stores the decode stats of each key.
///
/// The callbacks are run on the task queue of the implementation, never inside
/// the call that takes them.
pub trait VideoDecodeStatsDB {
    /// `VideoDecodeStatsDB::Initialize`. Initialization must complete before
    /// other calls. It must be run again after [`VideoDecodeStatsDB::clear_stats`]
    /// and its completion callback.
    fn initialize(&mut self, init_cb: InitializeCb);

    /// `VideoDecodeStatsDB::AppendDecodeStats`: appends `entry` to the entry of
    /// `key`, creating it if needed. `append_done_cb` receives whether the save
    /// succeeded.
    fn append_decode_stats(
        &mut self,
        key: &VideoDescKey,
        entry: &DecodeStatsEntry,
        append_done_cb: AppendDecodeStatsCb,
    );

    /// `VideoDecodeStatsDB::GetDecodeStats`: returns the stats of `key`, and
    /// whether the call succeeded.
    fn get_decode_stats(&mut self, key: &VideoDescKey, get_stats_cb: GetDecodeStatsCb);

    /// `VideoDecodeStatsDB::ClearStats`: clears all statistics from the DB.
    fn clear_stats(&mut self, clear_done_cb: Box<dyn FnOnce()>);
}
