// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/h264_rate_controller.h` and `media/gpu/h264_rate_controller.cc`:
//! the rate control algorithm for H.264 encoding. It chooses the QP of every
//! frame so that the bitrate stays close to the target, with up to three
//! temporal layers, each with its own HRD buffer.

use std::cmp::Ordering;

use chromium_base::time::TimeDelta;
use media_gpu_s1::exponential_moving_average::ExponentialMovingAverage;
use media_gpu_s1::frame_size_estimator::FrameSizeEstimator;
use media_gpu_s1::h264_rate_control_util::{
    clamped_linear_interpolation, clamped_timestamp_diff, q_step_size2_qp,
    K_MAX_NUM_TEMPORAL_LAYERS, K_QP_MAX, K_QP_MIN,
};
use net_url_request_s2::video_encode_accelerator::ContentType;
use ui_gfx_s1::geometry::size::Size;

use crate::cpp::{clamp_cpp, max_cpp, min_cpp};
use crate::hrd_buffer::HRDBuffer;

/// `kBaseLayerIndex`.
const K_BASE_LAYER_INDEX: usize = 0;

/// `kFpsMax`: the maximum FPS used in the trade-off between FPS and maximum QP.
const K_FPS_MAX: f32 = 60.0;

/// `kMaxDeltaQP`: maximum delta QP between the base layer and an enhancement
/// layer in per layer mode.
const K_MAX_DELTA_QP: i32 = 6;

/// `kMaxQPLowestValue`: the lowest value of the maximum QP of an inter frame.
const K_MAX_QP_LOWEST_VALUE: u32 = 28;

/// `kAverageDeltaQPWeight`: weight of the latest frame in the average delta QP
/// between an enhancement layer and the base layer.
const K_AVERAGE_DELTA_QP_WEIGHT: f32 = 0.25;

/// `kThreeTemporalLayers`.
const K_THREE_TEMPORAL_LAYERS: usize = 3;

/// `kFramesPerBaseLayerFrameWithThreeLayers`.
const K_FRAMES_PER_BASE_LAYER_FRAME_WITH_THREE_LAYERS: u32 = 4;

/// `kLayerRateRatio`: base layer share of the data rate of the whole stream,
/// indexed by the number of temporal layers minus one. Used in fixed delta QP
/// mode only.
const K_LAYER_RATE_RATIO: [f32; K_MAX_NUM_TEMPORAL_LAYERS] = [1.0, 0.8, 4.0 / 7.0];

/// `kInitQPSize`: initial value used in the initialization of the estimators.
const K_INIT_QP_SIZE: f32 = 100000.0;

/// `kIntraFrameMAD`: the average MAD between the original and predicted pixels
/// for intra frames in H.264 video.
const K_INTRA_FRAME_MAD: f32 = 768.0;

/// `kMinFirstFrameQP`: the minimum QP of the first encoded intra frame.
const K_MIN_FIRST_FRAME_QP: u32 = 34;

/// `kRDSlope`: the slope of the linear approximation of the R-D model.
const K_RD_SLOPE: f32 = 0.91;

/// `kRDYIntercept`: the Y-intercept of the linear approximation of the R-D
/// model.
const K_RD_Y_INTERCEPT: f32 = -6.0;

/// `kWindowFrameCount`: window size in number of frames for the moving window.
const K_WINDOW_FRAME_COUNT: usize = 3;

/// `kMillisecondsPerSecond`.
const K_MILLISECONDS_PER_SECOND: i64 = 1000;

/// The FPS-to-maximum-QP trade-off, as line segments: `(fps, qp)` pairs. The
/// last pair has an infinite FPS.
const K_FPS2_QP_TRADEOFFS: [(f32, f32); 7] = [
    (0.0, 51.0),
    (5.0, 42.0),
    (10.0, 41.0),
    (15.0, 40.0),
    (30.0, 37.0),
    (K_FPS_MAX, 37.0),
    (f32::MAX, 20.0),
];

/// `base::Milliseconds(float)`: the product with the microseconds per
/// millisecond is computed in single precision, then truncated to an integer
/// number of microseconds.
fn milliseconds_from_f32(milliseconds: f32) -> TimeDelta {
    TimeDelta::from_micros((milliseconds * 1000.0_f32) as i64)
}

/// `MovingMinMax<TimeDelta>` from `base/moving_window.h`. chromium-base does
/// not port it, so this is a stand-in for the `Min()`, `Max()` and `Count()`
/// that the layers use. It keeps the last `window_size` samples in a ring.
#[derive(Clone, Debug)]
struct MovingMinMax {
    window: Vec<TimeDelta>,
    next_index: usize,
    total_added: usize,
}

impl MovingMinMax {
    fn new(window_size: usize) -> Self {
        Self {
            window: vec![TimeDelta::ZERO; window_size],
            next_index: 0,
            total_added: 0,
        }
    }

    fn add_sample(&mut self, sample: TimeDelta) {
        if let Some(slot) = self.window.get_mut(self.next_index) {
            *slot = sample;
        }
        if !self.window.is_empty() {
            self.next_index = (self.next_index + 1) % self.window.len();
        }
        self.total_added += 1;
    }

    /// Number of samples added since the last reset.
    fn count(&self) -> usize {
        self.total_added
    }

    /// The samples in the window. Before the ring has wrapped, the stored
    /// samples are the first `total_added` ones.
    fn samples(&self) -> impl Iterator<Item = TimeDelta> + '_ {
        let filled = self.total_added.min(self.window.len());
        self.window.iter().take(filled).copied()
    }

    /// The minimum of the samples in the window, `None` when there is none.
    fn min(&self) -> Option<TimeDelta> {
        self.samples().min()
    }

    /// The maximum of the samples in the window, `None` when there is none.
    fn max(&self) -> Option<TimeDelta> {
        self.samples().max()
    }
}

/// `H264RateControllerLayerSettings`: the settings of one temporal layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct H264RateControllerLayerSettings {
    /// Average bitrate of the layer in bits per second. The bitrate includes
    /// the bits from all lower layers.
    pub avg_bitrate: u32,
    pub peak_bitrate: u32,
    /// HRD buffer size in bytes.
    pub hrd_buffer_size: usize,
    /// Minimum QP for the layer.
    pub min_qp: u32,
    /// Maximum QP for the layer.
    pub max_qp: u32,
    /// Layer frame rate.
    pub frame_rate: f32,
}

/// `H264RateControllerSettings`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct H264RateControllerSettings {
    /// Frame size.
    pub frame_size: Size,
    /// Fixed delta QP between layers. When set and the stream is L1T2 or L1T3,
    /// the QP of every enhancement layer is increased by this value compared to
    /// the base layer.
    pub fixed_delta_qp: Option<i32>,
    /// Maximum source frame rate.
    pub frame_rate_max: f32,
    /// Number of temporal layers.
    pub num_temporal_layers: usize,
    /// Maximum GOP duration. Zero for infinite.
    pub gop_max_duration: TimeDelta,
    /// Content type of the video source.
    pub content_type: ContentType,
    pub ease_hrd_reduction: bool,
    /// Layer settings for each temporal layer.
    pub layer_settings: Vec<H264RateControllerLayerSettings>,
}

impl PartialOrd for H264RateControllerSettings {
    /// `H264RateControllerSettings::operator<=>`: compares the frame size, the
    /// fixed delta QP, the maximum frame rate, the number of temporal layers,
    /// the GOP duration in milliseconds, and then the layer settings in order.
    /// `content_type` and `ease_hrd_reduction` are not compared, as in C++.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        let steps = [
            Some(self.frame_size.width().cmp(&other.frame_size.width())),
            Some(self.frame_size.height().cmp(&other.frame_size.height())),
            self.fixed_delta_qp.partial_cmp(&other.fixed_delta_qp),
            self.frame_rate_max.partial_cmp(&other.frame_rate_max),
            Some(self.num_temporal_layers.cmp(&other.num_temporal_layers)),
            Some(
                self.gop_max_duration
                    .in_millis()
                    .cmp(&other.gop_max_duration.in_millis()),
            ),
        ];
        for step in steps {
            match step {
                Some(Ordering::Equal) => {}
                result => return result,
            }
        }
        self.layer_settings.partial_cmp(&other.layer_settings)
    }
}

/// `H264RateController::FrameSizeEstimatorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameSizeEstimatorType {
    ShortTerm,
    LongTerm,
}

/// `H264RateController::FrameType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameType {
    PFrame,
    IFrame,
}

/// `H264RateController::Layer`: the state of one temporal layer.
#[derive(Debug)]
pub struct Layer {
    /// HRD buffer for the layer.
    hrd_buffer: HRDBuffer,
    /// Moving min-max filter for the source frame rate estimation.
    src_frame_rate: MovingMinMax,
    /// Expected frame rate for the layer.
    expected_fps: f32,
    /// Current frame QP.
    curr_frame_qp: u32,
    /// Last frame QP.
    last_frame_qp: u32,
    /// Estimated average QP for future frames.
    long_term_qp: u32,
    /// Minimum and maximum QPs for the layer.
    min_qp: u32,
    max_qp: u32,
    /// An undershoot in QP estimation below the minimum QP.
    undershoot_delta_qp: i32,
    /// Frame type of the last non-dropped frame.
    last_frame_type: FrameType,
    /// Timestamp of the previous frame.
    previous_frame_timestamp: TimeDelta,
    /// Predicted frame size using the current frame QP.
    pred_p_frame_size: usize,
    /// Frame size estimators for short-term and long-term frame size
    /// prediction.
    short_term_estimator: FrameSizeEstimator,
    long_term_estimator: FrameSizeEstimator,
    /// Predicted vs actual encoded frame size.
    estimator_error: ExponentialMovingAverage,
    /// Target frame size for the next inter encoded frame. Kept for testing.
    last_frame_size_target: usize,
}

impl Layer {
    /// `H264RateController::Layer::Layer`. The HRD buffer size and the average
    /// bitrate must be positive.
    pub fn new(
        settings: H264RateControllerLayerSettings,
        expected_fps: f32,
        short_term_window_size: TimeDelta,
        long_term_window_size: TimeDelta,
        cap_buffer_fullness: bool,
    ) -> Self {
        debug_assert!(settings.hrd_buffer_size > 0);
        debug_assert!(settings.avg_bitrate > 0);
        debug_assert!(expected_fps > 0.0);
        Self {
            hrd_buffer: HRDBuffer::new(
                settings.hrd_buffer_size,
                settings.avg_bitrate,
                cap_buffer_fullness,
            ),
            src_frame_rate: MovingMinMax::new(K_WINDOW_FRAME_COUNT),
            expected_fps,
            curr_frame_qp: 0,
            last_frame_qp: 0,
            long_term_qp: 0,
            min_qp: settings.min_qp,
            max_qp: settings.max_qp,
            undershoot_delta_qp: 0,
            last_frame_type: FrameType::PFrame,
            previous_frame_timestamp: TimeDelta::from_micros(-1),
            pred_p_frame_size: 0,
            short_term_estimator: FrameSizeEstimator::new(
                short_term_window_size,
                K_INIT_QP_SIZE,
                Self::get_initial_size_correction(settings),
            ),
            long_term_estimator: FrameSizeEstimator::new(
                long_term_window_size,
                K_INIT_QP_SIZE,
                Self::get_initial_size_correction(settings),
            ),
            estimator_error: ExponentialMovingAverage::new(long_term_window_size),
            last_frame_size_target: 0,
        }
    }

    pub fn curr_frame_qp(&self) -> u32 {
        self.curr_frame_qp
    }
    pub fn update_curr_frame_qp(&mut self, qp: u32) {
        self.curr_frame_qp = qp;
    }

    pub fn last_frame_qp(&self) -> u32 {
        self.last_frame_qp
    }
    pub fn update_last_frame_qp(&mut self, qp: u32) {
        self.last_frame_qp = qp;
    }

    pub fn long_term_qp(&self) -> u32 {
        self.long_term_qp
    }
    pub fn update_long_term_qp(&mut self, qp: u32) {
        self.long_term_qp = qp;
    }

    pub fn min_qp(&self) -> u32 {
        self.min_qp
    }
    pub fn max_qp(&self) -> u32 {
        self.max_qp
    }

    pub fn undershoot_delta_qp(&self) -> i32 {
        self.undershoot_delta_qp
    }
    pub fn update_undershoot_delta_qp(&mut self, qp: i32) {
        self.undershoot_delta_qp = qp;
    }

    /// Whether the HRD buffer for the temporal layer is full.
    pub fn is_buffer_full(&self) -> bool {
        self.hrd_buffer.frame_overshooting()
    }

    /// The current HRD buffer size.
    pub fn buffer_size(&self) -> usize {
        self.hrd_buffer.buffer_size()
    }

    /// The current HRD buffer bitrate.
    pub fn average_bitrate(&self) -> u32 {
        self.hrd_buffer.average_bitrate()
    }

    pub fn last_frame_type(&self) -> FrameType {
        self.last_frame_type
    }
    pub fn update_last_frame_type(&mut self, frame_type: FrameType) {
        self.last_frame_type = frame_type;
    }

    /// The bytes in the HRD buffer after the last frame. A negative value from
    /// the HRD buffer is converted to `usize` as in C++.
    pub fn last_frame_buffer_bytes(&self) -> usize {
        self.hrd_buffer.last_frame_buffer_bytes() as usize
    }

    pub fn previous_frame_timestamp(&self) -> TimeDelta {
        self.previous_frame_timestamp
    }
    pub fn update_previous_frame_timestamp(&mut self, timestamp: TimeDelta) {
        self.previous_frame_timestamp = timestamp;
    }

    pub fn pred_p_frame_size(&self) -> usize {
        self.pred_p_frame_size
    }
    pub fn update_pred_p_frame_size(&mut self, size: usize) {
        self.pred_p_frame_size = size;
    }

    /// `last_frame_size_target_for_testing()`.
    pub fn last_frame_size_target_for_testing(&self) -> usize {
        self.last_frame_size_target
    }
    pub fn update_last_frame_size_target(&mut self, size: usize) {
        self.last_frame_size_target = size;
    }

    /// Shrinks the HRD buffer according to the current frame timestamp.
    pub fn shrink_hrd_buffer(&mut self, timestamp: TimeDelta) {
        self.hrd_buffer.shrink(timestamp);
    }

    /// Adds the size of the encoded frame to the HRD buffer.
    pub fn add_frame_bytes(&mut self, frame_bytes: usize, frame_timestamp: TimeDelta) {
        self.hrd_buffer
            .add_frame_bytes(frame_bytes, frame_timestamp);
    }

    /// Adds the timestamp of the encoded frame to the frame rate estimator.
    pub fn add_frame_timestamp(&mut self, frame_timestamp: TimeDelta) {
        self.src_frame_rate.add_sample(frame_timestamp);
    }

    /// Reconfigures the HRD buffer with the new parameters.
    pub fn set_buffer_parameters(
        &mut self,
        buffer_size: usize,
        avg_bitrate: u32,
        peak_bitrate: u32,
        ease_hrd_reduction: bool,
    ) {
        self.hrd_buffer
            .set_parameters(buffer_size, avg_bitrate, peak_bitrate, ease_hrd_reduction);
    }

    /// The HRD buffer fullness at the specified time.
    pub fn get_buffer_bytes_at_time(&self, timestamp: TimeDelta) -> usize {
        self.hrd_buffer.get_bytes_at_time(timestamp) as usize
    }

    /// The remaining space in the HRD buffer at the given time.
    pub fn get_buffer_bytes_remaining_at_time(&self, timestamp: TimeDelta) -> usize {
        self.hrd_buffer.get_bytes_remaining_at_time(timestamp) as usize
    }

    /// The mean frame rate. The expected frame rate is returned until the
    /// window is full, and when the window spans too short or too long a time.
    pub fn get_frame_rate_mean(&self) -> f32 {
        // Return the default value until the buffer is filled up.
        if self.src_frame_rate.count() < K_WINDOW_FRAME_COUNT {
            return self.expected_fps;
        }
        let (Some(timestamp_min), Some(timestamp_max)) =
            (self.src_frame_rate.min(), self.src_frame_rate.max())
        else {
            return self.expected_fps;
        };
        let duration = timestamp_max - timestamp_min;

        // Return the default value if the duration is too small or too big.
        // Limiting values are chosen arbitrarily.
        if duration <= TimeDelta::from_millis(1) || duration > TimeDelta::from_minutes(5) {
            return self.expected_fps;
        }

        ((K_WINDOW_FRAME_COUNT - 1) as f64 / duration.in_secs_f64()) as f32
    }

    /// The expected size of the next P frame, from the short-term statistics.
    pub fn estimate_short_term_frame_size(&self, qp: u32, qp_prev: u32) -> usize {
        self.short_term_estimator.estimate(qp, qp_prev)
    }

    /// The expected size of the next P frame, from the long-term statistics.
    pub fn estimate_long_term_frame_size(&self, qp: u32, qp_prev: u32) -> usize {
        self.long_term_estimator.estimate(qp, qp_prev)
    }

    /// The expected QP for the next P frame, from the short-term statistics.
    pub fn estimate_short_term_qp(&self, target_frame_bytes: usize, qp_prev: u32) -> u32 {
        self.short_term_estimator
            .inverse_estimate(target_frame_bytes, qp_prev)
    }

    /// The expected QP for the next P frame, from the long-term statistics.
    pub fn estimate_long_term_qp(&self, target_frame_bytes: usize, qp_prev: u32) -> u32 {
        self.long_term_estimator
            .inverse_estimate(target_frame_bytes, qp_prev)
    }

    /// The standard deviation of the estimated size error for the previous
    /// frames. The filter window matches the size of the long-term window.
    pub fn get_frame_size_estimator_error(&self) -> usize {
        self.estimator_error.get_std_deviation() as usize
    }

    /// Updates the estimators with the QP and actual encoded size of the
    /// current frame.
    pub fn update_frame_size_estimator(
        &mut self,
        frame_bytes: usize,
        qp: u32,
        qp_prev: u32,
        elapsed_time: TimeDelta,
    ) {
        self.short_term_estimator
            .update(frame_bytes, qp, qp_prev, elapsed_time);
        self.long_term_estimator
            .update(frame_bytes, qp, qp_prev, elapsed_time);

        // Compute the per-frame rate prediction error.
        self.estimator_error.add_value(
            self.pred_p_frame_size as f32 - frame_bytes as f32,
            elapsed_time,
        );
    }

    /// The initial size correction for the estimators: 0.3 times the frame
    /// budget. The multiplier is chosen arbitrarily.
    fn get_initial_size_correction(settings: H264RateControllerLayerSettings) -> f32 {
        let bytes_per_frame_avg = settings.avg_bitrate as f32 / (8.0 * settings.frame_rate);
        0.3 * bytes_per_frame_avg
    }
}

/// `H264RateController`: the rate control algorithm.
#[derive(Debug)]
pub struct H264RateController {
    /// Temporal layers configured for the current video stream.
    layers: Vec<Layer>,
    /// FPS that the rate controller recommends.
    target_fps: f32,
    /// Maximum source frame rate.
    frame_rate_max: f32,
    /// Frame size of the video stream.
    frame_size: Size,
    /// QP delta value in Fixed Delta QP mode. Not defined otherwise.
    fixed_delta_qp: Option<i32>,
    /// For each enhancement layer, whether the QP of the lower layers should be
    /// raised because of the HRD constraints of that layer. The entry of the
    /// base layer is unused.
    limit_lower_layers_qp: [bool; K_MAX_NUM_TEMPORAL_LAYERS],
    /// With three temporal layers in per layer mode, the exponential moving
    /// average of the delta QP between each enhancement layer and the base
    /// layer. The entry of the base layer is unused.
    average_delta_qp: [f32; K_MAX_NUM_TEMPORAL_LAYERS],
    /// Number of temporal layers.
    num_temporal_layers: usize,
    /// Maximum duration of the Group of Pictures.
    gop_max_duration: TimeDelta,
    /// Video content type: camera or display.
    content_type: ContentType,
    /// Timestamp of the latest IDR frame.
    last_idr_timestamp: TimeDelta,
    /// Timestamp of the latest frame which overshoots the buffer.
    last_ts_overshooting_frame: TimeDelta,
    /// Current frame number. The initial value is -1. It is incremented by 1
    /// with every call to a QP estimation method for the video frames.
    frame_number: i32,
}

impl H264RateController {
    /// `H264RateController::H264RateController`.
    ///
    /// # Panics
    ///
    /// Panics when `num_temporal_layers` is zero or greater than three, or when
    /// `layer_settings` does not have one entry per temporal layer. The C++
    /// code CHECKs the upper bound only; the zero count and the number of
    /// layer settings are DCHECKs there, and the controller indexes its layers
    /// with them.
    pub fn new(settings: H264RateControllerSettings) -> Self {
        assert!(settings.num_temporal_layers > 0, "no temporal layers");
        assert!(
            settings.num_temporal_layers <= K_MAX_NUM_TEMPORAL_LAYERS,
            "too many temporal layers"
        );
        assert!(
            settings.layer_settings.len() == settings.num_temporal_layers,
            "one layer setting per temporal layer"
        );

        let target_fps = Self::get_target_fps(&settings);
        debug_assert!(target_fps >= 1.0);
        debug_assert!(settings.frame_rate_max >= 1.0);

        // Short-term window is 5 x frame duration with the lowest value limited
        // at 300 ms. The values are chosen arbitrarily.
        let short_term_ms = ((5.0 * K_MILLISECONDS_PER_SECOND as f32) / target_fps) as i64;
        let short_term_window_size = TimeDelta::from_millis(short_term_ms.max(300));

        // Set the long-term window to 3 x HRD buffer size. Use u64, as it might
        // overflow u32. A zero bitrate is a division by zero in C++; here the
        // window is zero.
        let base_layer = settings.layer_settings[K_BASE_LAYER_INDEX];
        let long_term_ms = 3u64
            .wrapping_mul((base_layer.hrd_buffer_size as u64).wrapping_mul(8))
            .wrapping_mul(K_MILLISECONDS_PER_SECOND as u64)
            .checked_div(u64::from(base_layer.avg_bitrate))
            .unwrap_or(0);
        let long_term_window_size = TimeDelta::from_millis(long_term_ms as i64);

        let cap_buffer_fullness = settings.content_type == ContentType::Display;
        let layers = settings
            .layer_settings
            .iter()
            .map(|tls| {
                Layer::new(
                    *tls,
                    target_fps,
                    short_term_window_size,
                    long_term_window_size,
                    cap_buffer_fullness,
                )
            })
            .collect();

        Self {
            layers,
            target_fps,
            frame_rate_max: settings.frame_rate_max,
            frame_size: settings.frame_size,
            fixed_delta_qp: settings.fixed_delta_qp,
            limit_lower_layers_qp: [false; K_MAX_NUM_TEMPORAL_LAYERS],
            average_delta_qp: [0.0; K_MAX_NUM_TEMPORAL_LAYERS],
            num_temporal_layers: settings.num_temporal_layers,
            gop_max_duration: settings.gop_max_duration,
            content_type: settings.content_type,
            last_idr_timestamp: TimeDelta::ZERO,
            last_ts_overshooting_frame: TimeDelta::MAX,
            frame_number: -1,
        }
    }

    /// The temporal layer with the given index.
    ///
    /// # Panics
    ///
    /// Panics when `index` is not a temporal layer.
    pub fn temporal_layers(&mut self, index: usize) -> &mut Layer {
        self.layer_mut(index)
    }

    /// `target_fps_for_testing()`.
    pub fn target_fps_for_testing(&self) -> f32 {
        self.target_fps
    }

    /// The rate controller restarts the estimation from the initial state.
    pub fn reset_frame_number(&mut self) {
        self.frame_number = -1;
    }

    /// Estimates the QP parameter for the next intra encoded frame from the
    /// current buffer fullness. It uses a rate-distortion model: the QP follows
    /// the Q step size, and the bits per pixel of the intra frame are linear in
    /// the log of the MAD over the Q step. The QP is then limited by the QP of
    /// the previous frames and by the HRD buffer fullness.
    pub fn estimate_intra_frame_qp(&mut self, frame_timestamp: TimeDelta) {
        self.frame_number += 1;

        // Update the frame rate statistics.
        self.layer_mut(K_BASE_LAYER_INDEX)
            .add_frame_timestamp(frame_timestamp);

        if self.frame_number == 0 {
            self.target_fps = min_cpp(self.target_fps, self.frame_rate_max);
        }

        // Estimating the target intra frame encoded frame size.
        let target_bytes_frame = self.get_target_bytes_for_intra_frame(frame_timestamp);

        // Applying the rate-distortion model. The C++ code computes it in
        // double precision for the power functions.
        let bpp = target_bytes_frame as f32 * 8.0
            / (self
                .frame_size
                .width()
                .wrapping_mul(self.frame_size.height())) as f32;
        let exponent = f64::from(1.0 / K_RD_SLOPE);
        let denominator = (f64::from(bpp) / 2f64.powf(f64::from(K_RD_Y_INTERCEPT))).powf(exponent);
        let q_step = (f64::from(K_INTRA_FRAME_MAD) / denominator) as f32;

        let mut curr_qp: u32 = clamp_cpp(q_step_size2_qp(q_step), K_QP_MIN, K_QP_MAX);

        if self.frame_number == 0 {
            // The initial long term QP. The subtracted value is chosen
            // arbitrarily. The C++ unsigned subtraction wraps.
            self.layer_mut(K_BASE_LAYER_INDEX)
                .update_long_term_qp(curr_qp.wrapping_sub(3));

            // Limit minimum QP value for the first IDR.
            curr_qp = max_cpp(curr_qp, K_MIN_FIRST_FRAME_QP);
        } else if self.frame_number > 0 {
            // Prevent quality flickering. If the previous frame was dropped,
            // make sure the QP will increase.
            let base_layer = self.layer(K_BASE_LAYER_INDEX);
            if base_layer.is_buffer_full() {
                // The current frame QP of the base layer is the QP used for the
                // dropped frame.
                let base_curr_qp = base_layer.curr_frame_qp();
                if curr_qp > base_curr_qp.wrapping_add(2) {
                    curr_qp = curr_qp.wrapping_add(base_curr_qp).wrapping_add(2) / 2;
                } else {
                    curr_qp = base_curr_qp.wrapping_add(2);
                }
            } else if base_layer.last_frame_type() == FrameType::PFrame {
                // Limit the QP for IDR frames based on the QP estimated for the
                // previous P frame. The offset for the minimum value is a
                // constant, while the offset for the maximum value is a linear
                // function of the frame rate. The constants are chosen
                // arbitrarily.
                const K_MIN_QP_OFFSET_FOR_IDR: f32 = -3.0;
                const K_MAX_QP_OFFSET_FOR_IDR_LOWER_LIMIT: f32 = 6.0;
                const K_MAX_QP_OFFSET_FOR_IDR_UPPER_LIMIT: f32 = 15.0;
                const K_FRAME_RATE_TO_MAX_QP_SLOPE: f32 = -0.67;
                const K_FRAME_RATE_TO_MAX_QP_Y_INTERCEPT: f32 = 16.0;
                let max_qp_offset_for_idr = clamp_cpp(
                    K_FRAME_RATE_TO_MAX_QP_SLOPE * base_layer.get_frame_rate_mean()
                        + K_FRAME_RATE_TO_MAX_QP_Y_INTERCEPT,
                    K_MAX_QP_OFFSET_FOR_IDR_LOWER_LIMIT,
                    K_MAX_QP_OFFSET_FOR_IDR_UPPER_LIMIT,
                );
                let last_qp = max_cpp(base_layer.long_term_qp(), base_layer.last_frame_qp()) as f32;
                curr_qp = clamp_cpp(
                    curr_qp as f32,
                    last_qp + K_MIN_QP_OFFSET_FOR_IDR,
                    last_qp + max_qp_offset_for_idr,
                ) as u32;
            } else if base_layer.last_frame_type() == FrameType::IFrame {
                let last_frame_qp = base_layer.last_frame_qp();
                curr_qp = clamp_cpp(
                    curr_qp,
                    last_frame_qp.wrapping_sub(1),
                    last_frame_qp.wrapping_add(3),
                );
            }
        }

        // Limit the highest possible quality.
        let base_layer = self.layer_mut(K_BASE_LAYER_INDEX);
        let (min_qp, max_qp) = (base_layer.min_qp(), base_layer.max_qp());
        base_layer.update_curr_frame_qp(clamp_cpp(curr_qp, min_qp, max_qp));

        let long_term_qp = base_layer.long_term_qp();
        base_layer.update_long_term_qp(clamp_cpp(long_term_qp, min_qp, K_QP_MAX));

        self.last_idr_timestamp = frame_timestamp;
    }

    /// Estimates the QP for an inter encoded frame of the given temporal layer.
    /// The estimation has these steps: the long-term QP of the base layer is
    /// updated; in fixed delta QP mode the enhancement layer QP is the base
    /// layer QP plus a fixed delta; otherwise the target frame size is computed
    /// from the HRD buffers, and the QP follows from it, clipped to the HRD
    /// limits.
    ///
    /// # Panics
    ///
    /// Panics when `temporal_id` is not a temporal layer.
    pub fn estimate_inter_frame_qp(&mut self, temporal_id: usize, frame_timestamp: TimeDelta) {
        self.frame_number += 1;

        // Update the frame rate statistics.
        self.layer_mut(temporal_id)
            .add_frame_timestamp(frame_timestamp);

        // Compute a base layer QP that together with the layer delta QPs fits
        // the channel rates.
        if self.frame_number > 2 {
            let long_term_qp = self.get_inter_frame_long_term_qp(temporal_id);
            self.layer_mut(K_BASE_LAYER_INDEX)
                .update_long_term_qp(long_term_qp);
        }

        {
            let base_long_term_qp = self.layer(K_BASE_LAYER_INDEX).long_term_qp();
            let curr_layer = self.layer_mut(temporal_id);
            let min_qp = curr_layer.min_qp();
            curr_layer.update_long_term_qp(clamp_cpp(base_long_term_qp, min_qp, K_QP_MAX));
        }

        // The enhancement layer QP in Fixed Delta QP mode is calculated by
        // adding a fixed difference to the base layer's QP. In the case of
        // buffer overflow, a statistical model is employed for QP estimation.
        if let Some(fixed_delta_qp) = self.fixed_delta_qp {
            if temporal_id > K_BASE_LAYER_INDEX && !self.layer(temporal_id).is_buffer_full() {
                let mut delta_qp = fixed_delta_qp;
                // delta_qp is reduced if the QP estimation for the last base
                // layer frame is lower than the minimum QP.
                let undershoot_delta_qp = self.layer(K_BASE_LAYER_INDEX).undershoot_delta_qp();
                if undershoot_delta_qp > 0 {
                    delta_qp = max_cpp(fixed_delta_qp - undershoot_delta_qp, 0);
                }
                let base_curr_qp = self.layer(K_BASE_LAYER_INDEX).curr_frame_qp();
                self.layer_mut(temporal_id)
                    .update_curr_frame_qp(base_curr_qp.wrapping_add(delta_qp as u32));
                return;
            }
        }

        // For the fixed delta QP, take the buffer parameters from the topmost
        // layer.
        let buffer_layer_id = if self.fixed_delta_qp.is_some() {
            self.num_temporal_layers - 1
        } else {
            temporal_id
        };
        let buffer_layer = self.layer(buffer_layer_id);
        let max_rate_bytes_per_sec = buffer_layer.average_bitrate() / 8;
        let buffer_size = buffer_layer.buffer_size();
        let buffer_level_current = buffer_layer.get_buffer_bytes_at_time(frame_timestamp) as i32;

        let mut frame_size_target = self.get_target_bytes_for_inter_frame(
            temporal_id,
            max_rate_bytes_per_sec,
            buffer_size,
            buffer_level_current,
            frame_timestamp,
        );
        let three_layers_per_layer_mode =
            self.fixed_delta_qp.is_none() && self.num_temporal_layers == K_THREE_TEMPORAL_LAYERS;
        if three_layers_per_layer_mode {
            frame_size_target = self.limit_target_by_upper_layer_buffers(
                temporal_id,
                frame_size_target,
                frame_timestamp,
            );
        }
        self.layer_mut(temporal_id)
            .update_last_frame_size_target(frame_size_target);

        let mut curr_qp = self.get_inter_frame_short_term_qp(temporal_id, frame_size_target);

        curr_qp = self.clip_inter_frame_qp(curr_qp, temporal_id, frame_timestamp);

        // Do not use post-fill here: the estimated error can be inaccurate
        // (scene change) and bias the decision.
        let hrd_buffer_is_full = buffer_level_current >= buffer_size as i32;
        if hrd_buffer_is_full {
            // The HRD buffer is already full: use the max QP to limit the damage.
            curr_qp = self.layer(temporal_id).max_qp();
        }

        // Limit the quality.
        {
            let curr_layer = self.layer_mut(temporal_id);
            let (min_qp, max_qp) = (curr_layer.min_qp(), curr_layer.max_qp());
            curr_layer.update_curr_frame_qp(clamp_cpp(curr_qp, min_qp, max_qp));

            let curr_frame_qp = curr_layer.curr_frame_qp();
            let last_frame_qp = curr_layer.last_frame_qp();
            let pred_p_frame_size =
                curr_layer.estimate_short_term_frame_size(curr_frame_qp, last_frame_qp);
            curr_layer.update_pred_p_frame_size(pred_p_frame_size);
        }

        if three_layers_per_layer_mode && temporal_id > K_BASE_LAYER_INDEX {
            // Unless an HRD buffer overflows, ClipInterFrameQP() keeps the QP of
            // an enhancement layer frame between the base layer QP and the
            // larger of the base layer QP + kMaxDeltaQP and kMaxQPLowestValue.
            // Average the delta QP relative to that range, scaled to
            // kMaxDeltaQP.
            let base_layer_qp = self.layer(K_BASE_LAYER_INDEX).curr_frame_qp() as i32;
            let max_delta_qp =
                max_cpp(K_MAX_DELTA_QP, K_MAX_QP_LOWEST_VALUE as i32 - base_layer_qp);
            let curr_qp_value = self.layer(temporal_id).curr_frame_qp() as i32;
            let delta_qp = clamp_cpp(curr_qp_value - base_layer_qp, 0, max_delta_qp);
            self.average_delta_qp[temporal_id] = (1.0 - K_AVERAGE_DELTA_QP_WEIGHT)
                * self.average_delta_qp[temporal_id]
                + K_AVERAGE_DELTA_QP_WEIGHT * (K_MAX_DELTA_QP * delta_qp) as f32
                    / max_delta_qp as f32;
        }
    }

    /// Finishes an intra encoded frame: appends its size to the HRD buffers,
    /// updates the layer data, and adjusts the target FPS after the first
    /// frame.
    pub fn finish_intra_frame(&mut self, access_unit_bytes: usize, frame_timestamp: TimeDelta) {
        self.finish_layer_data(
            K_BASE_LAYER_INDEX,
            FrameType::IFrame,
            access_unit_bytes,
            frame_timestamp,
        );

        self.finish_layer_previous_frame_timestamp(K_BASE_LAYER_INDEX, frame_timestamp);

        self.last_idr_timestamp = frame_timestamp;

        self.reset_average_delta_qp();

        if self.frame_number == 0 {
            // To minimize the risk of HRD violation on the first P frames, the
            // first frame QP is used to readjust the target FPS.
            let base_layer = self.layer(K_BASE_LAYER_INDEX);
            let buffer_level_norm =
                base_layer.last_frame_buffer_bytes() as f32 / base_layer.buffer_size() as f32;

            if 0.5 < buffer_level_norm {
                let max_qp_from_fps = fps_to_max_qp(self.target_fps);
                let long_term_qp = base_layer.long_term_qp();
                if long_term_qp as f32 > max_qp_from_fps {
                    self.target_fps = max_qp_to_fps(long_term_qp as i32);
                }
            }
        }

        self.set_last_ts_overshooting_frame(K_BASE_LAYER_INDEX, frame_timestamp);
    }

    /// Finishes an inter encoded frame: updates the HRD buffers, the short-term
    /// and long-term frame size estimators with the encoded size, and the
    /// additional layer data.
    pub fn finish_inter_frame(
        &mut self,
        temporal_id: usize,
        access_unit_bytes: usize,
        frame_timestamp: TimeDelta,
    ) {
        self.finish_layer_data(
            temporal_id,
            FrameType::PFrame,
            access_unit_bytes,
            frame_timestamp,
        );

        let curr_layer = self.layer_mut(temporal_id);
        let elapsed_time =
            clamped_timestamp_diff(frame_timestamp, curr_layer.previous_frame_timestamp());
        let (curr_frame_qp, last_frame_qp) =
            (curr_layer.curr_frame_qp(), curr_layer.last_frame_qp());
        curr_layer.update_frame_size_estimator(
            access_unit_bytes,
            curr_frame_qp,
            last_frame_qp,
            elapsed_time,
        );

        self.finish_layer_previous_frame_timestamp(temporal_id, frame_timestamp);

        self.set_last_ts_overshooting_frame(temporal_id, frame_timestamp);
    }

    /// Updates the frame size, which is used in the QP estimation for intra
    /// encoded frames.
    pub fn update_frame_size(&mut self, frame_size: Size) {
        self.frame_size = frame_size;
    }

    /// Stores the HRD buffer fullness of each temporal layer, as a percentage of
    /// the HRD buffer size, into `buffer_fullness`. At most one entry per
    /// temporal layer is written.
    ///
    /// # Panics
    ///
    /// Panics when the HRD buffer size of a layer is zero, as the C++ code
    /// divides by it.
    pub fn get_hrd_buffer_fullness(
        &self,
        buffer_fullness: &mut [i32],
        picture_timestamp: TimeDelta,
    ) {
        for (tl, fullness) in buffer_fullness
            .iter_mut()
            .enumerate()
            .take(self.num_temporal_layers)
        {
            let layer = self.layer(tl);
            *fullness = ((100 * layer.get_buffer_bytes_at_time(picture_timestamp))
                / layer.buffer_size()) as i32;
        }
    }

    /// The HRD buffers of the layer and of all the layers that depend on it
    /// are updated with the encoded frame size. The last frame QP and the last
    /// frame type of those layers are updated.
    fn finish_layer_data(
        &mut self,
        temporal_id: usize,
        frame_type: FrameType,
        frame_bytes: usize,
        frame_timestamp: TimeDelta,
    ) {
        for tl in temporal_id..self.num_temporal_layers {
            let layer = self.layer_mut(tl);
            layer.add_frame_bytes(frame_bytes, frame_timestamp);
            let curr_frame_qp = layer.curr_frame_qp();
            layer.update_last_frame_qp(curr_frame_qp);
            layer.update_last_frame_type(frame_type);
        }
    }

    /// Updates the timestamp of the previous frame for the layer and for all the
    /// layers that depend on it.
    fn finish_layer_previous_frame_timestamp(
        &mut self,
        temporal_id: usize,
        frame_timestamp: TimeDelta,
    ) {
        for tl in temporal_id..self.num_temporal_layers {
            self.layer_mut(tl)
                .update_previous_frame_timestamp(frame_timestamp);
        }
    }

    /// Captures the timestamp of the frame if an HRD buffer overflowed, and
    /// clears it otherwise.
    fn set_last_ts_overshooting_frame(&mut self, temporal_id: usize, frame_timestamp: TimeDelta) {
        for tl in temporal_id..self.num_temporal_layers {
            let check_overshoot =
                self.fixed_delta_qp.is_none() || tl == self.num_temporal_layers - 1;
            if !check_overshoot || !self.layer(tl).is_buffer_full() {
                self.last_ts_overshooting_frame = TimeDelta::MAX;
            } else if self.last_ts_overshooting_frame == TimeDelta::MAX {
                self.last_ts_overshooting_frame = frame_timestamp;
            }
        }
    }

    /// The target bytes for the intra encoded frame, which are used to estimate
    /// the QP. They depend on the remaining HRD buffer size and on the budget
    /// per frame.
    fn get_target_bytes_for_intra_frame(&self, frame_timestamp: TimeDelta) -> usize {
        // Find the layer with the minimum buffer bytes remaining. The intra frame
        // is encoded in the base layer, and its bytes are added to the buffers
        // of all upper layers, so the size is estimated from the fullest buffer
        // among all layers.
        let starting_layer_id = if self.fixed_delta_qp.is_some() {
            self.num_temporal_layers - 1
        } else {
            K_BASE_LAYER_INDEX
        };
        let mut min_bytes_remaining_layer_id = K_BASE_LAYER_INDEX;
        let mut bytes_remaining = i32::MAX;
        for tl in starting_layer_id..self.num_temporal_layers {
            let bytes_remaining_tl =
                self.layer(tl)
                    .get_buffer_bytes_remaining_at_time(frame_timestamp) as i32;
            if bytes_remaining > bytes_remaining_tl {
                bytes_remaining = bytes_remaining_tl;
                min_bytes_remaining_layer_id = tl;
            }
        }

        let min_layer = self.layer(min_bytes_remaining_layer_id);
        let buffer_bytes = min_layer.get_buffer_bytes_at_time(frame_timestamp);
        let hrd_buffer_size = min_layer.buffer_size();

        // The minimum target intra frame fill-up is 0.5 x the HRD size.
        let min_bytes_target = (hrd_buffer_size / 2).saturating_sub(buffer_bytes);

        // The target fill-up should be above the minimum value. The minimum
        // value is the average budget of the encoded frame multiplied by a value
        // from the range 1 to 4. The multiplier is 4 x frame budget for 15 fps
        // (and above) and 1 x for 3.75 fps (and below). It is 4 x for the
        // desktop video source. The boundary values are chosen arbitrarily.
        let starting_layer = self.layer(starting_layer_id);
        let intra_frame_multiplier = if self.content_type == ContentType::Display {
            4.0
        } else {
            clamp_cpp(starting_layer.get_frame_rate_mean() / 3.75, 1.0, 4.0)
        };
        let rate_budget = get_rate_budget(
            starting_layer.get_frame_rate_mean(),
            starting_layer.average_bitrate(),
        );
        let bytes_target = max_cpp(
            min_bytes_target,
            (rate_budget as f32 * intra_frame_multiplier) as usize,
        );
        min_cpp(bytes_target, hrd_buffer_size)
    }

    /// The target bytes for the next inter encoded frame. They depend on the
    /// fullness of the HRD buffer, the average bitrate of the layer, and the
    /// remaining time to the end of the GOP.
    fn get_target_bytes_for_inter_frame(
        &self,
        temporal_id: usize,
        max_rate_bytes_per_sec: u32,
        buffer_size: usize,
        buffer_level_current: i32,
        frame_timestamp: TimeDelta,
    ) -> usize {
        // A layer with a tiny bitrate truncates to an empty rate, which would
        // zero out the buffer duration denominator below. Keep at least one byte
        // per second.
        let max_rate_bytes_per_sec = max_cpp(max_rate_bytes_per_sec, 1);

        // The long-term frame size is calculated from the short-term statistics
        // and the long-term QP parameters.
        let layer = self.layer(temporal_id);
        let frame_size_long_term =
            layer.estimate_short_term_frame_size(layer.long_term_qp(), layer.last_frame_qp());

        // The bitrate allocated to the current layer, which does not include the
        // bitrate of the lower layers. In fixed delta QP mode the bitrate ratio
        // between the layers is fixed.
        let curr_layer_bitrate = if self.fixed_delta_qp.is_some() && self.num_temporal_layers > 1 {
            let top_layer = self.layer(self.num_temporal_layers - 1);
            (top_layer.average_bitrate() as f32 * K_LAYER_RATE_RATIO[self.num_temporal_layers - 1])
                as u32
        } else {
            let lower_layer_bitrate = if temporal_id == K_BASE_LAYER_INDEX {
                0
            } else {
                self.layer(temporal_id - 1).average_bitrate()
            };
            layer.average_bitrate().wrapping_sub(lower_layer_bitrate)
        };

        let frame_rate = clamp_cpp(layer.get_frame_rate_mean(), 1.0, self.target_fps);

        let frame_size_budget = (((curr_layer_bitrate / 8) as f32) / frame_rate) as usize;
        // A layer with a tiny bitrate truncates to an empty budget, which would
        // zero out the deviation denominator below. Keep at least one byte.
        let frame_size_budget = max_cpp(frame_size_budget, 1);

        let frame_size_deviation = ((frame_size_long_term as i32 - frame_size_budget as i32).abs()
            as f32)
            / frame_size_budget as f32;
        let frame_size_compress =
            clamped_linear_interpolation(frame_size_deviation, 0.5, 3.0, 0.1, 0.9);

        let mut frame_size_target = (frame_size_budget as i32 as f32
            + (frame_size_long_term as i32 - frame_size_budget as i32) as f32
                * (1.0 - frame_size_compress)) as i32;

        debug_assert!(frame_size_target > 0);

        // Correct the target frame size based on the current buffer level.
        let buffer_target_low = frame_size_budget;
        let buffer_target_high = max_cpp(frame_size_budget, buffer_size / 5);

        // The remaining time to the end of the GOP.
        let mut frame_remaining_gop = TimeDelta::from_millis(800);
        if self.gop_max_duration > TimeDelta::ZERO && buffer_target_high > buffer_target_low {
            frame_remaining_gop = self.last_idr_timestamp - frame_timestamp + self.gop_max_duration;
        }

        // The size correction window is a linear transformation of the
        // remaining time in the GOP.
        let mut size_correction_window = clamped_linear_interpolation(
            frame_remaining_gop.in_millis() as f32,
            0.0,
            2000.0,
            200.0,
            800.0,
        ) as u32;

        let buffer_duration = milliseconds_from_f32(
            buffer_size as f32 / max_rate_bytes_per_sec as f32 * K_MILLISECONDS_PER_SECOND as f32,
        );

        let buffer_level = buffer_level_current;
        let high = buffer_target_high as i32;
        let low = buffer_target_low as i32;
        let mut size_correction: i32 = 0;
        if buffer_level + frame_size_target > high {
            // Windowed overshoot prevention.
            let win = (buffer_duration.in_millis() * 2) as u32;
            size_correction_window = min_cpp(size_correction_window, win);
            size_correction = (-(buffer_level + frame_size_target - high) as f32
                / size_correction_window as f32
                / frame_rate
                * K_MILLISECONDS_PER_SECOND as f32) as i32;
        } else if buffer_level + frame_size_target < low {
            // Windowed undershoot prevention.
            let win = buffer_duration.in_millis() as u32;
            size_correction_window = min_cpp(size_correction_window, win);
            size_correction = ((low - buffer_level - frame_size_target) as f32
                / size_correction_window as f32
                / frame_rate
                * K_MILLISECONDS_PER_SECOND as f32) as i32;
        }

        frame_size_target = clamp_cpp(
            frame_size_target + size_correction,
            frame_size_target / 5,
            frame_size_target * 5,
        );

        let frame_size_error = layer.get_frame_size_estimator_error() as i32;

        // Instantaneous undershoot prevention: the buffer should not be empty
        // after the frame is removed.
        let buf_level_pre_fill_next_frame =
            buffer_level + frame_size_target - frame_size_budget as i32;
        if buf_level_pre_fill_next_frame - frame_size_error < 0 {
            frame_size_target -= buf_level_pre_fill_next_frame;
            frame_size_target += frame_size_error;
        }

        // Instantaneous overshoot prevention: the buffer should not overshoot
        // after the frame is added.
        let buf_level_post_fill = buffer_level + frame_size_target;
        if i64::from(buf_level_post_fill) + i64::from(frame_size_error) > buffer_size as i64 {
            frame_size_target -= buf_level_post_fill - buffer_size as i32;
            frame_size_target -= frame_size_error;
        }

        frame_size_target = max_cpp(frame_size_target, (frame_size_budget / 5) as i32);

        frame_size_target as usize
    }

    /// The target frame size moved toward the targets from the HRD buffers of
    /// the upper temporal layers, which also hold the frame. Used with three
    /// temporal layers in per layer mode.
    fn limit_target_by_upper_layer_buffers(
        &self,
        temporal_id: usize,
        frame_size_target: usize,
        frame_timestamp: TimeDelta,
    ) -> usize {
        // The HRD buffer of an upper layer also holds the frames of the lower
        // layers. As the average delta QP of the upper layer rises from half of
        // its range to all of it, the target of the lower layer frame moves
        // toward the target of the upper layer buffer, so that the lower layers
        // yield bitrate smoothly.
        const K_HALF_MAX_DELTA_QP: f32 = K_MAX_DELTA_QP as f32 / 2.0;
        let mut frame_size_target = frame_size_target;
        for tl in temporal_id + 1..self.num_temporal_layers {
            let upper_layer = self.layer(tl);
            let upper_layer_target = self.get_target_bytes_for_inter_frame(
                temporal_id,
                upper_layer.average_bitrate() / 8,
                upper_layer.buffer_size(),
                upper_layer.get_buffer_bytes_at_time(frame_timestamp) as i32,
                frame_timestamp,
            );
            if upper_layer_target >= frame_size_target {
                continue;
            }
            let weight = clamp_cpp(
                (self.average_delta_qp[tl] - K_HALF_MAX_DELTA_QP) / K_HALF_MAX_DELTA_QP,
                0.0,
                1.0,
            );
            frame_size_target = (frame_size_target as f32
                - weight * (frame_size_target - upper_layer_target) as f32)
                as usize;
        }
        frame_size_target
    }

    /// Resets the per-layer delta QP averages.
    fn reset_average_delta_qp(&mut self) {
        self.average_delta_qp.fill(0.0);
    }

    /// The QP for the current frame, estimated from the target frame size and
    /// the short-term statistics.
    fn get_inter_frame_short_term_qp(
        &mut self,
        temporal_id: usize,
        frame_size_target: usize,
    ) -> u32 {
        let layer = self.layer_mut(temporal_id);
        let last_frame_qp = layer.last_frame_qp();
        let curr_qp = clamp_cpp(
            layer.estimate_short_term_qp(frame_size_target, last_frame_qp),
            K_QP_MIN,
            K_QP_MAX,
        );
        if self.fixed_delta_qp.is_some() {
            let layer = self.layer_mut(temporal_id);
            let undershoot = layer.min_qp() as i32 - curr_qp as i32;
            layer.update_undershoot_delta_qp(undershoot);
        }
        curr_qp
    }

    /// The base layer QP that fits the channel rate. It is the long-term QP of
    /// the enhancement layer's statistics, increased until the bitrate fits.
    fn get_inter_frame_long_term_qp(&self, temporal_id: usize) -> u32 {
        let base_layer = self.layer(K_BASE_LAYER_INDEX);
        let target_rate_bytes_per_sec = (base_layer.average_bitrate() / 8) as f32;
        let frame_rate = base_layer.get_frame_rate_mean();
        let target_frame_bytes = (target_rate_bytes_per_sec / frame_rate) as u32 as usize;

        let layer = self.layer(temporal_id);
        let mut long_term_qp =
            layer.estimate_long_term_qp(target_frame_bytes, layer.last_frame_qp());

        // Does this base layer QP fit the channel rate? If not, increase it.
        const K_MAX_QP_ITER: usize = 10;
        const K_BITRATE_THRESHOLD: f32 = 1.1;
        for _ in 0..K_MAX_QP_ITER {
            let layer_bytes =
                layer.estimate_long_term_frame_size(long_term_qp, layer.last_frame_qp());
            let bitrate = 8.0 * layer_bytes as f32 * frame_rate;
            if bitrate > layer.average_bitrate() as f32 * K_BITRATE_THRESHOLD {
                long_term_qp += 1;
            } else {
                break;
            }
        }

        clamp_cpp(long_term_qp, K_QP_MIN, K_QP_MAX)
    }

    /// Applies the constraints to the final QP value, based on the HRD buffer
    /// fullness and on the QP range of the layer.
    fn clip_inter_frame_qp(
        &mut self,
        curr_qp: u32,
        temporal_id: usize,
        frame_timestamp: TimeDelta,
    ) -> u32 {
        // Decrease the minimum QP limit by 1 when the frame rate falls below
        // 3 fps.
        const K_MIN_QP_FRAME_RATE_THRESHOLD: f32 = 3.0;

        let mut min_qp = K_QP_MIN;
        let mut max_qp = K_QP_MAX;

        if temporal_id == K_BASE_LAYER_INDEX {
            let base_layer = self.layer(K_BASE_LAYER_INDEX);
            if base_layer.last_frame_qp() > 0 {
                // With three temporal layers only every fourth frame is a base
                // layer frame, and the enhancement layer QPs follow the base
                // layer QP. The frame rate and the QP steps per frame of the
                // whole stream are used, so that the QP moves as fast as with
                // one temporal layer.
                let frames_per_base_layer_frame =
                    if self.num_temporal_layers == K_THREE_TEMPORAL_LAYERS {
                        K_FRAMES_PER_BASE_LAYER_FRAME_WITH_THREE_LAYERS
                    } else {
                        1
                    };
                let mut frame_rate = base_layer.get_frame_rate_mean();
                if frames_per_base_layer_frame > 1 {
                    frame_rate = min_cpp(
                        frame_rate * frames_per_base_layer_frame as f32,
                        self.target_fps,
                    );
                }
                let mut qp_step_down: u32 = if frame_rate < K_MIN_QP_FRAME_RATE_THRESHOLD {
                    2
                } else {
                    1
                };
                let mut qp_step_up: u32 = 3;
                if frames_per_base_layer_frame > 1 {
                    let mut enhancement_layers_at_min_qp = true;
                    let fixed_delta_qp = self.fixed_delta_qp.unwrap_or(0);
                    let enhancement_min_qp = base_layer
                        .curr_frame_qp()
                        .wrapping_add(fixed_delta_qp as u32);
                    for tl in K_BASE_LAYER_INDEX + 1..self.num_temporal_layers {
                        if self.layer(tl).curr_frame_qp() > enhancement_min_qp {
                            enhancement_layers_at_min_qp = false;
                        }
                    }
                    if enhancement_layers_at_min_qp {
                        qp_step_down *= frames_per_base_layer_frame;
                    }
                    qp_step_up *= frames_per_base_layer_frame;
                }
                qp_step_down = min_cpp(qp_step_down, base_layer.last_frame_qp());
                min_qp = base_layer.last_frame_qp() - qp_step_down;
                max_qp = max_cpp(
                    base_layer.last_frame_qp().wrapping_add(qp_step_up),
                    base_layer.min_qp().wrapping_add(base_layer.max_qp()) / 2,
                );
            }
        } else {
            let base_curr_qp = self.layer(K_BASE_LAYER_INDEX).curr_frame_qp();
            min_qp = base_curr_qp;
            max_qp = base_curr_qp.wrapping_add(K_MAX_DELTA_QP as u32);
        }

        // QP coupling between temporal layers. The HRD buffer of an enhancement
        // layer also holds the frames of all the lower layers. The QP of the
        // lower layers is raised if the buffer of a higher layer is in danger.
        if self.fixed_delta_qp.is_none() && self.num_temporal_layers > 1 {
            let mut buffer_fullness_values = [0i32; K_MAX_NUM_TEMPORAL_LAYERS];
            self.get_hrd_buffer_fullness(&mut buffer_fullness_values, frame_timestamp);
            for (tl, &enhance_buffer_fullness) in buffer_fullness_values
                .iter()
                .enumerate()
                .take(self.num_temporal_layers)
                .skip(temporal_id + 1)
            {
                if !self.limit_lower_layers_qp[tl] {
                    continue;
                }
                let enhance_qp = self.layer(tl).curr_frame_qp() as i32;
                let min_lower_qp = if enhance_buffer_fullness > 95 {
                    enhance_qp - 2
                } else if enhance_buffer_fullness > 90 {
                    enhance_qp - 3
                } else if enhance_buffer_fullness > 80 {
                    enhance_qp - 4
                } else if enhance_buffer_fullness > 70 {
                    enhance_qp - 5
                } else {
                    enhance_qp - 6
                };
                min_qp = max_cpp(min_qp, max_cpp(min_lower_qp, 0) as u32);
            }
            if temporal_id > K_BASE_LAYER_INDEX {
                let enhance_buffer_fullness = buffer_fullness_values[temporal_id];
                let base_curr_qp = self.layer(K_BASE_LAYER_INDEX).curr_frame_qp();
                let layer_delta = curr_qp as i32 - base_curr_qp as i32;
                let last_frame_qp = self.layer(temporal_id).last_frame_qp();
                let qp_trend = curr_qp as i32 - last_frame_qp as i32;
                if layer_delta >= K_MAX_DELTA_QP {
                    if enhance_buffer_fullness > 60 && qp_trend > 0 {
                        self.limit_lower_layers_qp[temporal_id] = true;
                    }
                } else if self.limit_lower_layers_qp[temporal_id]
                    && enhance_buffer_fullness < 35
                    && qp_trend < 0
                {
                    self.limit_lower_layers_qp[temporal_id] = false;
                }
            }
        } else if self.num_temporal_layers > 1 && temporal_id == K_BASE_LAYER_INDEX {
            let fixed_delta_qp = self.fixed_delta_qp.unwrap_or(0);
            let base_curr_qp = self.layer(K_BASE_LAYER_INDEX).curr_frame_qp();
            for tl in K_BASE_LAYER_INDEX + 1..self.num_temporal_layers {
                let enhance_qp = self.layer(tl).curr_frame_qp();
                if enhance_qp > base_curr_qp.wrapping_add(fixed_delta_qp as u32) {
                    // A delta QP greater than the fixed delta QP means the
                    // enhancement layer QP has been raised due to HRD overflow.
                    // Make sure the following base layer QP follows.
                    min_qp = max_cpp(min_qp, enhance_qp.wrapping_sub(fixed_delta_qp as u32));
                }
            }
        }

        // Raise the min QP if the previous frame has been dropped.
        let temporal_layer = self.layer(temporal_id);
        if temporal_layer.is_buffer_full() {
            // The current frame QP is the QP used for the dropped frame.
            let lower_bound = min_cpp(temporal_layer.curr_frame_qp().wrapping_add(2), K_QP_MAX);
            min_qp = clamp_cpp(min_qp, lower_bound, K_QP_MAX);
        }

        // The min QP may have been raised. Make sure max_qp >= min_qp, and
        // avoid too low a maximum QP value.
        max_qp = clamp_cpp(max_qp, min_qp, K_QP_MAX);
        max_qp = clamp_cpp(max_qp, K_MAX_QP_LOWEST_VALUE, K_QP_MAX);

        // The QP range keeps growing as long as frames overshoot. Out-of-order
        // timestamps are ignored.
        const K_QP_STEP_DURATION: i64 = 33;
        if self.last_ts_overshooting_frame != TimeDelta::MAX
            && frame_timestamp > self.last_ts_overshooting_frame
        {
            let delta_ts_overshooting_frame = frame_timestamp - self.last_ts_overshooting_frame;
            let delta_ms = delta_ts_overshooting_frame.in_millis();
            // The square wraps instead of panicking when the overshoot lasts
            // for a very long time.
            let delta_qp = max_cpp(
                delta_ms / K_QP_STEP_DURATION,
                delta_ms.wrapping_mul(delta_ms) / (K_QP_STEP_DURATION * K_QP_STEP_DURATION),
            ) as u32;
            max_qp = max_qp.wrapping_add(delta_qp);
            min_qp = min_qp.wrapping_add(delta_qp);
        }

        clamp_cpp(curr_qp, min_qp, max_qp)
    }

    /// The FPS that the rate controller recommends for the settings: the frame
    /// rate of the top temporal layer.
    fn get_target_fps(settings: &H264RateControllerSettings) -> f32 {
        debug_assert_eq!(settings.layer_settings.len(), settings.num_temporal_layers);
        settings
            .layer_settings
            .get(settings.num_temporal_layers.wrapping_sub(1))
            .map_or(0.0, |layer| layer.frame_rate)
    }

    /// The temporal layer with the given index, for the internal code.
    ///
    /// # Panics
    ///
    /// Panics when `index` is not a temporal layer.
    fn layer(&self, index: usize) -> &Layer {
        assert!(
            index < self.layers.len(),
            "temporal layer index out of range"
        );
        &self.layers[index]
    }

    /// The mutable temporal layer with the given index.
    ///
    /// # Panics
    ///
    /// Panics when `index` is not a temporal layer.
    fn layer_mut(&mut self, index: usize) -> &mut Layer {
        assert!(
            index < self.layers.len(),
            "temporal layer index out of range"
        );
        &mut self.layers[index]
    }
}

/// `GetRateBudget`: the budget in bytes per frame for the frame rate and the
/// average bitrate. The budget is shared equally among the frames.
fn get_rate_budget(frame_rate: f32, avg_bitrate: u32) -> usize {
    (avg_bitrate as f32 / 8.0 / frame_rate) as usize
}

/// `Fps2MaxQP`: the maximum QP for a frame rate, from the line segments of the
/// trade-off table. A frame rate outside the table gives the QP of the nearest
/// end of the table.
fn fps_to_max_qp(fps: f32) -> f32 {
    for segment in K_FPS2_QP_TRADEOFFS.windows(2) {
        if let [curr, next] = segment {
            if fps >= curr.0 && fps < next.0 {
                return clamped_linear_interpolation(fps, curr.0, next.0, curr.1, next.1);
            }
        }
    }
    // The table covers the frame rates from zero up to the largest float. The
    // C++ code reaches this point only for a NaN, a negative frame rate or the
    // largest float, which it does not handle.
    if fps < 0.0 {
        K_FPS2_QP_TRADEOFFS[0].1
    } else {
        K_FPS2_QP_TRADEOFFS[K_FPS2_QP_TRADEOFFS.len() - 1].1
    }
}

/// `MaxQP2Fps`: the frame rate for a maximum QP. The result is the constant
/// frame rate of the table segment, without interpolation, so that the frame
/// rate changes less aggressively. A QP outside the table gives the nearest end
/// of the table.
fn max_qp_to_fps(max_qp: i32) -> f32 {
    let max_qp = max_qp as f32;
    for segment in K_FPS2_QP_TRADEOFFS.windows(2) {
        if let [curr, next] = segment {
            if max_qp <= curr.1 && max_qp > next.1 {
                return next.0;
            }
        }
    }
    if max_qp > K_FPS2_QP_TRADEOFFS[0].1 {
        K_FPS2_QP_TRADEOFFS[0].0
    } else {
        K_FPS2_QP_TRADEOFFS[K_FPS2_QP_TRADEOFFS.len() - 1].0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milliseconds_from_f32_multiplies_in_single_precision() {
        // 0.7f32 is slightly below 0.7, and 0.7 * 1000 rounds to exactly 700 in
        // single precision, as base::Milliseconds(float) does in C++. Double
        // precision would give 699 microseconds.
        assert_eq!(milliseconds_from_f32(0.7), TimeDelta::from_micros(700));
        assert_eq!(milliseconds_from_f32(2.5), TimeDelta::from_micros(2_500));
    }

    #[test]
    fn max_qp_to_fps_returns_segment_constant() {
        // The segment (15, 40) to (30, 37) gives the frame rate of its end.
        assert_eq!(max_qp_to_fps(40), 30.0);
        assert_eq!(max_qp_to_fps(60), 0.0);
    }
}
