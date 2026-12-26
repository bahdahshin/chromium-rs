// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/webrtc_video_encoder.h` and `.cc`.
//!
//! The C++ class is an interface: the encoders derive from it. Here it is the
//! trait [`WebrtcVideoEncoder`], whose settings have empty default methods, as
//! the C++ virtual methods do. The `FrameStats` virtual `Clone()` is
//! [`FrameStats::clone_boxed`], and `ResetTimestamps()` is
//! [`FrameStats::reset_timestamps`].

use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;

use crate::desktop_frame::DesktopFrame;
use crate::utils::number_of_processors;

/// `webrtc::kInvalidScreenId`. `webrtc::ScreenId` is `int64_t`, as in
/// `video_stream`.
pub const INVALID_SCREEN_ID: i64 = -1;

/// `WebrtcVideoEncoder::kMinDimension`: the smallest width or height that the
/// encoders support.
pub const MIN_DIMENSION: i32 = 32;

/// `WebrtcVideoEncoder::kMinQuantizer`: the default lower quantizer bound for
/// realtime screen encoding.
pub const MIN_QUANTIZER: i32 = 10;

/// `WebrtcVideoEncoder::kMaxQuantizer`: the default upper quantizer bound for
/// realtime screen encoding.
pub const MAX_QUANTIZER: i32 = 50;

/// `webrtc::VideoCodecType`. The variants are in the order of webrtc, and the
/// default is `kVideoCodecGeneric`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VideoCodecType {
    #[default]
    Generic,
    Vp8,
    Vp9,
    Av1,
    H264,
    H265,
}

/// The next value of the frame trace IDs. `NextPerfettoFrameTraceId()` of
/// `remoting/base/perfetto_tracing`, which is not ported. The C++ IDs also have
/// the process ID in their high bits, which is not added here.
pub fn next_perfetto_frame_trace_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// `GetEncoderThreadCountImpl()`: the number of threads for a frame of
/// `frame_size` pixels in its larger dimension, on a machine with
/// `num_processors` processors.
fn get_encoder_thread_count_impl(frame_size: i32, num_processors: i32) -> i32 {
    let thread_num = if frame_size >= 5120 {
        32
    } else if frame_size >= 3840 {
        16
    } else if frame_size >= 1920 {
        8
    } else if frame_size >= 1280 {
        4
    } else if frame_size >= 720 {
        2
    } else {
        1
    };
    // Use about half of the cores, so that the encoder does not take all of
    // them.
    let max_usable_threads = std::cmp::max(1, num_processors.saturating_add(1) / 2);
    std::cmp::min(thread_num, max_usable_threads)
}

/// Parameters of one encode request. The defaults are the C++ defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameParams {
    /// Target bitrate in kilobits per second. -1 is unset.
    pub bitrate_kbps: i32,
    /// Frame duration.
    pub duration: TimeDelta,
    /// If true, the active map contains only the updated region of this frame.
    /// Otherwise it is the union of the updated regions since this flag was
    /// last set. VP8 uses this to top off the quality.
    pub clear_active_map: bool,
    /// Whether to encode this frame as a key frame.
    pub key_frame: bool,
    /// Target frame rate. -1 is unset.
    pub fps: i32,
    /// Quantizer bounds for the encoder. -1 is unset.
    pub vpx_min_quantizer: i32,
    pub vpx_max_quantizer: i32,
    /// The screen the frame comes from, for trace disambiguation.
    pub screen_id: i64,
    /// Perfetto flow ID that links this encode to the capture. 0 is unset.
    pub trace_id: u64,
}

impl Default for FrameParams {
    fn default() -> Self {
        Self {
            bitrate_kbps: -1,
            duration: TimeDelta::default(),
            clear_active_map: false,
            key_frame: false,
            fps: -1,
            vpx_min_quantizer: -1,
            vpx_max_quantizer: -1,
            screen_id: INVALID_SCREEN_ID,
            trace_id: 0,
        }
    }
}

/// The per-frame statistics that are sent with each encoded frame.
///
/// The C++ destructor is virtual so that derived classes can add data. This
/// port has no derived classes, so the type is a plain struct.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameStats {
    pub capture_started_time: TimeTicks,
    pub capture_ended_time: TimeTicks,
    pub encode_started_time: TimeTicks,
    pub encode_ended_time: TimeTicks,
    pub send_pending_delay: TimeDelta,
    pub rtt_estimate: TimeDelta,
    pub bandwidth_estimate_kbps: i32,
    /// The screen that this frame was captured from.
    pub screen_id: i64,
    /// Process-prefixed 64-bit ID that links the capture and encode traces.
    pub trace_id: u64,
}

impl FrameStats {
    /// `FrameStats::FrameStats()`. The `trace_id` is a new ID.
    pub fn new() -> Self {
        Self {
            capture_started_time: TimeTicks::default(),
            capture_ended_time: TimeTicks::default(),
            encode_started_time: TimeTicks::default(),
            encode_ended_time: TimeTicks::default(),
            send_pending_delay: TimeDelta::MAX,
            rtt_estimate: TimeDelta::MAX,
            bandwidth_estimate_kbps: -1,
            screen_id: INVALID_SCREEN_ID,
            trace_id: next_perfetto_frame_trace_id(),
        }
    }

    /// `FrameStats::Clone()`: a copy of these statistics, in a new box.
    pub fn clone_boxed(&self) -> Box<FrameStats> {
        Box::new(self.clone())
    }

    /// `FrameStats::ResetTimestamps()`: sets the capture and encode times to
    /// `now`, and gives the frame a new trace ID. Top-off frames are not caused
    /// by input, so they are traced as new frames.
    pub fn reset_timestamps(&mut self, now: TimeTicks) {
        self.capture_started_time = now;
        self.capture_ended_time = now;
        self.encode_started_time = now;
        self.trace_id = next_perfetto_frame_trace_id();
    }
}

impl Default for FrameStats {
    fn default() -> Self {
        Self::new()
    }
}

/// One encoded frame, as `WebrtcVideoEncoder::EncodedFrame`.
#[derive(Debug, Default)]
pub struct EncodedFrame {
    pub dimensions: DesktopSize,
    /// The encoded bytes. `None` is the C++ null buffer.
    pub data: Option<Vec<u8>>,
    pub key_frame: bool,
    pub quantizer: i32,
    pub codec: VideoCodecType,
    pub profile: i32,
    pub rtp_timestamp: u32,
    pub capture_time_ms: i64,
    pub ntp_time_ms: i64,
    pub stats: Option<Box<FrameStats>>,
    /// The rectangle of the input frame that the encoder encoded.
    pub encoded_rect_width: i32,
    pub encoded_rect_height: i32,
}

/// `WebrtcVideoEncoder::EncodeResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EncodeResult {
    #[default]
    Succeeded,
    /// The codec or the implementation cannot handle the size of the frame.
    FrameSizeExceedsCapability,
    /// An error that is not more exact. Avoid it.
    UnknownError,
}

/// The callback that receives the result of an encode request. `Succeeded`
/// with no frame means that the frame is dropped, because it did not change or
/// it is empty.
pub type EncodeCallback = Box<dyn FnOnce(EncodeResult, Option<Box<EncodedFrame>>)>;

/// `WebrtcVideoEncoder::GetEncoderThreadCount()`: the threads to use for a
/// frame of `frame_size`, on this machine.
pub fn get_encoder_thread_count(frame_size: i32) -> i32 {
    get_encoder_thread_count_impl(frame_size, number_of_processors())
}

/// `WebrtcVideoEncoder::GetEncoderThreadCountForTesting()`.
pub fn get_encoder_thread_count_for_testing(frame_size: i32, num_processors: i32) -> i32 {
    get_encoder_thread_count_impl(frame_size, num_processors)
}

/// The interface of the encoders. The encoding is asynchronous, so that the
/// encoders can run at full speed.
pub trait WebrtcVideoEncoder {
    /// Sets whether the encoder should use lossless encoding.
    fn set_lossless_encode(&mut self, _want_lossless_encode: bool) {}

    /// Sets whether the encoder should use lossless colour.
    fn set_lossless_color(&mut self, _want_lossless_color: bool) {}

    /// Sets whether the encoder uses the active map.
    fn set_use_active_map(&mut self, _use_active_map: bool) {}

    /// Sets the encoder speed.
    fn set_encoder_speed(&mut self, _encoder_speed: i32) {}

    /// Encodes the image in `frame`. If the updated region is empty, the
    /// encoder may return a frame to top off the quality of an earlier one, or
    /// return nothing. `frame` may be `None`, which is the same as a frame with
    /// an empty updated region. `done` may be called before this returns, but
    /// not after the encoder is destroyed.
    fn encode(
        &mut self,
        frame: Option<Box<dyn DesktopFrame>>,
        params: &FrameParams,
        done: EncodeCallback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ThreadCountCase {
        name: &'static str,
        frame_size: i32,
        num_processors: i32,
        expected_threads: i32,
    }

    #[test]
    fn get_encoder_thread_count_resolution_tiers() {
        // With 64 processors no tier is capped by the processor count.
        let cases = [
            ThreadCountCase {
                name: "Sub720p_Min",
                frame_size: 320,
                num_processors: 64,
                expected_threads: 1,
            },
            ThreadCountCase {
                name: "Sub720p_UpperBoundary",
                frame_size: 719,
                num_processors: 64,
                expected_threads: 1,
            },
            ThreadCountCase {
                name: "720p_LowerBoundary",
                frame_size: 720,
                num_processors: 64,
                expected_threads: 2,
            },
            ThreadCountCase {
                name: "720p_Portrait1080Width",
                frame_size: 1080,
                num_processors: 64,
                expected_threads: 2,
            },
            ThreadCountCase {
                name: "720p_UpperBoundary",
                frame_size: 1279,
                num_processors: 64,
                expected_threads: 2,
            },
            ThreadCountCase {
                name: "1280_LowerBoundary",
                frame_size: 1280,
                num_processors: 64,
                expected_threads: 4,
            },
            ThreadCountCase {
                name: "1280_UpperBoundary",
                frame_size: 1919,
                num_processors: 64,
                expected_threads: 4,
            },
            ThreadCountCase {
                name: "1080p_LowerBoundary",
                frame_size: 1920,
                num_processors: 64,
                expected_threads: 8,
            },
            ThreadCountCase {
                name: "1440p",
                frame_size: 2560,
                num_processors: 64,
                expected_threads: 8,
            },
            ThreadCountCase {
                name: "1440p_UpperBoundary",
                frame_size: 3839,
                num_processors: 64,
                expected_threads: 8,
            },
            ThreadCountCase {
                name: "4K_LowerBoundary",
                frame_size: 3840,
                num_processors: 64,
                expected_threads: 16,
            },
            ThreadCountCase {
                name: "4K_UpperBoundary",
                frame_size: 5119,
                num_processors: 64,
                expected_threads: 16,
            },
            ThreadCountCase {
                name: "5K_LowerBoundary",
                frame_size: 5120,
                num_processors: 64,
                expected_threads: 32,
            },
            ThreadCountCase {
                name: "8K",
                frame_size: 7680,
                num_processors: 64,
                expected_threads: 32,
            },
        ];
        for case in cases {
            assert_eq!(
                get_encoder_thread_count_for_testing(case.frame_size, case.num_processors),
                case.expected_threads,
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn get_encoder_thread_count_processor_count_cap() {
        let cases = [
            // Single-core and dual-core hosts never drop below 1 thread.
            ThreadCountCase {
                name: "1Cpu_1080p",
                frame_size: 1920,
                num_processors: 1,
                expected_threads: 1,
            },
            ThreadCountCase {
                name: "2Cpus_1080p",
                frame_size: 1920,
                num_processors: 2,
                expected_threads: 1,
            },
            ThreadCountCase {
                name: "4Cpus_1080p",
                frame_size: 1920,
                num_processors: 4,
                expected_threads: 2,
            },
            ThreadCountCase {
                name: "8Cpus_1080p",
                frame_size: 1920,
                num_processors: 8,
                expected_threads: 4,
            },
            // 10-14 logical CPUs yield 5-7 threads at 1080p.
            ThreadCountCase {
                name: "10Cpus_1080p",
                frame_size: 1920,
                num_processors: 10,
                expected_threads: 5,
            },
            ThreadCountCase {
                name: "12Cpus_1080p",
                frame_size: 1920,
                num_processors: 12,
                expected_threads: 6,
            },
            ThreadCountCase {
                name: "14Cpus_1080p",
                frame_size: 1920,
                num_processors: 14,
                expected_threads: 7,
            },
            // 15 logical CPUs reach the full 8-thread 1080p tier while capping 4K.
            ThreadCountCase {
                name: "15Cpus_1080p",
                frame_size: 1920,
                num_processors: 15,
                expected_threads: 8,
            },
            ThreadCountCase {
                name: "15Cpus_4K",
                frame_size: 3840,
                num_processors: 15,
                expected_threads: 8,
            },
            ThreadCountCase {
                name: "31Cpus_4K",
                frame_size: 3840,
                num_processors: 31,
                expected_threads: 16,
            },
            ThreadCountCase {
                name: "31Cpus_5K",
                frame_size: 5120,
                num_processors: 31,
                expected_threads: 16,
            },
            ThreadCountCase {
                name: "63Cpus_5K",
                frame_size: 5120,
                num_processors: 63,
                expected_threads: 32,
            },
        ];
        for case in cases {
            assert_eq!(
                get_encoder_thread_count_for_testing(case.frame_size, case.num_processors),
                case.expected_threads,
                "{}",
                case.name
            );
        }
        // The production entry point matches the host processor count.
        assert_eq!(
            get_encoder_thread_count(1920),
            get_encoder_thread_count_for_testing(1920, number_of_processors())
        );
    }

    #[test]
    fn frame_stats_assigns_unique_trace_ids_and_refreshes() {
        let mut stats1 = FrameStats::new();
        let stats2 = FrameStats::new();
        assert_ne!(stats1.trace_id, 0);
        assert!(stats2.trace_id > stats1.trace_id);

        let cloned = stats1.clone_boxed();
        assert_eq!(cloned.trace_id, stats1.trace_id);

        stats1.reset_timestamps(TimeTicks::default());
        assert!(stats1.trace_id > stats2.trace_id);
    }

    #[test]
    fn frame_params_defaults() {
        let params = FrameParams::default();
        assert_eq!(params.bitrate_kbps, -1);
        assert_eq!(params.screen_id, INVALID_SCREEN_ID);
        assert_eq!(params.trace_id, 0);
    }
}
