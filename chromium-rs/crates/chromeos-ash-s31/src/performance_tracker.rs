// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/performance_tracker.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};
use remoting_base_s3::running_samples::RunningSamples;
use remoting_protocol_s2::frame_stats::{FrameStats, FrameStatsConsumer};
use remoting_signaling_s1::rate_counter::RateCounter;

/// Constant used to calculate the average for rate metrics, in seconds.
const STATS_UPDATE_PERIOD_SECONDS: i64 = 1;

/// We take the last 10 latency numbers and report the average.
const LATENCY_SAMPLE_SIZE: i32 = 10;

/// `PerformanceTracker`: a bundle of performance counters and statistics for
/// chromoting.
pub struct PerformanceTracker {
    // Bytes per second for non-empty video-packets.
    video_bandwidth: RateCounter,
    // Frames per second for non-empty video-packets.
    video_frame_rate: RateCounter,
    // Video packets per second, including empty video-packets.
    video_packet_rate: RateCounter,
    // The running averages of the latencies, over the most recent samples.
    video_capture_ms: RunningSamples,
    video_encode_ms: RunningSamples,
    video_decode_ms: RunningSamples,
    video_paint_ms: RunningSamples,
    round_trip_ms: RunningSamples,
}

impl Default for PerformanceTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl PerformanceTracker {
    pub fn new() -> Self {
        let period = TimeDelta::from_secs(STATS_UPDATE_PERIOD_SECONDS);
        Self {
            video_bandwidth: RateCounter::new(period),
            video_frame_rate: RateCounter::new(period),
            video_packet_rate: RateCounter::new(period),
            video_capture_ms: RunningSamples::new(LATENCY_SAMPLE_SIZE),
            video_encode_ms: RunningSamples::new(LATENCY_SAMPLE_SIZE),
            video_decode_ms: RunningSamples::new(LATENCY_SAMPLE_SIZE),
            video_paint_ms: RunningSamples::new(LATENCY_SAMPLE_SIZE),
            round_trip_ms: RunningSamples::new(LATENCY_SAMPLE_SIZE),
        }
    }

    /// Returns the rate of video bandwidth, in bytes per second.
    pub fn video_bandwidth(&self) -> f64 {
        self.video_bandwidth.rate()
    }

    /// Returns the rate of video frames, per second.
    pub fn video_frame_rate(&self) -> f64 {
        self.video_frame_rate.rate()
    }

    /// Returns the rate of video packets, per second.
    pub fn video_packet_rate(&self) -> f64 {
        self.video_packet_rate.rate()
    }

    pub fn video_capture_ms(&self) -> &RunningSamples {
        &self.video_capture_ms
    }

    pub fn video_encode_ms(&self) -> &RunningSamples {
        &self.video_encode_ms
    }

    pub fn video_decode_ms(&self) -> &RunningSamples {
        &self.video_decode_ms
    }

    pub fn video_paint_ms(&self) -> &RunningSamples {
        &self.video_paint_ms
    }

    pub fn round_trip_ms(&self) -> &RunningSamples {
        &self.round_trip_ms
    }
}

impl FrameStatsConsumer for PerformanceTracker {
    /// `OnVideoFrameStats`.
    fn on_video_frame_stats(&mut self, stats: &FrameStats) {
        // Record this received packet, even if it is empty.
        self.video_packet_rate.record(1);

        // Use only non-empty frames to estimate frame rate.
        if stats.host_stats.frame_size != 0 {
            self.video_frame_rate.record(1);
        }

        self.video_bandwidth
            .record(i64::from(stats.host_stats.frame_size));

        if stats.host_stats.capture_delay != TimeDelta::MAX {
            self.video_capture_ms
                .record(stats.host_stats.capture_delay.in_millis());
        }

        if stats.host_stats.encode_delay != TimeDelta::MAX {
            self.video_encode_ms
                .record(stats.host_stats.encode_delay.in_millis());
        }

        // Report decode and render delay only for non-empty frames. The C++ DCHECKs
        // that the received, decoded and rendered times are set; they are not
        // checked here.
        if stats.host_stats.frame_size > 0 {
            let decode_delay: TimeDelta =
                stats.client_stats.time_decoded - stats.client_stats.time_received;
            self.video_decode_ms.record(decode_delay.in_millis());

            let render_delay: TimeDelta =
                stats.client_stats.time_rendered - stats.client_stats.time_decoded;
            self.video_paint_ms.record(render_delay.in_millis());
        }

        // `latest_event_timestamp` is set only for the first frame after an input
        // event.
        if stats.host_stats.latest_event_timestamp.is_null() {
            return;
        }

        // For empty frames use time_received as time_rendered.
        let time_rendered: TimeTicks = if stats.host_stats.frame_size > 0 {
            stats.client_stats.time_rendered
        } else {
            stats.client_stats.time_received
        };
        let round_trip_latency: TimeDelta = time_rendered - stats.host_stats.latest_event_timestamp;
        self.round_trip_ms.record(round_trip_latency.in_millis());
    }
}
