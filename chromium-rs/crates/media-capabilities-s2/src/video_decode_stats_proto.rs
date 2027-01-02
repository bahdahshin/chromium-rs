// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The message `media.DecodeStatsProto` of `media/capabilities/video_decode_stats.proto`.
//!
//! The generated C++ class is not in `chromium-proto`, so the fields are
//! written out here. Every field is a plain value, and an unset field is zero,
//! which is the default of each field in the `.proto` file.

/// `media::DecodeStatsProto`: the stats of one key in the database.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DecodeStatsProto {
    /// Count of decoded video frames.
    pub frames_decoded: u64,
    /// Count of dropped video frames. Should not exceed `frames_decoded`.
    pub frames_dropped: u64,
    /// Count of power efficiently decoded frames.
    pub frames_power_efficient: u64,
    /// Time of the last data write, from `Time::InMillisecondsFSinceUnixEpoch()`.
    pub last_write_date: f64,
    /// An unweighted average of dropped frames percentage.
    pub unweighted_average_frames_dropped: f64,
    /// An unweighted average of efficient frames percentage.
    pub unweighted_average_frames_efficient: f64,
    /// Count of playbacks contributing to the unweighted averages.
    pub num_unweighted_playbacks: u64,
}
