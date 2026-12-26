// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/d3d12_software_rate_controller.{h,cc}`.

use chromium_base::time::TimeDelta;
use media_base_s4::bitrate::Mode;
use media_base_s5::encoder_status::{EncoderStatus, EncoderStatusCodes};
use media_base_s5::video_bitrate_allocation::VideoBitrateAllocation;
use media_gpu_s1::gpu_video_encode_accelerator_helpers::allocate_bitrate_for_default_encoding_with_bitrates;
use media_gpu_s1::h264_rate_control_util::K_MAX_NUM_TEMPORAL_LAYERS;
use net_url_request_s2::video_encode_accelerator::Config;

use crate::cpp::{clamp_cpp, max_cpp, min_cpp};
use crate::h264_rate_controller::{
    H264RateController, H264RateControllerLayerSettings, H264RateControllerSettings,
};

const K_MAX_SUPPORTED_TEMPORAL_LAYERS: usize = 3;
const _: () = assert!(K_MAX_SUPPORTED_TEMPORAL_LAYERS <= K_MAX_NUM_TEMPORAL_LAYERS);

/// `UsesLegacySettings()`: one or two temporal layers.
fn uses_legacy_settings(num_temporal_layers: usize) -> bool {
    num_temporal_layers <= 2
}

/// `UpdateLayerSettings()`: sets the bitrate, frame rate and HRD buffer size of
/// every layer of `settings` from `bitrate_allocation` and `framerate`.
fn update_layer_settings(
    settings: &mut H264RateControllerSettings,
    bitrate_allocation: &VideoBitrateAllocation,
    framerate: u32,
) {
    let peak_target_ratio =
        1.0f32 * bitrate_allocation.get_peak_bps() as f32 / bitrate_allocation.get_sum_bps() as f32;
    let num_layers = settings.layer_settings.len();
    let mut sum_bitrate: u32 = 0;
    for (i, layer) in settings.layer_settings.iter_mut().enumerate() {
        sum_bitrate = sum_bitrate.wrapping_add(bitrate_allocation.get_bitrate_bps(0, i));
        layer.avg_bitrate = sum_bitrate;
        // `as` saturates like `base::saturated_cast` and maps NaN to zero.
        layer.peak_bitrate = if bitrate_allocation.get_mode() == Mode::Constant {
            sum_bitrate
        } else {
            (sum_bitrate as f32 * peak_target_ratio) as u32
        };
        // Like the bitrate, the frame rate of a layer includes the frames of all
        // the lower layers, so the top layer runs at `framerate`. The legacy
        // settings run the base layer at `framerate` instead.
        let frame_rate_divisor_log2 = if uses_legacy_settings(num_layers) {
            i
        } else {
            num_layers - 1 - i
        };
        layer.frame_rate = framerate as f32 / (1u32 << frame_rate_divisor_log2) as f32;
        // The rate controller takes its frame rate from the top layer and needs at
        // least 1 fps there, which the legacy settings miss at 1 fps.
        if uses_legacy_settings(num_layers) {
            layer.frame_rate = max_cpp(layer.frame_rate, 1.0);
        }
        layer.hrd_buffer_size = get_software_rate_controller_hrd_buffer_size(sum_bitrate);
    }
}

/// `HasBitrateForEveryLayer()`.
fn has_bitrate_for_every_layer(
    bitrate_allocation: &VideoBitrateAllocation,
    num_temporal_layers: usize,
) -> bool {
    (0..num_temporal_layers).all(|i| bitrate_allocation.get_bitrate_bps(0, i) != 0)
}

/// `IsScalarDefaultShape()`: only the base layer has a bitrate.
fn is_scalar_default_shape(
    bitrate_allocation: &VideoBitrateAllocation,
    num_temporal_layers: usize,
) -> bool {
    bitrate_allocation.get_bitrate_bps(0, 0) != 0
        && (1..num_temporal_layers).all(|i| bitrate_allocation.get_bitrate_bps(0, i) == 0)
}

/// `GetSoftwareRateControllerHRDBufferSize()`: one second of the bitrate in
/// bytes, but at least 40000 bytes.
pub fn get_software_rate_controller_hrd_buffer_size(bitrate_bps: u32) -> usize {
    const K_MIN_HRD_BUFFER_SIZE: usize = 40000;
    std::cmp::max(bitrate_bps as usize / 8, K_MIN_HRD_BUFFER_SIZE)
}

/// `RateControllerTimestampMapper`: maps the timestamps of the input frames to a
/// timeline that moves forward by the frame durations, so that frames arriving
/// far below the frame rate do not look like a low bitrate to the rate
/// controller.
#[derive(Debug, Default)]
pub struct RateControllerTimestampMapper {
    last_mapped_timestamp: Option<TimeDelta>,
    anchor_input_timestamp: TimeDelta,
    anchor_mapped_timestamp: TimeDelta,
}

impl RateControllerTimestampMapper {
    /// Creates a mapper with no frames mapped yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Map()`: returns the mapped timestamp of the frame with timestamp
    /// `frame_timestamp` and duration `frame_duration`.
    ///
    /// # Panics
    ///
    /// Panics if `frame_duration` is not positive (C++ `CHECK_GT`).
    pub fn map(&mut self, frame_timestamp: TimeDelta, frame_duration: TimeDelta) -> TimeDelta {
        assert!(frame_duration > TimeDelta::ZERO);
        // Clamp inputs away from TimeDelta::Min()/Max() while preserving the full
        // WebCodecs timestamp range (+/-(2^53 - 1) microseconds, ~285 years) so
        // subtracting any two clamped timestamps cannot overflow int64_t.
        let max_input_timestamp = TimeDelta::from_days(365 * 1000);
        // Matches the 5-minute upper bound in ClampedTimestampDiff() and
        // H264RateController::Layer::GetFrameRateMean().
        let max_forward_step = TimeDelta::from_minutes(5);
        let max_backward_jitter = TimeDelta::from_secs(1);
        // Keep the mapped timeline well below TimeDelta::Max() so downstream
        // timestamp differences can never saturate to Max() - Max().
        let max_mapped_timestamp = TimeDelta::from_days(365 * 100_000);

        let clamped_input = clamp_cpp(frame_timestamp, -max_input_timestamp, max_input_timestamp);
        let step = min_cpp(frame_duration, max_forward_step);
        let Some(last_mapped) = self.last_mapped_timestamp else {
            self.anchor_input_timestamp = clamped_input;
            self.anchor_mapped_timestamp = TimeDelta::ZERO;
            self.last_mapped_timestamp = Some(TimeDelta::ZERO);
            return TimeDelta::ZERO;
        };

        let anchor_lag = last_mapped - self.anchor_mapped_timestamp;
        let input_delta = clamped_input - self.anchor_input_timestamp;
        let mapped = if input_delta > anchor_lag {
            let forward_step = min_cpp(input_delta - anchor_lag, max_forward_step);
            let mapped = min_cpp(last_mapped + forward_step, max_mapped_timestamp);
            self.anchor_input_timestamp = clamped_input;
            self.anchor_mapped_timestamp = mapped;
            mapped
        } else {
            // Small backward steps and repeated timestamps are jitter: keep the
            // timeline moving by one nominal frame. A larger backward jump means the
            // source timestamps were reset, so rebase the anchor at this frame.
            let mapped = min_cpp(last_mapped + step, max_mapped_timestamp);
            if anchor_lag - input_delta > max_backward_jitter {
                self.anchor_input_timestamp = clamped_input;
                self.anchor_mapped_timestamp = mapped;
            }
            mapped
        };
        self.last_mapped_timestamp = Some(mapped);
        mapped
    }
}

/// `D3D12SoftwareRateController`: a software rate controller that computes the
/// QP of each frame of a D3D12 encoder.
#[derive(Debug)]
pub struct D3D12SoftwareRateController {
    settings: H264RateControllerSettings,
    rate_controller: H264RateController,
    timestamp_mapper: RateControllerTimestampMapper,
    /// The rate controller timestamp of the frame being encoded.
    current_timestamp: TimeDelta,
}

impl D3D12SoftwareRateController {
    /// `IsSupported()`: whether the software rate controller can handle
    /// `bitrate_mode` with `num_temporal_layers` temporal layers.
    pub fn is_supported(bitrate_mode: Mode, num_temporal_layers: usize) -> bool {
        matches!(bitrate_mode, Mode::Constant | Mode::Variable)
            && num_temporal_layers > 0
            && num_temporal_layers <= K_MAX_SUPPORTED_TEMPORAL_LAYERS
    }

    /// `Create()`: creates a rate controller for `config`. `bitrate_allocation`
    /// is the per-layer allocation for `config`, and the QP of every frame stays
    /// within [`min_qp`, `max_qp`].
    ///
    /// # Panics
    ///
    /// Panics if the mode and `num_temporal_layers` are not supported (C++
    /// `CHECK`).
    pub fn create(
        config: &Config,
        bitrate_allocation: &VideoBitrateAllocation,
        num_temporal_layers: usize,
        min_qp: u32,
        max_qp: u32,
    ) -> Result<Box<Self>, EncoderStatus> {
        assert!(Self::is_supported(
            bitrate_allocation.get_mode(),
            num_temporal_layers
        ));
        if bitrate_allocation.get_sum_bps() == 0 {
            return Err(EncoderStatus::from_code_with_message(
                EncoderStatusCodes::EncoderUnsupportedConfig,
                "Bitrate is zero",
            ));
        }
        if config.framerate == 0 {
            return Err(EncoderStatus::from_code_with_message(
                EncoderStatusCodes::EncoderUnsupportedConfig,
                "Framerate is zero",
            ));
        }

        let mut settings = H264RateControllerSettings {
            content_type: config.content_type,
            frame_size: config.input_visible_size,
            frame_rate_max: config.framerate as f32,
            // At low frame rates (such as static screen content) a frame-based GOP lasts
            // much longer in wall time than `gop_length / framerate`. Match Media
            // Foundation and VAAPI by leaving `gop_max_duration` unbounded so the rate
            // controller does not narrow its correction window mid-GOP.
            gop_max_duration: TimeDelta::MAX,
            ..Default::default()
        };
        // Fixed delta QP mode only keeps the whole stream within its HRD buffer. L1T3
        // uses the per layer mode, which also keeps the sub-streams of the lower
        // temporal layers within their own HRD buffers.
        if uses_legacy_settings(num_temporal_layers) {
            settings.fixed_delta_qp = Some(0);
        }
        if settings.fixed_delta_qp.is_none()
            && !has_bitrate_for_every_layer(bitrate_allocation, num_temporal_layers)
        {
            return Err(EncoderStatus::from_code_with_message(
                EncoderStatusCodes::EncoderUnsupportedConfig,
                "Temporal layer bitrate is zero",
            ));
        }

        settings.ease_hrd_reduction = false;
        settings.num_temporal_layers = num_temporal_layers;
        let layer_settings = H264RateControllerLayerSettings {
            min_qp,
            max_qp,
            ..Default::default()
        };
        settings.layer_settings = vec![layer_settings; num_temporal_layers];
        update_layer_settings(&mut settings, bitrate_allocation, config.framerate);

        Ok(Box::new(Self::new(settings)))
    }

    /// The C++ private constructor.
    fn new(settings: H264RateControllerSettings) -> Self {
        let rate_controller = H264RateController::new(settings.clone());
        Self {
            settings,
            rate_controller,
            timestamp_mapper: RateControllerTimestampMapper::new(),
            current_timestamp: TimeDelta::ZERO,
        }
    }

    /// `UpdateRateControl()`: applies a new bitrate and frame rate. Returns false
    /// if they cannot be used. With three temporal layers, an allocation with the
    /// whole bitrate on the base layer is split like the default allocation.
    pub fn update_rate_control(
        &mut self,
        bitrate_allocation: &VideoBitrateAllocation,
        framerate: u32,
    ) -> bool {
        let num_temporal_layers = self.settings.layer_settings.len();
        if !Self::is_supported(bitrate_allocation.get_mode(), num_temporal_layers)
            || bitrate_allocation.get_sum_bps() == 0
            || framerate == 0
        {
            return false;
        }

        let mut allocation = *bitrate_allocation;
        if self.settings.fixed_delta_qp.is_none()
            && !has_bitrate_for_every_layer(&allocation, num_temporal_layers)
        {
            // Split the total of a scalar-default allocation like the allocation at
            // initialization rather than drop the update. Any other allocation that
            // lacks a layer bitrate is rejected, and the previous rate stays.
            if !is_scalar_default_shape(bitrate_allocation, num_temporal_layers) {
                return false;
            }
            let is_vbr = allocation.get_mode() == Mode::Variable;
            allocation = allocate_bitrate_for_default_encoding_with_bitrates(
                &[bitrate_allocation.get_sum_bps()],
                num_temporal_layers,
                is_vbr,
            );
            if is_vbr {
                // Like the C++, the result is ignored: `set_peak_bps()` returns false
                // for a zero peak or a peak below the target, and then the split keeps
                // its default peak.
                allocation.set_peak_bps(bitrate_allocation.get_peak_bps());
            }
            // A total of a few bps still leaves a layer without bitrate, so the split
            // cannot satisfy the per layer mode; the caller keeps the previous rate.
            if !has_bitrate_for_every_layer(&allocation, num_temporal_layers) {
                return false;
            }
        }

        self.settings.frame_rate_max = framerate as f32;
        update_layer_settings(&mut self.settings, &allocation, framerate);
        for (i, layer) in self.settings.layer_settings.iter().enumerate() {
            self.rate_controller
                .temporal_layers(i)
                .set_buffer_parameters(
                    layer.hrd_buffer_size,
                    layer.avg_bitrate,
                    layer.peak_bitrate,
                    self.settings.ease_hrd_reduction,
                );
        }
        true
    }

    /// `ComputeQp()`: returns the QP for the next frame. `frame_timestamp` is the
    /// timestamp of the input frame.
    ///
    /// # Panics
    ///
    /// Panics if `temporal_idx` is not a layer of the controller, or if the
    /// configured frame rate is above one million fps, which leaves no
    /// microseconds in the nominal frame duration (C++ `CHECK`).
    pub fn compute_qp(
        &mut self,
        frame_timestamp: TimeDelta,
        is_keyframe: bool,
        temporal_idx: usize,
    ) -> u32 {
        // Feed the rate controller the real frame timing. Screen content often
        // arrives far below the configured frame rate, and a synthetic timeline
        // would make the rate controller overestimate the bitrate.
        let frame_duration =
            TimeDelta::from_micros((1_000_000.0 / f64::from(self.settings.frame_rate_max)) as i64);
        self.current_timestamp = self.timestamp_mapper.map(frame_timestamp, frame_duration);
        self.rate_controller
            .temporal_layers(temporal_idx)
            .shrink_hrd_buffer(self.current_timestamp);
        if is_keyframe {
            self.rate_controller
                .estimate_intra_frame_qp(self.current_timestamp);
        } else {
            self.rate_controller
                .estimate_inter_frame_qp(temporal_idx, self.current_timestamp);
        }
        self.rate_controller
            .temporal_layers(temporal_idx)
            .curr_frame_qp()
    }

    /// `FinishFrame()`: reports the encoded size of the frame last passed to
    /// `compute_qp()`.
    pub fn finish_frame(&mut self, encoded_size: usize, is_keyframe: bool, temporal_idx: usize) {
        if is_keyframe {
            self.rate_controller
                .finish_intra_frame(encoded_size, self.current_timestamp);
        } else {
            self.rate_controller.finish_inter_frame(
                temporal_idx,
                encoded_size,
                self.current_timestamp,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;
    use media_base_s3::video_codecs::VideoCodecProfile;
    use media_base_s4::bitrate::{Bitrate, Mode};
    use media_base_s4::video_types::VideoPixelFormat;
    use media_base_s5::encoder_status::EncoderStatusCodes;
    use media_base_s8::svc_scalability_mode::SVCInterLayerPredMode;
    use media_gpu_s1::h264_rate_control_util::K_MAX_NUM_TEMPORAL_LAYERS;
    use net_url_request_s2::video_encode_accelerator::{ContentType, EncoderType, StorageType};
    use ui_gfx_s1::geometry::Size;

    use super::*;

    /// `kFrameDuration`: `Seconds(1) / 30`.
    fn frame_duration() -> TimeDelta {
        TimeDelta::from_micros(1_000_000 / 30)
    }

    /// `kL1T3LayerPattern`.
    const L1T3_LAYER_PATTERN: [usize; 4] = [0, 2, 1, 2];

    fn get_config(bitrate_bps: u32) -> Config {
        Config {
            input_format: VideoPixelFormat::I420,
            input_visible_size: Size::new(1280, 720),
            output_profile: VideoCodecProfile::H264Main,
            bitrate: Bitrate::constant_bitrate(bitrate_bps),
            framerate: 30,
            storage_type: StorageType::Shmem,
            content_type: ContentType::Display,
            gop_length: None,
            h264_output_level: None,
            is_constrained_h264: false,
            drop_frame_thresh_percentage: 0,
            spatial_layers: Vec::new(),
            inter_layer_pred: SVCInterLayerPredMode::Off,
            require_low_delay: false,
            required_encoder_type: EncoderType::Hardware,
            manual_reference_buffer_control: false,
        }
    }

    fn get_allocation(bitrate_bps: u32) -> VideoBitrateAllocation {
        let mut allocation = VideoBitrateAllocation::new(Mode::Constant);
        allocation.set_bitrate(0, 0, bitrate_bps);
        allocation
    }

    fn get_l1t3_allocation(bitrate_bps: u32, mode: Mode) -> VideoBitrateAllocation {
        let mut allocation = VideoBitrateAllocation::new(mode);
        allocation.set_bitrate(0, 0, bitrate_bps / 2);
        allocation.set_bitrate(0, 1, bitrate_bps / 5);
        allocation.set_bitrate(0, 2, bitrate_bps * 3 / 10);
        if mode == Mode::Variable {
            assert!(allocation.set_peak_bps(bitrate_bps / 2 * 3));
        }
        allocation
    }

    fn create_rate_controller(bitrate_bps: u32, max_qp: u32) -> Box<D3D12SoftwareRateController> {
        D3D12SoftwareRateController::create(
            &get_config(bitrate_bps),
            &get_allocation(bitrate_bps),
            1,
            16,
            max_qp,
        )
        .expect("a one layer rate controller")
    }

    /// `EncodeFrames()`: returns the QP of the last frame.
    fn encode_frames(
        rate_controller: &mut D3D12SoftwareRateController,
        num_frames: i64,
        frame_size: usize,
        interval: TimeDelta,
    ) -> u32 {
        let mut qp = 0;
        for i in 0..num_frames {
            let is_keyframe = i == 0;
            qp = rate_controller.compute_qp(interval.mul(i), is_keyframe, 0);
            rate_controller.finish_frame(frame_size, is_keyframe, 0);
        }
        qp
    }

    struct SubStreamTestParams {
        content_type: ContentType,
        bitrate_mode: Mode,
        bitrate: u32,
        // The H.264 QP range by default.
        min_qp: u32,
        max_qp: u32,
        // Frame size of each layer relative to a P frame predicted from the previous
        // frame.
        layer_size_factors: [f64; 3],
    }

    impl Default for SubStreamTestParams {
        fn default() -> Self {
            Self {
                content_type: ContentType::Camera,
                bitrate_mode: Mode::Constant,
                bitrate: 4_000_000,
                min_qp: 16,
                max_qp: 51,
                layer_size_factors: [0.0; 3],
            }
        }
    }

    /// `EncodeThreeTemporalLayersAndCheckSubStreams()`.
    fn encode_three_temporal_layers_and_check_sub_streams(params: &SubStreamTestParams) {
        let allocation = get_l1t3_allocation(params.bitrate, params.bitrate_mode);
        let mut config = get_config(params.bitrate);
        config.content_type = params.content_type;
        let mut rate_controller = D3D12SoftwareRateController::create(
            &config,
            &allocation,
            3,
            params.min_qp,
            params.max_qp,
        )
        .expect("a three layer rate controller");

        const INTER_FRAME_BYTES: f64 = 12000.0;
        const INTRA_FRAME_FACTOR: f64 = 6.0;
        // HRD model of the sub-stream that holds each layer and all the lower
        // layers.
        #[derive(Default)]
        struct SubStream {
            bytes_per_second: f64,
            buffer_size: f64,
            buffer_level: f64,
            total_bytes: f64,
        }
        let mut sub_streams: [SubStream; 3] = Default::default();
        let mut sum_bitrate: u32 = 0;
        for (i, sub_stream) in sub_streams.iter_mut().enumerate() {
            sum_bitrate += allocation.get_bitrate_bps(0, i);
            sub_stream.bytes_per_second = f64::from(sum_bitrate) / 8.0;
            sub_stream.buffer_size =
                get_software_rate_controller_hrd_buffer_size(sum_bitrate) as f64;
        }

        const WARM_UP_FRAMES: i64 = 60;
        const FRAME_COUNT: i64 = 600;
        let frame_seconds = frame_duration().in_secs_f64();
        for i in 0..FRAME_COUNT {
            let is_keyframe = i == 0;
            let layer = L1T3_LAYER_PATTERN[i as usize % L1T3_LAYER_PATTERN.len()];
            let qp = rate_controller.compute_qp(frame_duration().mul(i), is_keyframe, layer);
            assert!(qp >= params.min_qp);
            assert!(qp <= params.max_qp);
            let factor = if is_keyframe {
                INTRA_FRAME_FACTOR
            } else {
                params.layer_size_factors[layer]
            };
            let frame_size =
                (INTER_FRAME_BYTES * factor * 2f64.powf((26.0 - f64::from(qp)) / 6.0)) as usize;
            rate_controller.finish_frame(frame_size, is_keyframe, layer);
            for (tl, sub_stream) in sub_streams.iter_mut().enumerate() {
                sub_stream.buffer_level = (sub_stream.buffer_level
                    - sub_stream.bytes_per_second * frame_seconds)
                    .max(0.0);
                if tl < layer {
                    continue;
                }
                sub_stream.buffer_level += frame_size as f64;
                if i >= WARM_UP_FRAMES {
                    sub_stream.total_bytes += frame_size as f64;
                    assert!(
                        sub_stream.buffer_level <= sub_stream.buffer_size,
                        "frame {i} sub-stream {tl}"
                    );
                }
            }
        }

        let duration_seconds = (FRAME_COUNT - WARM_UP_FRAMES) as f64 * frame_seconds;
        for (tl, sub_stream) in sub_streams.iter().enumerate() {
            let expected = sub_stream.bytes_per_second;
            let actual = sub_stream.total_bytes / duration_seconds;
            assert!(
                (actual - expected).abs() <= 0.1 * expected,
                "sub-stream {tl}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn hrd_buffer_size() {
        assert_eq!(get_software_rate_controller_hrd_buffer_size(0), 40000);
        assert_eq!(get_software_rate_controller_hrd_buffer_size(300000), 40000);
        assert_eq!(
            get_software_rate_controller_hrd_buffer_size(10000000),
            1250000
        );
        assert_eq!(
            get_software_rate_controller_hrd_buffer_size(50000000),
            6250000
        );
    }

    #[test]
    fn is_supported() {
        assert!(!D3D12SoftwareRateController::is_supported(
            Mode::Constant,
            0
        ));
        assert!(D3D12SoftwareRateController::is_supported(Mode::Constant, 1));
        assert!(D3D12SoftwareRateController::is_supported(Mode::Variable, 1));
        assert!(!D3D12SoftwareRateController::is_supported(
            Mode::External,
            1
        ));
        assert!(D3D12SoftwareRateController::is_supported(Mode::Constant, 2));
        assert!(D3D12SoftwareRateController::is_supported(Mode::Constant, 3));
        assert!(D3D12SoftwareRateController::is_supported(Mode::Variable, 3));
        assert!(!D3D12SoftwareRateController::is_supported(
            Mode::Constant,
            K_MAX_NUM_TEMPORAL_LAYERS + 1
        ));
    }

    #[test]
    fn create_fails_with_zero_bitrate() {
        let error = D3D12SoftwareRateController::create(
            &get_config(1_000_000),
            &VideoBitrateAllocation::new(Mode::Constant),
            1,
            16,
            51,
        )
        .expect_err("zero bitrate is rejected");
        assert_eq!(
            error.code(),
            Some(EncoderStatusCodes::EncoderUnsupportedConfig)
        );
    }

    #[test]
    fn update_rate_control_rejects_invalid_values() {
        let mut rate_controller = create_rate_controller(1_000_000, 51);
        assert!(
            !rate_controller.update_rate_control(&VideoBitrateAllocation::new(Mode::Constant), 30)
        );
        assert!(
            !rate_controller.update_rate_control(&VideoBitrateAllocation::new(Mode::External), 30)
        );
        assert!(!rate_controller.update_rate_control(&get_allocation(1_000_000), 0));
        assert!(rate_controller.update_rate_control(&get_allocation(2_000_000), 30));
        assert!(rate_controller.update_rate_control(&get_allocation(2_000_000), 60));
    }

    #[test]
    fn update_rate_control_preserves_state_across_framerate_change() {
        const BITRATE: u32 = 5_000_000;
        const SMALL_FRAME_SIZE: usize = 1000;
        let mut updated_controller = create_rate_controller(BITRATE, 51);
        let mut steady_controller = create_rate_controller(BITRATE, 51);
        let mut fresh_controller = create_rate_controller(BITRATE, 51);
        encode_frames(
            &mut updated_controller,
            20,
            SMALL_FRAME_SIZE,
            frame_duration(),
        );
        encode_frames(
            &mut steady_controller,
            20,
            SMALL_FRAME_SIZE,
            frame_duration(),
        );
        assert!(updated_controller.update_rate_control(&get_allocation(BITRATE), 24));

        let next_ts = frame_duration().mul(20);
        let updated_qp = updated_controller.compute_qp(next_ts, false, 0);
        let steady_qp = steady_controller.compute_qp(next_ts, false, 0);
        fresh_controller.compute_qp(TimeDelta::ZERO, true, 0);
        fresh_controller.finish_frame(SMALL_FRAME_SIZE, true, 0);
        let fresh_first_p_qp = fresh_controller.compute_qp(frame_duration(), false, 0);
        assert_eq!(updated_qp, steady_qp);
        assert!(updated_qp < fresh_first_p_qp);
    }

    #[test]
    fn long_low_fps_gop_keeps_consistent_overshoot_response() {
        let encode_idle_then_burst = |idle_seconds: i64| -> u32 {
            const BITRATE: u32 = 1_000_000;
            let mut controller = create_rate_controller(BITRATE, 51);
            for s in 0..idle_seconds {
                let is_keyframe = s == 0;
                controller.compute_qp(TimeDelta::from_secs(s), is_keyframe, 0);
                controller.finish_frame(15000, is_keyframe, 0);
            }
            let mut qp = 0;
            for i in 1..=3 {
                let ts = TimeDelta::from_secs(idle_seconds - 1) + frame_duration().mul(i);
                qp = controller.compute_qp(ts, false, 0);
                controller.finish_frame(25000, false, 0);
            }
            qp
        };
        assert_eq!(encode_idle_then_burst(50), encode_idle_then_burst(150));
    }

    #[test]
    fn qp_stays_within_max_qp() {
        const MAX_QP: u32 = 35;
        let mut rate_controller = create_rate_controller(100_000, MAX_QP);
        for i in 0..30 {
            let is_keyframe = i == 0;
            assert!(rate_controller.compute_qp(frame_duration().mul(i), is_keyframe, 0) <= MAX_QP);
            rate_controller.finish_frame(200_000, is_keyframe, 0);
        }
    }

    #[test]
    fn lower_qp_when_frames_arrive_less_often() {
        const FRAME_SIZE: usize = 20000;
        let mut rate_controller_at_30fps = create_rate_controller(1_000_000, 51);
        let mut rate_controller_at_1fps = create_rate_controller(1_000_000, 51);
        assert!(
            encode_frames(
                &mut rate_controller_at_1fps,
                30,
                FRAME_SIZE,
                TimeDelta::from_secs(1)
            ) < encode_frames(
                &mut rate_controller_at_30fps,
                30,
                FRAME_SIZE,
                frame_duration()
            )
        );
    }

    #[test]
    fn frames_within_bitrate_keep_lower_qp() {
        const BITRATE: u32 = 20_000_000;
        let mut within = create_rate_controller(BITRATE, 51);
        let mut over = create_rate_controller(BITRATE, 51);
        assert!(
            encode_frames(&mut within, 60, 60000, frame_duration())
                < encode_frames(&mut over, 60, 120000, frame_duration())
        );
    }

    #[test]
    fn extreme_timestamps_do_not_crash() {
        const MAX_QP: u32 = 35;
        let mut rate_controller = create_rate_controller(1_000_000, MAX_QP);
        let web_codecs_max = TimeDelta::from_micros((1i64 << 53) - 1);
        let web_codecs_min = -web_codecs_max;
        let edge_timestamps = [
            TimeDelta::MIN,
            TimeDelta::MAX,
            TimeDelta::MAX,
            TimeDelta::MIN,
            web_codecs_max,
            web_codecs_min,
        ];
        for (i, ts) in edge_timestamps.into_iter().enumerate() {
            let is_keyframe = i == 0;
            let qp = rate_controller.compute_qp(ts, is_keyframe, 0);
            assert!(qp <= MAX_QP);
            rate_controller.finish_frame(10000, is_keyframe, 0);
        }
        for i in 0..2000 {
            let ts = if i % 2 == 0 {
                web_codecs_max
            } else {
                web_codecs_min
            };
            let qp = rate_controller.compute_qp(ts, false, 0);
            assert!(qp <= MAX_QP);
            rate_controller.finish_frame(10000, false, 0);
        }
    }

    #[test]
    fn three_temporal_layers_keep_each_sub_stream_within_its_hrd_buffer_at_high_motion() {
        encode_three_temporal_layers_and_check_sub_streams(&SubStreamTestParams {
            layer_size_factors: [3.6, 2.0, 1.0],
            ..Default::default()
        });
    }

    #[test]
    fn three_temporal_layers_keep_each_sub_stream_within_its_hrd_buffer_at_mid_motion() {
        encode_three_temporal_layers_and_check_sub_streams(&SubStreamTestParams {
            layer_size_factors: [2.4, 1.6, 1.0],
            ..Default::default()
        });
    }

    #[test]
    fn three_temporal_layers_keep_each_sub_stream_within_its_hrd_buffer_for_display() {
        encode_three_temporal_layers_and_check_sub_streams(&SubStreamTestParams {
            content_type: ContentType::Display,
            max_qp: 35,
            layer_size_factors: [2.4, 1.6, 1.0],
            ..Default::default()
        });
    }

    #[test]
    fn three_temporal_layers_keep_each_sub_stream_within_its_hrd_buffer_with_vbr() {
        encode_three_temporal_layers_and_check_sub_streams(&SubStreamTestParams {
            bitrate_mode: Mode::Variable,
            layer_size_factors: [2.4, 1.6, 1.0],
            ..Default::default()
        });
    }

    #[test]
    fn three_temporal_layers_keep_each_sub_stream_within_its_hrd_buffer_in_h265_qp_range() {
        encode_three_temporal_layers_and_check_sub_streams(&SubStreamTestParams {
            bitrate: 1_000_000,
            min_qp: 10,
            max_qp: 42,
            layer_size_factors: [2.4, 1.6, 1.0],
            ..Default::default()
        });
    }

    #[test]
    fn three_temporal_layers_at_one_fps() {
        const BITRATE: u32 = 1_000_000;
        let mut config = get_config(BITRATE);
        config.framerate = 1;
        let mut rate_controller = D3D12SoftwareRateController::create(
            &config,
            &get_l1t3_allocation(BITRATE, Mode::Constant),
            3,
            16,
            51,
        )
        .expect("a three layer rate controller");
        for i in 0..30i64 {
            let is_keyframe = i == 0;
            let layer = L1T3_LAYER_PATTERN[i as usize % L1T3_LAYER_PATTERN.len()];
            let qp = rate_controller.compute_qp(TimeDelta::from_secs(i), is_keyframe, layer);
            assert!((16..=51).contains(&qp));
            rate_controller.finish_frame(50000, is_keyframe, layer);
        }
    }

    #[test]
    fn three_temporal_layers_need_bitrate_for_every_layer() {
        const BITRATE: u32 = 1_000_000;
        let mut allocation = get_l1t3_allocation(BITRATE, Mode::Constant);
        allocation.set_bitrate(0, 1, 0);
        let error =
            D3D12SoftwareRateController::create(&get_config(BITRATE), &allocation, 3, 16, 51)
                .expect_err("a zero layer bitrate is rejected");
        assert_eq!(
            error.code(),
            Some(EncoderStatusCodes::EncoderUnsupportedConfig)
        );

        let mut rate_controller = D3D12SoftwareRateController::create(
            &get_config(BITRATE),
            &get_l1t3_allocation(BITRATE, Mode::Constant),
            3,
            16,
            51,
        )
        .expect("a three layer rate controller");
        assert!(!rate_controller.update_rate_control(&get_allocation(4), 30));
        assert!(
            rate_controller.update_rate_control(&get_l1t3_allocation(BITRATE, Mode::Constant), 30)
        );
    }

    #[test]
    fn three_temporal_layers_split_allocation_without_bitrate_for_every_layer() {
        const BITRATE: u32 = 4_000_000;
        const LOWERED_BITRATE: u32 = 1_000_000;
        let make = || {
            D3D12SoftwareRateController::create(
                &get_config(BITRATE),
                &get_l1t3_allocation(BITRATE, Mode::Constant),
                3,
                16,
                51,
            )
            .expect("a three layer rate controller")
        };
        let mut rate_controllers = [make(), make()];
        let mut frame_index: i64 = 0;
        let mut encode_frames = |rate_controllers: &mut [Box<D3D12SoftwareRateController>; 2],
                                 num_frames: i64|
         -> u32 {
            let mut base_layer_qp = 0;
            let end = frame_index + num_frames;
            while frame_index < end {
                let is_keyframe = frame_index == 0;
                let layer = L1T3_LAYER_PATTERN[frame_index as usize % L1T3_LAYER_PATTERN.len()];
                let mut qps = [0u32; 2];
                for (i, rc) in rate_controllers.iter_mut().enumerate() {
                    qps[i] = rc.compute_qp(frame_duration().mul(frame_index), is_keyframe, layer);
                    let size = (12000.0 * 2f64.powf((26.0 - f64::from(qps[i])) / 6.0)) as usize;
                    rc.finish_frame(size, is_keyframe, layer);
                }
                assert_eq!(qps[0], qps[1], "frame {frame_index}");
                if layer == 0 {
                    base_layer_qp = qps[0];
                }
                frame_index += 1;
            }
            base_layer_qp
        };
        let qp = encode_frames(&mut rate_controllers, 120);
        assert!(rate_controllers[0].update_rate_control(&get_allocation(LOWERED_BITRATE), 30));
        assert!(rate_controllers[1]
            .update_rate_control(&get_l1t3_allocation(LOWERED_BITRATE, Mode::Constant), 30));
        assert!(encode_frames(&mut rate_controllers, 120) > qp);
    }

    #[test]
    fn three_temporal_layers_reject_deliberately_zeroed_layer() {
        const BITRATE: u32 = 1_000_000;
        let mut rate_controller = D3D12SoftwareRateController::create(
            &get_config(BITRATE),
            &get_l1t3_allocation(BITRATE, Mode::Constant),
            3,
            16,
            51,
        )
        .expect("a three layer rate controller");
        let mut allocation = get_l1t3_allocation(BITRATE, Mode::Constant);
        allocation.set_bitrate(0, 1, 0);
        assert!(!rate_controller.update_rate_control(&allocation, 30));
        assert!(rate_controller.update_rate_control(&get_allocation(BITRATE), 30));
    }

    #[test]
    fn two_temporal_layers_use_base_layer_qp() {
        const BITRATE: u32 = 1_000_000;
        let mut allocation = VideoBitrateAllocation::new(Mode::Constant);
        allocation.set_bitrate(0, 0, BITRATE * 7 / 10);
        allocation.set_bitrate(0, 1, BITRATE * 3 / 10);
        let mut rate_controller =
            D3D12SoftwareRateController::create(&get_config(BITRATE), &allocation, 2, 16, 51)
                .expect("a two layer rate controller");
        let mut base_layer_qp = 0;
        for i in 0..120i64 {
            let is_keyframe = i == 0;
            let layer = (i % 2) as usize;
            let qp = rate_controller.compute_qp(frame_duration().mul(i), is_keyframe, layer);
            if layer == 0 {
                base_layer_qp = qp;
            } else {
                assert_eq!(qp, base_layer_qp, "frame {i}");
            }
            rate_controller.finish_frame(if layer == 0 { 5000 } else { 3000 }, is_keyframe, layer);
        }
    }

    #[test]
    fn two_temporal_layers_at_one_fps() {
        const BITRATE: u32 = 1_000_000;
        let mut config = get_config(BITRATE);
        config.framerate = 1;
        let mut allocation = VideoBitrateAllocation::new(Mode::Constant);
        allocation.set_bitrate(0, 0, BITRATE * 7 / 10);
        allocation.set_bitrate(0, 1, BITRATE * 3 / 10);
        let mut rate_controller =
            D3D12SoftwareRateController::create(&config, &allocation, 2, 16, 51)
                .expect("a two layer rate controller");
        for i in 0..30i64 {
            let is_keyframe = i == 0;
            let layer = (i % 2) as usize;
            let qp = rate_controller.compute_qp(TimeDelta::from_secs(i), is_keyframe, layer);
            assert!((16..=51).contains(&qp));
            rate_controller.finish_frame(50000, is_keyframe, layer);
        }
    }

    #[test]
    fn timestamp_mapper_follows_frame_timestamps() {
        let mut mapper = RateControllerTimestampMapper::new();
        assert_eq!(
            mapper.map(TimeDelta::from_secs(10), frame_duration()),
            TimeDelta::ZERO
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(11), frame_duration()),
            TimeDelta::from_secs(1)
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(12), frame_duration()),
            TimeDelta::from_secs(2)
        );
        assert_eq!(
            mapper.map(TimeDelta::from_millis(12010), frame_duration()),
            TimeDelta::from_millis(2010)
        );
    }

    #[test]
    fn timestamp_mapper_keeps_timeline_increasing() {
        let mut mapper = RateControllerTimestampMapper::new();
        assert_eq!(
            mapper.map(TimeDelta::from_secs(0), frame_duration()),
            TimeDelta::ZERO
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(1), frame_duration()),
            TimeDelta::from_secs(1)
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(1), frame_duration()),
            TimeDelta::from_secs(1) + frame_duration()
        );
        assert_eq!(
            mapper.map(TimeDelta::from_millis(900), frame_duration()),
            TimeDelta::from_secs(1) + frame_duration().mul(2)
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(2), frame_duration()),
            TimeDelta::from_secs(2)
        );
    }

    #[test]
    fn timestamp_mapper_rebases_after_timestamp_reset() {
        let mut mapper = RateControllerTimestampMapper::new();
        assert_eq!(
            mapper.map(TimeDelta::from_secs(0), frame_duration()),
            TimeDelta::ZERO
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(5), frame_duration()),
            TimeDelta::from_secs(5)
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(0), frame_duration()),
            TimeDelta::from_secs(5) + frame_duration()
        );
        assert_eq!(
            mapper.map(TimeDelta::from_secs(1), frame_duration()),
            TimeDelta::from_secs(6) + frame_duration()
        );
    }

    #[test]
    fn timestamp_mapper_clamps_min_max_and_bounds_alternating_jumps() {
        let mut mapper = RateControllerTimestampMapper::new();
        assert_eq!(
            mapper.map(TimeDelta::MIN, frame_duration()),
            TimeDelta::ZERO
        );
        assert_eq!(
            mapper.map(TimeDelta::MAX, frame_duration()),
            TimeDelta::from_minutes(5)
        );
        assert_eq!(
            mapper.map(TimeDelta::MAX, frame_duration()),
            TimeDelta::from_minutes(5) + frame_duration()
        );
        assert_eq!(
            mapper.map(TimeDelta::MIN, frame_duration()),
            TimeDelta::from_minutes(5) + frame_duration().mul(2)
        );
        let web_codecs_max = TimeDelta::from_micros((1i64 << 53) - 1);
        let web_codecs_min = -web_codecs_max;
        let mut prev = TimeDelta::from_minutes(5) + frame_duration().mul(2);
        for i in 0..2000 {
            let input = if i % 2 == 0 {
                web_codecs_max
            } else {
                web_codecs_min
            };
            let mapped = mapper.map(input, frame_duration());
            assert!(!mapped.is_infinite());
            assert!(mapped > prev);
            assert!(mapped - prev <= TimeDelta::from_minutes(5));
            prev = mapped;
        }
    }
}
