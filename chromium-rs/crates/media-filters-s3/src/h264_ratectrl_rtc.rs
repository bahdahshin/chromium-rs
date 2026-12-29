// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/h264_ratectrl_rtc.h` and `media/gpu/h264_ratectrl_rtc.cc`.
//!
//! [`H264RateCtrlRTC`] wraps the H.264 rate controller of `media-gpu-s2` for
//! real-time encoding: it chooses the QP of each frame, decides whether to drop
//! a frame, and receives the size of each encoded frame.

use std::fmt::Write as _;

use chromium_base::time::TimeDelta;
use media_gpu_s1::h264_rate_control_util::{K_MAX_NUM_TEMPORAL_LAYERS, K_QP_MAX, K_QP_MIN};
use media_gpu_s2::h264_rate_controller::{H264RateController, H264RateControllerSettings};
use net_url_request_s2::video_encode_accelerator::ContentType;

/// `typedef H264RateControllerSettings H264RateControlConfigRTC`.
pub type H264RateControlConfigRTC = H264RateControllerSettings;

/// `H264FrameParamsRTC`: the parameters used by [`H264RateCtrlRTC`] to compute
/// the QP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct H264FrameParamsRTC {
    pub keyframe: bool,
    pub temporal_layer_id: usize,
    pub timestamp: TimeDelta,
}

/// The rate controller of one encoder. `H264RateCtrlRTC::create` gives a
/// boxed instance.
#[derive(Debug)]
pub struct H264RateCtrlRTC {
    config_changed: bool,
    config: H264RateControlConfigRTC,
    new_config: H264RateControlConfigRTC,
    frame_qp: i32,
    rate_controller: H264RateController,
}

/// `H264RateCtrlRTC::FrameDropDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameDropDecision {
    /// Frame is encoded.
    Ok,
    /// Frame is dropped.
    Drop,
}

/// `CheckRateControlConfig`: the DCHECKs on a configuration. They are
/// `debug_assert!`s here.
fn check_rate_control_config(config: &H264RateControlConfigRTC) {
    debug_assert!(config.gop_max_duration > TimeDelta::ZERO);
    debug_assert!(config.num_temporal_layers > 0);
    debug_assert!(config.num_temporal_layers <= K_MAX_NUM_TEMPORAL_LAYERS);
    debug_assert!(config.frame_rate_max > 0.0);

    // The minimum frame rate per temporal layer. The value is arbitrarily chosen.
    const K_MINIMUM_FRAME_RATE: f32 = 0.4;
    let mut base_layer_frame_rate = config.frame_rate_max;
    base_layer_frame_rate /= (1usize << (config.num_temporal_layers - 1)) as f32;
    debug_assert!(base_layer_frame_rate > K_MINIMUM_FRAME_RATE);

    for tid in 0..config.num_temporal_layers {
        let Some(layer) = config.layer_settings.get(tid) else {
            debug_assert!(false, "a layer has no settings");
            return;
        };
        debug_assert!(layer.avg_bitrate > 0);
        debug_assert!(layer.peak_bitrate > 0);
        debug_assert!(layer.hrd_buffer_size > 0);
        debug_assert!(layer.min_qp >= K_QP_MIN);
        debug_assert!(layer.max_qp <= K_QP_MAX);
        debug_assert!(layer.max_qp > layer.min_qp);
        debug_assert!(layer.frame_rate > 0.0);
        if tid > 0 {
            if let Some(previous) = config.layer_settings.get(tid - 1) {
                debug_assert!(layer.avg_bitrate > previous.avg_bitrate);
            }
        }
    }
}

/// `CreateRateControlConfigLogMessage`: the text that `DVLOG` writes for a
/// configuration. Logging is left out of the Rust port, so a logger calls this
/// function to get the text. Floating-point values use Rust's formatting, not
/// the default `ostream` precision of C++.
pub fn create_rate_control_config_log_message(config: &H264RateControlConfigRTC) -> String {
    let mut log_message = String::new();
    let gop = if config.gop_max_duration != TimeDelta::MAX {
        config.gop_max_duration.in_millis().to_string()
    } else {
        "infinite".to_string()
    };
    let content_type = match config.content_type {
        ContentType::Camera => "camera",
        ContentType::Display => "display",
    };
    let fixed_delta_qp = match config.fixed_delta_qp {
        Some(value) => value.to_string(),
        None => "not set".to_string(),
    };
    let _ = write!(
        log_message,
        "width: {}, height: {}, gop_max_duration: {}, frame_rate_max: {}, \
         num_temporal_layers: {}, content_type: {}, fixed_delta_qp: {}, \
         ease_hrd_reduction: {}",
        config.frame_size.width(),
        config.frame_size.height(),
        gop,
        config.frame_rate_max,
        config.num_temporal_layers,
        content_type,
        fixed_delta_qp,
        config.ease_hrd_reduction,
    );
    for (tl, layer) in config
        .layer_settings
        .iter()
        .enumerate()
        .take(config.num_temporal_layers)
    {
        let _ = write!(
            log_message,
            ", [ temporal_layer_id: {}, avg_bitrate: {}, peak_bitrate: {}, \
             hrd_buffer_size: {}, min_qp: {}, max_qp: {}, frame_rate: {} ]",
            tl,
            layer.avg_bitrate,
            layer.peak_bitrate,
            layer.hrd_buffer_size,
            layer.min_qp,
            layer.max_qp,
            layer.frame_rate,
        );
    }
    log_message
}

/// `CreateBufferFullnessLogMessage`: the text that `DVLOG` writes for the HRD
/// buffer fullness of one layer. Public for a logger, as the logging is left
/// out of the Rust port.
pub fn create_buffer_fullness_log_message(
    rate_controller: &H264RateController,
    temporal_layer_id: usize,
    frame_timestamp: TimeDelta,
) -> String {
    let mut buffer_fullness_values = [0i32; K_MAX_NUM_TEMPORAL_LAYERS];
    rate_controller.get_hrd_buffer_fullness(&mut buffer_fullness_values, frame_timestamp);
    let fullness = buffer_fullness_values
        .get(temporal_layer_id)
        .copied()
        .unwrap_or(0);
    format!("buffer_fullness: {fullness}%")
}

/// Converts a value of the rate controller, which C++ gives as `int`, to `i32`.
/// Values that do not fit saturate.
fn saturating_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

impl H264RateCtrlRTC {
    /// `H264RateCtrlRTC::H264RateCtrlRTC`.
    fn new(config: &H264RateControlConfigRTC) -> Self {
        check_rate_control_config(config);

        let mut rate_controller = H264RateController::new(config.clone());
        // Initialize rate controller.
        rate_controller.estimate_intra_frame_qp(TimeDelta::ZERO);
        rate_controller.reset_frame_number();

        Self {
            config_changed: false,
            config: config.clone(),
            new_config: config.clone(),
            frame_qp: 0,
            rate_controller,
        }
    }

    /// `H264RateCtrlRTC::Create`: creates a new instance with `config`. The C++
    /// code uses `new (std::nothrow)`; Rust aborts on allocation failure instead
    /// of returning null.
    pub fn create(config: &H264RateControlConfigRTC) -> Box<Self> {
        Box::new(Self::new(config))
    }

    /// `H264RateCtrlRTC::UpdateRateControl`: the new settings are applied by the
    /// next [`H264RateCtrlRTC::compute_qp`] call. Always returns true.
    pub fn update_rate_control(&mut self, config: &H264RateControlConfigRTC) -> bool {
        check_rate_control_config(config);

        // New settings are applied on ComputeQP() method call.
        self.new_config = config.clone();
        self.config_changed = true;
        true
    }

    /// `H264RateCtrlRTC::GetQP`: the QP of the latest [`compute_qp`] call, or
    /// -1 after a dropped frame.
    ///
    /// [`compute_qp`]: H264RateCtrlRTC::compute_qp
    pub fn get_qp(&self) -> i32 {
        self.frame_qp
    }

    /// `H264RateCtrlRTC::GetLoopfilterLevel`: the loop filter level is not
    /// used, so this returns -1.
    pub fn get_loopfilter_level(&self) -> i32 {
        -1
    }

    /// `H264RateCtrlRTC::ComputeQP`: decides whether the frame is encoded, and
    /// sets the QP returned by [`H264RateCtrlRTC::get_qp`]. Returns
    /// [`FrameDropDecision::Drop`] when the frame is dropped, and then
    /// `post_encode_update` must not be called for it.
    pub fn compute_qp(&mut self, frame_params: &H264FrameParamsRTC) -> FrameDropDecision {
        if self.config_changed {
            // Apply new config.
            self.rate_controller
                .update_frame_size(self.new_config.frame_size);

            for tid in 0..self.new_config.num_temporal_layers {
                let Some(new_layer_settings) = self.new_config.layer_settings.get(tid).copied()
                else {
                    break;
                };
                self.rate_controller
                    .temporal_layers(tid)
                    .set_buffer_parameters(
                        new_layer_settings.hrd_buffer_size,
                        new_layer_settings.avg_bitrate,
                        new_layer_settings.peak_bitrate,
                        self.new_config.ease_hrd_reduction,
                    );
            }

            self.config = self.new_config.clone();
            self.config_changed = false;
        } else {
            // Shrink HRD buffer.
            for tid in 0..self.config.num_temporal_layers {
                self.rate_controller
                    .temporal_layers(tid)
                    .shrink_hrd_buffer(frame_params.timestamp);
            }
        }

        if !frame_params.keyframe {
            self.rate_controller
                .estimate_inter_frame_qp(frame_params.temporal_layer_id, frame_params.timestamp);
        } else {
            self.rate_controller
                .estimate_intra_frame_qp(frame_params.timestamp);
        }

        // In fixed_delta_qp mode, take the topmost layer.
        let starting_layer_id = if self.config.fixed_delta_qp.is_some() {
            self.config.num_temporal_layers.saturating_sub(1)
        } else {
            frame_params.temporal_layer_id
        };

        let mut buffer_empty = true;
        let mut buffer_left = i32::MAX;
        for tid in starting_layer_id..self.config.num_temporal_layers {
            let buffer_left_layer = saturating_i32(
                self.rate_controller
                    .temporal_layers(tid)
                    .get_buffer_bytes_remaining_at_time(frame_params.timestamp),
            );
            if buffer_left > buffer_left_layer {
                buffer_left = buffer_left_layer;
            }
            let hrd_buffer_size = self
                .config
                .layer_settings
                .get(tid)
                .map_or(0, |layer| layer.hrd_buffer_size);
            if buffer_left_layer < saturating_i32(hrd_buffer_size) {
                buffer_empty = false;
            }
        }

        let layer = self
            .rate_controller
            .temporal_layers(frame_params.temporal_layer_id);
        let frame_qp = saturating_i32(layer.curr_frame_qp() as usize);

        // Force encode a frame if we're already at max_qp and HRD is empty.
        let mut allow_drop = !(buffer_empty && frame_qp >= saturating_i32(layer.max_qp() as usize));

        // Don't drop IDR.
        if frame_params.keyframe {
            allow_drop = false;
        }

        let mut drop_frame = false;
        if allow_drop {
            if self.config.content_type == ContentType::Display {
                // For display content, drop a delta frame whose predicted encoded size
                // would not fit within the remaining HRD buffer headroom.
                let layer = self
                    .rate_controller
                    .temporal_layers(frame_params.temporal_layer_id);
                let pred_inter_frame_size = saturating_i32(
                    layer
                        .pred_p_frame_size()
                        .saturating_add(layer.get_frame_size_estimator_error()),
                );
                drop_frame = pred_inter_frame_size > buffer_left;
            } else {
                // For video content, drop a delta frame only when the HRD buffer has no
                // remaining headroom.
                drop_frame = buffer_left == 0;
            }
        }

        if drop_frame {
            self.frame_qp = -1; // Drop frame.
            return FrameDropDecision::Drop;
        }

        self.frame_qp = frame_qp.clamp(
            saturating_i32(K_QP_MIN as usize),
            saturating_i32(K_QP_MAX as usize),
        );

        FrameDropDecision::Ok
    }

    /// `H264RateCtrlRTC::PostEncodeUpdate`: feeds back the size of the encoded
    /// frame. Nothing is done for an empty frame.
    pub fn post_encode_update(
        &mut self,
        encoded_frame_size: u64,
        frame_params: &H264FrameParamsRTC,
    ) {
        if encoded_frame_size == 0 {
            return;
        }
        let frame_bytes = usize::try_from(encoded_frame_size).unwrap_or(usize::MAX);

        if frame_params.keyframe {
            self.rate_controller
                .finish_intra_frame(frame_bytes, frame_params.timestamp);
        } else {
            self.rate_controller.finish_inter_frame(
                frame_params.temporal_layer_id,
                frame_bytes,
                frame_params.timestamp,
            );
        }
    }

    /// `H264RateCtrlRTC::GetBufferFullness`: stores the HRD buffer fullness of
    /// each layer at `timestamp`, as a percentage, into `buffer_fullness`.
    pub fn get_buffer_fullness(&self, buffer_fullness: &mut [i32], timestamp: TimeDelta) {
        self.rate_controller
            .get_hrd_buffer_fullness(buffer_fullness, timestamp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_gpu_s2::h264_rate_controller::H264RateControllerLayerSettings;
    use std::cmp::Ordering;
    use ui_gfx_s1::geometry::size::Size;

    const K_COMMON_AVG_BITRATE: u32 = 1_000_000; // bits per second
    const K_COMMON_PEAK_BITRATE: u32 = 2_000_000; // bits per second
    const K_COMMON_FPS: i32 = 30;
    const K_COMMON_FPS_MAX: i32 = 30;
    const K_COMMON_FRAME_HEIGHT: i32 = 600;
    const K_COMMON_FRAME_WIDTH: i32 = 800;
    const K_COMMON_HRD_BUFFER_SIZE: usize = 40000; // bytes
    const K_COMMON_GOP_MAX_DURATION: TimeDelta = TimeDelta::from_secs(4);
    const K_COMMON_QP_MAX: u32 = 51;
    const K_COMMON_QP_MIN: u32 = 1;
    const K_LAYER0_INDEX: usize = 0;
    const K_LAYER1_INDEX: usize = 1;
    const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

    /// The configuration of `H264RateCtrlRTCTest::SetUp`.
    fn common_config() -> H264RateControlConfigRTC {
        H264RateControlConfigRTC {
            content_type: ContentType::Camera,
            frame_size: Size::new(K_COMMON_FRAME_WIDTH, K_COMMON_FRAME_HEIGHT),
            fixed_delta_qp: Some(0),
            ease_hrd_reduction: true,
            num_temporal_layers: 2,
            gop_max_duration: K_COMMON_GOP_MAX_DURATION,
            frame_rate_max: K_COMMON_FPS_MAX as f32,
            layer_settings: vec![
                H264RateControllerLayerSettings {
                    avg_bitrate: K_COMMON_AVG_BITRATE * 2 / 3,
                    peak_bitrate: K_COMMON_PEAK_BITRATE * 2 / 3,
                    hrd_buffer_size: K_COMMON_HRD_BUFFER_SIZE * 2 / 3,
                    min_qp: K_COMMON_QP_MIN,
                    max_qp: K_COMMON_QP_MAX,
                    frame_rate: (K_COMMON_FPS / 2) as f32,
                },
                H264RateControllerLayerSettings {
                    avg_bitrate: K_COMMON_AVG_BITRATE,
                    peak_bitrate: K_COMMON_PEAK_BITRATE,
                    hrd_buffer_size: K_COMMON_HRD_BUFFER_SIZE,
                    min_qp: K_COMMON_QP_MIN,
                    max_qp: K_COMMON_QP_MAX,
                    frame_rate: K_COMMON_FPS as f32,
                },
            ],
        }
    }

    /// `H264RateCtrlRTCTest::RunTestSequence`. Returns the index of the frame
    /// after the sequence.
    fn run_test_sequence(
        rate_ctrl: &mut H264RateCtrlRTC,
        fps: i64,
        start_frame_index: i64,
        last_intra_frame_qp: &mut i32,
        last_inter_frame_qp: &mut i32,
        drop_frames: &mut i32,
    ) -> i64 {
        const FIRST_INTRA_FRAME_INDEX: usize = 0;
        let frames: [u64; 16] = [
            12500, 3000, 4000, 3000, 4000, 3000, 8000, 6000, 8000, 6000, 10000, 8000, 10000, 8000,
            8000, 0,
        ];

        let mut timestamp =
            TimeDelta::from_micros(start_frame_index * MICROSECONDS_PER_SECOND / fps);
        let mut layer_index = 0usize;
        for (frame_index, encoded_size) in frames.into_iter().enumerate() {
            let keyframe = frame_index == FIRST_INTRA_FRAME_INDEX;
            if keyframe || layer_index == 1 {
                layer_index = 0;
            } else {
                layer_index = 1;
            }

            let frame_params = H264FrameParamsRTC {
                keyframe,
                temporal_layer_id: layer_index,
                timestamp,
            };

            let frame_drop_decision = rate_ctrl.compute_qp(&frame_params);
            if keyframe {
                assert_eq!(FrameDropDecision::Ok, frame_drop_decision);
                *last_intra_frame_qp = rate_ctrl.get_qp();
            } else {
                *last_inter_frame_qp = rate_ctrl.get_qp();
                if frame_drop_decision == FrameDropDecision::Drop {
                    *drop_frames += 1;
                }
            }
            rate_ctrl.post_encode_update(encoded_size, &frame_params);

            timestamp += TimeDelta::from_micros(MICROSECONDS_PER_SECOND / fps);
        }

        start_frame_index + frames.len() as i64
    }

    #[test]
    fn set_up_configuration_comparisons() {
        // The part of SetUp that checks the comparison operators and the loop
        // filter level.
        let config = common_config();
        let mut other = config.clone();
        other.layer_settings[1].max_qp = K_COMMON_QP_MAX + 1;

        assert_ne!(other, config);
        assert_eq!(other.partial_cmp(&config), Some(Ordering::Greater));

        let rate_ctrl = H264RateCtrlRTC::create(&config);
        assert_eq!(-1, rate_ctrl.get_loopfilter_level());
    }

    // The test case runs a test sequence and validates QP and buffer fullness
    // values. During the test, an HRD buffer overflow and frame drop condition
    // are triggered. The test verifies the controller configuration update
    // procedure.
    #[test]
    fn run_basic_rate_ctrl_rtc_test() {
        const K_EXPECTED_BUFFER_FULLNESS01: i32 = 0;
        const K_EXPECTED_BUFFER_FULLNESS11: i32 = 0;
        const K_EXPECTED_INTRA_FRAME_QP2: i32 = 34;
        const K_EXPECTED_INTER_FRAME_QP2: i32 = 49;
        const K_EXPECTED_BUFFER_FULLNESS02: i32 = 75;
        const K_EXPECTED_BUFFER_FULLNESS12: i32 = 87;
        const K_EXPECTED_INTRA_FRAME_QP3: i32 = 39;
        const K_EXPECTED_INTER_FRAME_QP3: i32 = -1;
        const K_EXPECTED_BUFFER_FULLNESS03: i32 = 56;
        const K_EXPECTED_BUFFER_FULLNESS13: i32 = 111;
        const K_EXPECTED_DROP_FRAMES: i32 = 4;

        let mut config = common_config();
        let mut rate_ctrl = H264RateCtrlRTC::create(&config);

        let mut buffer_fullness_array = [0i32; 2];
        rate_ctrl.get_buffer_fullness(&mut buffer_fullness_array, TimeDelta::ZERO);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS01,
            buffer_fullness_array[K_LAYER0_INDEX]
        );
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS11,
            buffer_fullness_array[K_LAYER1_INDEX]
        );

        let mut start_frame_index = 0i64;
        let mut last_intra_frame_qp = 0;
        let mut last_inter_frame_qp = 0;
        let mut drop_frames = 0;
        let mut last_frame_index = run_test_sequence(
            &mut rate_ctrl,
            i64::from(K_COMMON_FPS),
            start_frame_index,
            &mut last_intra_frame_qp,
            &mut last_inter_frame_qp,
            &mut drop_frames,
        );
        let mut timestamp = TimeDelta::from_micros(
            last_frame_index * MICROSECONDS_PER_SECOND / i64::from(K_COMMON_FPS),
        );

        assert_eq!(K_EXPECTED_INTRA_FRAME_QP2, last_intra_frame_qp);
        assert_eq!(K_EXPECTED_INTER_FRAME_QP2, last_inter_frame_qp);

        rate_ctrl.get_buffer_fullness(&mut buffer_fullness_array, timestamp);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS02,
            buffer_fullness_array[K_LAYER0_INDEX]
        );
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS12,
            buffer_fullness_array[K_LAYER1_INDEX]
        );
        assert_eq!(0, drop_frames);

        config.layer_settings[0].avg_bitrate = K_COMMON_AVG_BITRATE;
        config.layer_settings[0].peak_bitrate = K_COMMON_PEAK_BITRATE;
        config.layer_settings[1].avg_bitrate = K_COMMON_AVG_BITRATE * 4 / 3;
        config.layer_settings[1].peak_bitrate = K_COMMON_PEAK_BITRATE * 4 / 3;

        assert!(rate_ctrl.update_rate_control(&config));

        start_frame_index = last_frame_index;
        last_frame_index = run_test_sequence(
            &mut rate_ctrl,
            i64::from(K_COMMON_FPS),
            start_frame_index,
            &mut last_intra_frame_qp,
            &mut last_inter_frame_qp,
            &mut drop_frames,
        );
        timestamp = TimeDelta::from_micros(
            last_frame_index * MICROSECONDS_PER_SECOND / i64::from(K_COMMON_FPS),
        );

        assert_eq!(K_EXPECTED_INTRA_FRAME_QP3, last_intra_frame_qp);
        assert_eq!(K_EXPECTED_INTER_FRAME_QP3, last_inter_frame_qp);

        rate_ctrl.get_buffer_fullness(&mut buffer_fullness_array, timestamp);
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS03,
            buffer_fullness_array[K_LAYER0_INDEX]
        );
        assert_eq!(
            K_EXPECTED_BUFFER_FULLNESS13,
            buffer_fullness_array[K_LAYER1_INDEX]
        );
        assert_eq!(K_EXPECTED_DROP_FRAMES, drop_frames);
    }
}
