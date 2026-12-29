// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/frame_stats.{h,cc}`.
//!
//! `webrtc::DesktopCapturerId::kUnknown` is typed from memory as zero, since the
//! WebRTC headers are not in the source tree. It was not compared with them.

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_proto::remoting::proto::video_stats::{
    FrameStatsMessage, FrameStatsMessage_VideoCodec,
};
use remoting_codec_s1::webrtc_video_encoder::INVALID_SCREEN_ID;

/// `webrtc::DesktopCapturerId::kUnknown`. See the module documentation.
pub const DESKTOP_CAPTURER_ID_UNKNOWN: u32 = 0;

/// The time of the `base::TimeTicks` with the internal value `value`, in
/// microseconds from the origin (`FromInternalValue`).
fn ticks_from_internal_value(value: i64) -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_micros(value))
}

/// The internal value of `ticks` (`ToInternalValue`).
fn ticks_to_internal_value(ticks: TimeTicks) -> i64 {
    ticks.since_origin().in_micros()
}

/// The statistics of one frame, as the host measured them.
#[derive(Clone, Debug, PartialEq)]
pub struct HostFrameStats {
    /// Frame size.
    pub frame_size: i32,
    /// Null for frames that were not sent after a fresh input event.
    pub latest_event_timestamp: TimeTicks,
    /// `TimeDelta::Max()` when unknown.
    pub capture_delay: TimeDelta,
    pub encode_delay: TimeDelta,
    pub capture_pending_delay: TimeDelta,
    pub capture_overhead_delay: TimeDelta,
    pub encode_pending_delay: TimeDelta,
    pub send_pending_delay: TimeDelta,
    pub rtt_estimate: TimeDelta,
    /// -1 when unknown.
    pub bandwidth_estimate_kbps: i32,
    pub capturer_id: u32,
    /// -1 when unknown.
    pub frame_quality: i32,
    /// `webrtc::ScreenId`.
    pub screen_id: i64,
    pub codec: FrameStatsMessage_VideoCodec,
    pub profile: i32,
    /// The rectangle of the frame that the encoder encoded.
    pub encoded_rect_width: i32,
    pub encoded_rect_height: i32,
}

impl Default for HostFrameStats {
    fn default() -> Self {
        Self {
            frame_size: 0,
            latest_event_timestamp: TimeTicks::default(),
            capture_delay: TimeDelta::MAX,
            encode_delay: TimeDelta::MAX,
            capture_pending_delay: TimeDelta::MAX,
            capture_overhead_delay: TimeDelta::MAX,
            encode_pending_delay: TimeDelta::MAX,
            send_pending_delay: TimeDelta::MAX,
            rtt_estimate: TimeDelta::MAX,
            bandwidth_estimate_kbps: -1,
            capturer_id: DESKTOP_CAPTURER_ID_UNKNOWN,
            frame_quality: -1,
            screen_id: INVALID_SCREEN_ID,
            codec: FrameStatsMessage_VideoCodec::UNKNOWN,
            profile: 0,
            encoded_rect_width: 0,
            encoded_rect_height: 0,
        }
    }
}

impl HostFrameStats {
    /// `HostFrameStats::FromFrameStatsMessage()`. The codec, profile and encoded
    /// rectangle of the message are not read, as in the C++ code.
    pub fn from_frame_stats_message(message: &FrameStatsMessage) -> HostFrameStats {
        let mut result = HostFrameStats {
            frame_size: message.frame_size(),
            ..HostFrameStats::default()
        };
        if message.has_latest_event_timestamp() {
            result.latest_event_timestamp =
                ticks_from_internal_value(message.latest_event_timestamp());
        }
        if message.has_capture_time_ms() {
            result.capture_delay = TimeDelta::from_millis(i64::from(message.capture_time_ms()));
        }
        if message.has_encode_time_ms() {
            result.encode_delay = TimeDelta::from_millis(i64::from(message.encode_time_ms()));
        }
        if message.has_capture_pending_time_ms() {
            result.capture_pending_delay =
                TimeDelta::from_millis(i64::from(message.capture_pending_time_ms()));
        }
        if message.has_capture_overhead_time_ms() {
            result.capture_overhead_delay =
                TimeDelta::from_millis(i64::from(message.capture_overhead_time_ms()));
        }
        if message.has_encode_pending_time_ms() {
            result.encode_pending_delay =
                TimeDelta::from_millis(i64::from(message.encode_pending_time_ms()));
        }
        if message.has_send_pending_time_ms() {
            result.send_pending_delay =
                TimeDelta::from_millis(i64::from(message.send_pending_time_ms()));
        }
        if message.has_rtt_estimate_ms() {
            result.rtt_estimate = TimeDelta::from_millis(i64::from(message.rtt_estimate_ms()));
        }
        if message.has_bandwidth_estimate_kbps() {
            result.bandwidth_estimate_kbps = message.bandwidth_estimate_kbps();
        }
        if message.has_capturer_id() {
            result.capturer_id = message.capturer_id();
        }
        if message.has_frame_quality() {
            // The C++ unsigned to signed conversion wraps, and so does this cast.
            result.frame_quality = message.frame_quality() as i32;
        }
        if message.has_screen_id() {
            result.screen_id = message.screen_id();
        }
        result
    }

    /// `HostFrameStats::ToFrameStatsMessage()`. Each time is stored in whole
    /// milliseconds, truncated to 32 bits as the protocol field is.
    pub fn to_frame_stats_message(&self, message_out: &mut FrameStatsMessage) {
        message_out.frame_size = Some(self.frame_size);

        if !self.latest_event_timestamp.is_null() {
            message_out.latest_event_timestamp =
                Some(ticks_to_internal_value(self.latest_event_timestamp));
        }
        if self.capture_delay != TimeDelta::MAX {
            message_out.capture_time_ms = Some(self.capture_delay.in_millis() as i32);
        }
        if self.encode_delay != TimeDelta::MAX {
            message_out.encode_time_ms = Some(self.encode_delay.in_millis() as i32);
        }
        if self.capture_pending_delay != TimeDelta::MAX {
            message_out.capture_pending_time_ms =
                Some(self.capture_pending_delay.in_millis() as i32);
        }
        if self.capture_overhead_delay != TimeDelta::MAX {
            message_out.capture_overhead_time_ms =
                Some(self.capture_overhead_delay.in_millis() as i32);
        }
        if self.encode_pending_delay != TimeDelta::MAX {
            message_out.encode_pending_time_ms = Some(self.encode_pending_delay.in_millis() as i32);
        }
        if self.send_pending_delay != TimeDelta::MAX {
            message_out.send_pending_time_ms = Some(self.send_pending_delay.in_millis() as i32);
        }
        if self.rtt_estimate != TimeDelta::MAX {
            message_out.rtt_estimate_ms = Some(self.rtt_estimate.in_millis() as i32);
        }
        if self.bandwidth_estimate_kbps >= 0 {
            message_out.bandwidth_estimate_kbps = Some(self.bandwidth_estimate_kbps);
        }
        if self.capturer_id != DESKTOP_CAPTURER_ID_UNKNOWN {
            message_out.capturer_id = Some(self.capturer_id);
        }
        if self.frame_quality != -1 {
            // The C++ signed to unsigned conversion wraps, and so does this cast.
            message_out.frame_quality = Some(self.frame_quality as u32);
        }
        if self.screen_id != INVALID_SCREEN_ID {
            message_out.screen_id = Some(self.screen_id);
        }
        message_out.codec = Some(self.codec);
        message_out.profile = Some(self.profile);
        message_out.encoded_rect_width = Some(self.encoded_rect_width);
        message_out.encoded_rect_height = Some(self.encoded_rect_height);
    }
}

/// The times at which a client received, decoded and rendered a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientFrameStats {
    pub time_received: TimeTicks,
    pub time_decoded: TimeTicks,
    pub time_rendered: TimeTicks,
}

/// The statistics of one frame, from the host and the client.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameStats {
    pub host_stats: HostFrameStats,
    pub client_stats: ClientFrameStats,
}

/// `FrameStatsConsumer`: receives the statistics of each frame.
pub trait FrameStatsConsumer {
    fn on_video_frame_stats(&mut self, stats: &FrameStats);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_stats_message_and_back_restores_frame_stats() {
        let stats = HostFrameStats {
            frame_size: 10,
            capture_delay: TimeDelta::from_secs(11),
            encode_delay: TimeDelta::from_secs(12),
            capture_pending_delay: TimeDelta::from_secs(13),
            capture_overhead_delay: TimeDelta::from_secs(14),
            encode_pending_delay: TimeDelta::from_secs(15),
            send_pending_delay: TimeDelta::from_secs(16),
            rtt_estimate: TimeDelta::from_secs(17),
            bandwidth_estimate_kbps: 18,
            capturer_id: 19,
            frame_quality: 20,
            codec: FrameStatsMessage_VideoCodec::AV1,
            profile: 1,
            encoded_rect_width: 1024,
            encoded_rect_height: 768,
            ..HostFrameStats::default()
        };
        let mut message = FrameStatsMessage::default();

        stats.to_frame_stats_message(&mut message);
        let new_stats = HostFrameStats::from_frame_stats_message(&message);

        assert_eq!(stats.frame_size, new_stats.frame_size);
        assert_eq!(stats.capture_delay, new_stats.capture_delay);
        assert_eq!(stats.encode_delay, new_stats.encode_delay);
        assert_eq!(stats.capture_pending_delay, new_stats.capture_pending_delay);
        assert_eq!(
            stats.capture_overhead_delay,
            new_stats.capture_overhead_delay
        );
        assert_eq!(stats.encode_pending_delay, new_stats.encode_pending_delay);
        assert_eq!(stats.send_pending_delay, new_stats.send_pending_delay);
        assert_eq!(stats.rtt_estimate, new_stats.rtt_estimate);
        assert_eq!(
            stats.bandwidth_estimate_kbps,
            new_stats.bandwidth_estimate_kbps
        );
        assert_eq!(stats.capturer_id, new_stats.capturer_id);
        assert_eq!(stats.frame_quality, new_stats.frame_quality);
        assert_eq!(stats.codec, FrameStatsMessage_VideoCodec::AV1);
        assert_eq!(stats.profile, 1);
        assert_eq!(stats.encoded_rect_width, 1024);
        assert_eq!(stats.encoded_rect_height, 768);
    }
}
