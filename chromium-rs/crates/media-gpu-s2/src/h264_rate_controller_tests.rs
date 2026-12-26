// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `media/gpu/h264_rate_controller_unittest.cc`. The C++ fixture's
//! `SetUp` and helpers are the functions of this module.

use chromium_base::time::TimeDelta;
use net_url_request_s2::video_encode_accelerator::ContentType;
use ui_gfx_s1::geometry::size::Size;

use crate::h264_rate_controller::{
    H264RateController, H264RateControllerLayerSettings, H264RateControllerSettings,
};
use media_gpu_s1::h264_rate_control_util::K_MAX_NUM_TEMPORAL_LAYERS;

const K_COMMON_AVG_BITRATE: u32 = 1_000_000; // bits per second
const K_COMMON_PEAK_BITRATE: u32 = 2_000_000; // bits per second
const K_COMMON_FPS: i64 = 30;
const K_COMMON_FPS_MAX: f32 = 30.0;
const K_COMMON_FRAME_HEIGHT: i32 = 600;
const K_COMMON_FRAME_WIDTH: i32 = 800;
const K_COMMON_HRD_BUFFER_SIZE: usize = 40000; // bytes
const K_COMMON_QP_MAX: u32 = 51;
const K_COMMON_QP_MIN: u32 = 1;
const K_LAYER0_INDEX: usize = 0;
const K_LAYER1_INDEX: usize = 1;
const K_LAYER2_INDEX: usize = 2;
const K_L1T3_NUM_TEMPORAL_LAYERS: usize = 3;

/// Temporal layer of each frame in the L1T3 pattern.
const K_L1T3_LAYER_PATTERN: [usize; 4] = [
    K_LAYER0_INDEX,
    K_LAYER2_INDEX,
    K_LAYER1_INDEX,
    K_LAYER2_INDEX,
];

/// `base::Seconds(n) / fps` for an integer frame rate, in whole microseconds.
fn seconds_over_fps(seconds: i64, fps: i64) -> TimeDelta {
    TimeDelta::from_micros(seconds * 1_000_000 / fps)
}

/// `base::Microseconds(base::Time::kMicrosecondsPerSecond / fps)`.
fn frame_interval(fps: i64) -> TimeDelta {
    TimeDelta::from_micros(1_000_000 / fps)
}

/// The fixture's `SetUp`: one temporal layer.
fn common_settings() -> H264RateControllerSettings {
    H264RateControllerSettings {
        content_type: ContentType::Camera,
        frame_size: Size::new(K_COMMON_FRAME_WIDTH, K_COMMON_FRAME_HEIGHT),
        num_temporal_layers: 1,
        gop_max_duration: TimeDelta::from_secs(4),
        frame_rate_max: K_COMMON_FPS_MAX,
        layer_settings: vec![H264RateControllerLayerSettings {
            avg_bitrate: K_COMMON_AVG_BITRATE,
            hrd_buffer_size: K_COMMON_HRD_BUFFER_SIZE,
            min_qp: K_COMMON_QP_MIN,
            max_qp: K_COMMON_QP_MAX,
            frame_rate: K_COMMON_FPS as f32,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The fixture's `SetUpThreeTemporalLayers()`. The layers take 50%, 20% and
/// 30% of the bitrate. Like the bitrate, the HRD buffer size and the frame rate
/// of a layer include all the lower layers.
fn set_up_three_temporal_layers(settings: &mut H264RateControllerSettings) {
    let layer_bitrate_shares: [f32; K_L1T3_NUM_TEMPORAL_LAYERS] = [0.5, 0.7, 1.0];
    settings.num_temporal_layers = K_L1T3_NUM_TEMPORAL_LAYERS;
    settings.layer_settings.clear();
    for (i, share) in layer_bitrate_shares.iter().enumerate() {
        let avg_bitrate = (K_COMMON_AVG_BITRATE as f32 * share) as u32;
        settings
            .layer_settings
            .push(H264RateControllerLayerSettings {
                avg_bitrate,
                peak_bitrate: avg_bitrate,
                hrd_buffer_size: (K_COMMON_HRD_BUFFER_SIZE as f32 * share) as usize,
                min_qp: K_COMMON_QP_MIN,
                max_qp: K_COMMON_QP_MAX,
                frame_rate: K_COMMON_FPS as f32
                    / (1u32 << (K_L1T3_NUM_TEMPORAL_LAYERS - 1 - i)) as f32,
            });
    }
}

/// The expected state of one temporal layer, from the C++ struct
/// `RateControllerTestValues`.
#[derive(Clone, Copy)]
struct ExpectedValues {
    is_buffer_full: bool,
    buffer_size: usize,
    buffer_bytes: usize,
    buffer_bytes_remaining: usize,
    last_frame_buffer_bytes: usize,
    frame_rate_mean_min: f32,
    frame_rate_mean_max: f32,
    last_frame_size_target: usize,
    buffer_fullness: i32,
}

/// `values`: builds an `ExpectedValues`. `sizes` is `[buffer_size,
/// buffer_bytes, buffer_bytes_remaining, last_frame_buffer_bytes]` and
/// `frame_rate_mean` is `[min, max]`.
const fn values(
    is_buffer_full: bool,
    sizes: [usize; 4],
    frame_rate_mean: [f32; 2],
    last_frame_size_target: usize,
    buffer_fullness: i32,
) -> ExpectedValues {
    let [buffer_size, buffer_bytes, buffer_bytes_remaining, last_frame_buffer_bytes] = sizes;
    let [frame_rate_mean_min, frame_rate_mean_max] = frame_rate_mean;
    ExpectedValues {
        is_buffer_full,
        buffer_size,
        buffer_bytes,
        buffer_bytes_remaining,
        last_frame_buffer_bytes,
        frame_rate_mean_min,
        frame_rate_mean_max,
        last_frame_size_target,
        buffer_fullness,
    }
}

/// Checks the state of one temporal layer at `timestamp`, as the C++ test does
/// with its EXPECT calls.
fn check_layer(
    rate_controller: &mut H264RateController,
    layer: usize,
    expected: ExpectedValues,
    timestamp: TimeDelta,
) {
    let mut buffer_fullness = [0i32; K_MAX_NUM_TEMPORAL_LAYERS];
    rate_controller.get_hrd_buffer_fullness(&mut buffer_fullness, timestamp);
    let temporal_layer = rate_controller.temporal_layers(layer);
    assert_eq!(
        expected.buffer_bytes,
        temporal_layer.get_buffer_bytes_at_time(timestamp)
    );
    assert_eq!(
        expected.buffer_bytes_remaining,
        temporal_layer.get_buffer_bytes_remaining_at_time(timestamp)
    );
    let mean = temporal_layer.get_frame_rate_mean();
    assert!(
        expected.frame_rate_mean_min < mean,
        "frame rate mean {mean}"
    );
    assert!(
        expected.frame_rate_mean_max > mean,
        "frame rate mean {mean}"
    );
    assert_eq!(expected.is_buffer_full, temporal_layer.is_buffer_full());
    assert_eq!(expected.buffer_size, temporal_layer.buffer_size());
    assert_eq!(
        expected.last_frame_buffer_bytes,
        temporal_layer.last_frame_buffer_bytes()
    );
    assert_eq!(
        expected.last_frame_size_target,
        temporal_layer.last_frame_size_target_for_testing()
    );
    assert_eq!(expected.buffer_fullness, buffer_fullness[layer]);
}

/// The parameters of `RunTestSequence`.
struct SequenceParams {
    avg_bitrate: u32,
    fps: i64,
    frame_count: usize,
    num_temporal_layers: usize,
    test_sequence_number: i32,
    start_frame_index: i64,
}

/// Runs a loop of predefined encoded frames. The default frame sequence has two
/// intra frames, at the beginning and in the middle of the sequence. The custom
/// sequences (`test_sequence_number` 1 to 3) put the controller into specific
/// states during QP estimation. Returns the index of the last frame.
fn run_test_sequence(
    rate_controller: &mut H264RateController,
    params: &SequenceParams,
    last_intra_frame_qp: &mut i32,
    last_inter_frame_qp: &mut i32,
) -> i64 {
    const K_FIRST_INTRA_FRAME_INDEX: usize = 0;
    let second_intra_frame_index = params.frame_count / 2;
    let frame_size = (params.avg_bitrate / 8 / params.fps as u32) as usize;

    // Two temporal layers test.
    const CUSTOM_FRAMES_1: [usize; 15] = [
        12500, 3000, 4000, 3000, 4000, 15000, 13000, 2500, 3700, 3200, 3500, 3000, 3500, 3000, 2000,
    ];
    // Two temporal layers test with Fixed Delta QP mode enabled.
    const CUSTOM_FRAMES_2: [usize; 12] = [
        12500, 3000, 4000, 3000, 4000, 15000, 13000, 2500, 3700, 3200, 0, 0,
    ];

    let mut frames: Vec<usize> = Vec::with_capacity(params.frame_count);
    for i in 0..params.frame_count {
        let size = match params.test_sequence_number {
            1 => CUSTOM_FRAMES_1[i.min(14)],
            2 => CUSTOM_FRAMES_2[i.min(10)],
            3 => 0,
            _ => frame_size,
        };
        frames.push(size);
    }

    let is_second_intra_frame = |frame_index: usize| {
        params.test_sequence_number <= 0 && frame_index == second_intra_frame_index
    };
    if params.test_sequence_number <= 0 {
        frames[K_FIRST_INTRA_FRAME_INDEX] *= 3;
        frames[second_intra_frame_index] *= 3;
    }

    let mut timestamp = TimeDelta::from_micros(params.start_frame_index * 1_000_000 / params.fps);
    let mut layer_index = 0;
    for (frame_index, encoded_size) in frames.into_iter().enumerate() {
        if params.num_temporal_layers > 1 {
            if frame_index == K_FIRST_INTRA_FRAME_INDEX
                || is_second_intra_frame(frame_index)
                || layer_index == 1
            {
                layer_index = 0;
            } else {
                layer_index = 1;
            }
        }
        for i in 0..params.num_temporal_layers {
            rate_controller
                .temporal_layers(i)
                .shrink_hrd_buffer(timestamp);
        }
        if frame_index == K_FIRST_INTRA_FRAME_INDEX || is_second_intra_frame(frame_index) {
            rate_controller.estimate_intra_frame_qp(timestamp);
            *last_intra_frame_qp =
                rate_controller.temporal_layers(layer_index).curr_frame_qp() as i32;
            rate_controller.finish_intra_frame(encoded_size, timestamp);
        } else {
            rate_controller.estimate_inter_frame_qp(layer_index, timestamp);
            *last_inter_frame_qp =
                rate_controller.temporal_layers(layer_index).curr_frame_qp() as i32;
            rate_controller.finish_inter_frame(layer_index, encoded_size, timestamp);
        }
        timestamp += frame_interval(params.fps);
    }
    params.start_frame_index + params.frame_count as i64
}

/// The timestamp of the frame after the sequence, `last * 1e6 / fps`.
fn timestamp_after(last_frame_index: i64, fps: i64) -> TimeDelta {
    TimeDelta::from_micros(last_frame_index * 1_000_000 / fps)
}

#[test]
fn run_h264_rate_controller_1_temporal_layer_test() {
    const TEST_SEQUENCE_FRAME_COUNT: usize = 30;
    let expected_values1 = values(false, [40000, 0, 40000, 0], [29.9, 30.1], 0, 0);
    let expected_values2 = values(false, [40000, 16633, 23367, 20801], [29.9, 30.1], 4104, 41);
    const EXPECTED_INTRA_FRAME_QP2: i32 = 34;
    const EXPECTED_INTER_FRAME_QP2: i32 = 36;

    let settings = common_settings();
    let mut rate_controller = H264RateController::new(settings);
    rate_controller.reset_frame_number();

    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values1,
        TimeDelta::ZERO,
    );

    let mut last_intra_frame_qp = 0;
    let mut last_inter_frame_qp = 0;
    let last_frame_index = run_test_sequence(
        &mut rate_controller,
        &SequenceParams {
            avg_bitrate: K_COMMON_AVG_BITRATE,
            fps: K_COMMON_FPS,
            frame_count: TEST_SEQUENCE_FRAME_COUNT,
            num_temporal_layers: 1,
            test_sequence_number: 0,
            start_frame_index: 0,
        },
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    let timestamp = timestamp_after(last_frame_index, K_COMMON_FPS);
    assert_eq!(EXPECTED_INTRA_FRAME_QP2, last_intra_frame_qp);
    assert_eq!(EXPECTED_INTER_FRAME_QP2, last_inter_frame_qp);
    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values2,
        timestamp,
    );
}

#[test]
fn run_h264_rate_controller_2_temporal_layers_test() {
    const TEST_SEQUENCE_FRAME_COUNT: usize = 30;
    let expected_values_layer01 = values(false, [26666, 0, 26666, 0], [29.9, 30.1], 0, 0);
    let expected_values_layer11 = values(false, [40000, 0, 40000, 0], [29.9, 30.1], 0, 0);
    let expected_values_layer02 = values(false, [26666, 1387, 25279, 4166], [15.0, 15.1], 6344, 5);
    let expected_values_layer12 =
        values(false, [40000, 16633, 23367, 20801], [15.0, 15.1], 3214, 41);
    const EXPECTED_INTRA_FRAME_QP2: i32 = 34;
    const EXPECTED_INTER_FRAME_QP2: i32 = 29;
    let expected_values_layer03 = values(false, [26666, 0, 26666, 2000], [15.0, 15.1], 8011, 0);
    let expected_values_layer13 = values(false, [40000, 522, 39478, 4690], [15.0, 15.1], 4821, 1);
    const EXPECTED_INTRA_FRAME_QP3: i32 = 34;
    const EXPECTED_INTER_FRAME_QP3: i32 = 44;

    let mut settings = common_settings();
    settings.num_temporal_layers = 2;
    settings.layer_settings[0].avg_bitrate = K_COMMON_AVG_BITRATE * 2 / 3;
    settings.layer_settings[0].hrd_buffer_size = K_COMMON_HRD_BUFFER_SIZE * 2 / 3;
    settings.layer_settings[0].frame_rate = (K_COMMON_FPS / 2) as f32;
    settings
        .layer_settings
        .push(H264RateControllerLayerSettings {
            avg_bitrate: K_COMMON_AVG_BITRATE,
            hrd_buffer_size: K_COMMON_HRD_BUFFER_SIZE,
            min_qp: K_COMMON_QP_MIN,
            max_qp: K_COMMON_QP_MAX,
            frame_rate: K_COMMON_FPS as f32,
            ..Default::default()
        });
    let mut rate_controller = H264RateController::new(settings);

    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values_layer01,
        TimeDelta::ZERO,
    );
    check_layer(
        &mut rate_controller,
        K_LAYER1_INDEX,
        expected_values_layer11,
        TimeDelta::ZERO,
    );

    let mut last_intra_frame_qp = 0;
    let mut last_inter_frame_qp = 0;
    let mut params = SequenceParams {
        avg_bitrate: K_COMMON_AVG_BITRATE,
        fps: K_COMMON_FPS,
        frame_count: TEST_SEQUENCE_FRAME_COUNT,
        num_temporal_layers: 2,
        test_sequence_number: 0,
        start_frame_index: 0,
    };
    let last_frame_index = run_test_sequence(
        &mut rate_controller,
        &params,
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    let timestamp = timestamp_after(last_frame_index, K_COMMON_FPS);
    assert_eq!(EXPECTED_INTRA_FRAME_QP2, last_intra_frame_qp);
    assert_eq!(EXPECTED_INTER_FRAME_QP2, last_inter_frame_qp);
    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values_layer02,
        timestamp,
    );
    check_layer(
        &mut rate_controller,
        K_LAYER1_INDEX,
        expected_values_layer12,
        timestamp,
    );

    // Run test sequence 1. The following use cases are tested:
    //   1. Start the Limit Base QP procedure in ClipInterFrameQP(). The buffer
    //      size gradually decreases and the Limit Base QP is turned off when the
    //      buffer fullness of the enhanced layer reaches 35%.
    //   2. Adjusting the min_qp value in ClipInterFrameQP() when the buffer
    //      reaches full capacity.
    //   3. Setting the overshooting timestamp and increasing min_qp and max_qp
    //      in ClipInterFrameQP().
    //   4. The QP is set to the maximum value when the buffer is full in
    //      EstimateInterFrameQP().
    params.start_frame_index = last_frame_index;
    params.test_sequence_number = 1;
    let last_frame_index = run_test_sequence(
        &mut rate_controller,
        &params,
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    let timestamp = timestamp_after(last_frame_index, K_COMMON_FPS);
    assert_eq!(EXPECTED_INTRA_FRAME_QP3, last_intra_frame_qp);
    assert_eq!(EXPECTED_INTER_FRAME_QP3, last_inter_frame_qp);
    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values_layer03,
        timestamp,
    );
    check_layer(
        &mut rate_controller,
        K_LAYER1_INDEX,
        expected_values_layer13,
        timestamp,
    );
}

#[test]
fn run_h264_rate_controller_2_temporal_layers_below_3_fps_test() {
    const FPS: i64 = 2;
    const TEST_SEQUENCE_FRAME_COUNT: usize = 60;
    let mut settings = common_settings();
    settings.num_temporal_layers = 2;
    settings.layer_settings[0].avg_bitrate = K_COMMON_AVG_BITRATE * 2 / 3;
    settings.layer_settings[0].hrd_buffer_size = K_COMMON_HRD_BUFFER_SIZE * 2 / 3;
    settings.layer_settings[0].frame_rate = (FPS / 2) as f32;
    settings
        .layer_settings
        .push(H264RateControllerLayerSettings {
            avg_bitrate: K_COMMON_AVG_BITRATE,
            hrd_buffer_size: K_COMMON_HRD_BUFFER_SIZE,
            min_qp: K_COMMON_QP_MIN,
            max_qp: K_COMMON_QP_MAX,
            frame_rate: FPS as f32,
            ..Default::default()
        });
    let mut rate_controller = H264RateController::new(settings);

    let mut last_intra_frame_qp = 0;
    let mut last_inter_frame_qp = 0;
    // All-zero frame sizes drain the HRD buffers and walk the base layer QP
    // down toward the minimum.
    run_test_sequence(
        &mut rate_controller,
        &SequenceParams {
            avg_bitrate: K_COMMON_AVG_BITRATE,
            fps: FPS,
            frame_count: TEST_SEQUENCE_FRAME_COUNT,
            num_temporal_layers: 2,
            test_sequence_number: 3,
            start_frame_index: 0,
        },
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    assert!(last_inter_frame_qp >= K_COMMON_QP_MIN as i32);
}

#[test]
fn run_h264_rate_controller_2_temporal_layers_fixed_delta_qp_test() {
    const TEST_SEQUENCE_FRAME_COUNT: usize = 30;
    const QP_MIN: u32 = 25;
    let expected_values_layer01 = values(false, [26666, 0, 26666, 0], [29.9, 30.1], 0, 0);
    let expected_values_layer11 = values(false, [40000, 0, 40000, 0], [29.9, 30.1], 0, 0);
    const EXPECTED_INTRA_FRAME_QP2: i32 = 28;
    const EXPECTED_INTER_FRAME_QP2: i32 = 30;
    let expected_values_layer02 = values(false, [26666, 1387, 25279, 4166], [15.0, 15.1], 3790, 5);
    let expected_values_layer12 = values(false, [40000, 16633, 23367, 20801], [15.0, 15.1], 0, 41);
    const EXPECTED_INTRA_FRAME_QP3: i32 = 39;
    const EXPECTED_INTER_FRAME_QP3: i32 = 25;
    let expected_values_layer03 = values(false, [26666, 0, 26666, 0], [15.0, 15.1], 8007, 0);
    let expected_values_layer13 = values(false, [40000, 0, 40000, 0], [15.0, 15.1], 1333, 0);

    let mut settings = common_settings();
    settings.content_type = ContentType::Display;
    settings.fixed_delta_qp = Some(0);
    settings.num_temporal_layers = 2;
    settings.layer_settings[0].avg_bitrate = K_COMMON_AVG_BITRATE * 2 / 3;
    settings.layer_settings[0].hrd_buffer_size = K_COMMON_HRD_BUFFER_SIZE * 2 / 3;
    settings.layer_settings[0].min_qp = QP_MIN;
    settings.layer_settings[0].frame_rate = (K_COMMON_FPS / 2) as f32;
    settings
        .layer_settings
        .push(H264RateControllerLayerSettings {
            avg_bitrate: K_COMMON_AVG_BITRATE,
            hrd_buffer_size: K_COMMON_HRD_BUFFER_SIZE,
            min_qp: QP_MIN,
            max_qp: K_COMMON_QP_MAX,
            frame_rate: K_COMMON_FPS as f32,
            ..Default::default()
        });
    let mut rate_controller = H264RateController::new(settings);

    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values_layer01,
        TimeDelta::ZERO,
    );
    check_layer(
        &mut rate_controller,
        K_LAYER1_INDEX,
        expected_values_layer11,
        TimeDelta::ZERO,
    );

    let mut last_intra_frame_qp = 0;
    let mut last_inter_frame_qp = 0;
    let mut params = SequenceParams {
        avg_bitrate: K_COMMON_AVG_BITRATE,
        fps: K_COMMON_FPS,
        frame_count: TEST_SEQUENCE_FRAME_COUNT,
        num_temporal_layers: 2,
        test_sequence_number: 0,
        start_frame_index: 0,
    };
    let last_frame_index = run_test_sequence(
        &mut rate_controller,
        &params,
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    let timestamp = timestamp_after(last_frame_index, K_COMMON_FPS);
    assert_eq!(EXPECTED_INTRA_FRAME_QP2, last_intra_frame_qp);
    assert_eq!(EXPECTED_INTER_FRAME_QP2, last_inter_frame_qp);
    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values_layer02,
        timestamp,
    );
    check_layer(
        &mut rate_controller,
        K_LAYER1_INDEX,
        expected_values_layer12,
        timestamp,
    );

    // Run test sequences 2 and 3. The following use cases are tested:
    //   1. The QP difference between the enhanced and base layers is more than
    //      4. This indicates the HRD overflow and the min_qp is increased. The
    //      ClipInterFrameQP() method handles this scenario.
    //   2. The test sequence triggers the setting of undershoot_delta_qp. Under
    //      this condition, the QP for the enhanced layer is reduced by the
    //      undershoot value within the EstimateInterFrameQP() method.
    params.start_frame_index = last_frame_index;
    params.test_sequence_number = 2;
    let last_frame_index = run_test_sequence(
        &mut rate_controller,
        &params,
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    params.start_frame_index = last_frame_index;
    params.test_sequence_number = 3;
    let last_frame_index = run_test_sequence(
        &mut rate_controller,
        &params,
        &mut last_intra_frame_qp,
        &mut last_inter_frame_qp,
    );
    let timestamp = timestamp_after(last_frame_index, K_COMMON_FPS);
    assert_eq!(EXPECTED_INTRA_FRAME_QP3, last_intra_frame_qp);
    assert_eq!(EXPECTED_INTER_FRAME_QP3, last_inter_frame_qp);
    check_layer(
        &mut rate_controller,
        K_LAYER0_INDEX,
        expected_values_layer03,
        timestamp,
    );
    check_layer(
        &mut rate_controller,
        K_LAYER1_INDEX,
        expected_values_layer13,
        timestamp,
    );
}

#[test]
fn run_h264_rate_controller_framerate_mean_test() {
    const FRAME_RATE_EXPECTED_VALUES: [f32; 2] = [29.9, 30.1];
    let mut rate_controller = H264RateController::new(common_settings());
    let frame_size = (K_COMMON_AVG_BITRATE / 8 / K_COMMON_FPS as u32) as usize;
    let mut timestamp = TimeDelta::ZERO;
    let layer = rate_controller.temporal_layers(K_LAYER0_INDEX);

    layer.add_frame_timestamp(timestamp);
    layer.add_frame_bytes(frame_size, timestamp);
    timestamp += frame_interval(K_COMMON_FPS);
    layer.add_frame_timestamp(timestamp);
    layer.add_frame_bytes(frame_size, timestamp);
    let mean = layer.get_frame_rate_mean();
    assert!(FRAME_RATE_EXPECTED_VALUES[0] < mean);
    assert!(FRAME_RATE_EXPECTED_VALUES[1] > mean);

    timestamp += TimeDelta::from_micros(100);
    layer.add_frame_timestamp(timestamp);
    layer.add_frame_bytes(frame_size, timestamp);
    timestamp += TimeDelta::from_micros(100);
    layer.add_frame_timestamp(timestamp);
    layer.add_frame_bytes(frame_size, timestamp);
    let mean = layer.get_frame_rate_mean();
    assert!(FRAME_RATE_EXPECTED_VALUES[0] < mean);
    assert!(FRAME_RATE_EXPECTED_VALUES[1] > mean);
}

#[test]
fn run_h264_rate_controller_set_buffer_parameters_test() {
    let expected_values = values(false, [80000, 4166, 75834, 4166], [0.0, 0.0], 0, 0);
    let mut rate_controller = H264RateController::new(common_settings());
    let frame_size = (K_COMMON_AVG_BITRATE / 8 / K_COMMON_FPS as u32) as usize;
    let mut timestamp = TimeDelta::ZERO;

    let layer = rate_controller.temporal_layers(K_LAYER0_INDEX);
    layer.add_frame_timestamp(timestamp);
    layer.add_frame_bytes(frame_size, timestamp);
    timestamp += frame_interval(K_COMMON_FPS);
    layer.set_buffer_parameters(
        K_COMMON_HRD_BUFFER_SIZE * 2,
        K_COMMON_AVG_BITRATE * 2,
        K_COMMON_PEAK_BITRATE * 2,
        false,
    );
    layer.add_frame_timestamp(timestamp);
    layer.add_frame_bytes(frame_size, timestamp);

    assert_eq!(
        expected_values.buffer_bytes,
        layer.get_buffer_bytes_at_time(timestamp)
    );
    assert_eq!(
        expected_values.buffer_bytes_remaining,
        layer.get_buffer_bytes_remaining_at_time(timestamp)
    );
    assert_eq!(expected_values.is_buffer_full, layer.is_buffer_full());
    assert_eq!(expected_values.buffer_size, layer.buffer_size());
    assert_eq!(
        expected_values.last_frame_buffer_bytes,
        layer.last_frame_buffer_bytes()
    );
}

#[test]
fn run_h264_rate_controller_intra_encoded_frame_test() {
    let expected_values = values(true, [40000, 53499, 0, 53499], [0.0, 0.0], 0, 0);
    const EXPECTED_TARGET_FPS_MIN: f32 = 4.9;
    const EXPECTED_TARGET_FPS_MAX: f32 = 5.1;
    let mut rate_controller = H264RateController::new(common_settings());
    let frame_size1: usize = 21000;
    let frame_size2: usize = 25000;
    let frame_size3: usize = 10000;
    let frame_size4: usize = 10000;
    let mut timestamp = TimeDelta::ZERO;

    rate_controller.update_frame_size(Size::new(1920, 1080));
    rate_controller.estimate_intra_frame_qp(timestamp);
    rate_controller.finish_intra_frame(frame_size1, timestamp);
    timestamp += frame_interval(K_COMMON_FPS);

    rate_controller.update_frame_size(Size::new(1280, 720));
    rate_controller.estimate_intra_frame_qp(timestamp);
    rate_controller.finish_intra_frame(frame_size2, timestamp);
    timestamp += frame_interval(K_COMMON_FPS);

    rate_controller.update_frame_size(Size::new(1920, 1080));
    rate_controller.estimate_intra_frame_qp(timestamp);
    rate_controller.finish_intra_frame(frame_size3, timestamp);
    timestamp += frame_interval(K_COMMON_FPS);

    rate_controller.estimate_intra_frame_qp(timestamp);
    rate_controller.finish_intra_frame(frame_size4, timestamp);

    let layer = rate_controller.temporal_layers(K_LAYER0_INDEX);
    assert_eq!(
        expected_values.buffer_bytes,
        layer.get_buffer_bytes_at_time(timestamp)
    );
    assert_eq!(
        expected_values.buffer_bytes_remaining,
        layer.get_buffer_bytes_remaining_at_time(timestamp)
    );
    assert_eq!(expected_values.is_buffer_full, layer.is_buffer_full());
    assert_eq!(expected_values.buffer_size, layer.buffer_size());
    assert_eq!(
        expected_values.last_frame_buffer_bytes,
        layer.last_frame_buffer_bytes()
    );

    let target_fps = rate_controller.target_fps_for_testing();
    assert!(EXPECTED_TARGET_FPS_MIN < target_fps);
    assert!(EXPECTED_TARGET_FPS_MAX > target_fps);
}

/// An inter encoded frame of the given layer and size.
struct InterFrame {
    layer: usize,
    size: usize,
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_hrd_test() {
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    let mut rate_controller = H264RateController::new(settings);
    let timestamp = TimeDelta::ZERO;

    rate_controller.estimate_intra_frame_qp(timestamp);
    rate_controller.finish_intra_frame(10000, timestamp);

    const INTER_FRAMES: [InterFrame; 3] = [
        InterFrame {
            layer: K_LAYER2_INDEX,
            size: 1000,
        },
        InterFrame {
            layer: K_LAYER1_INDEX,
            size: 3000,
        },
        InterFrame {
            layer: K_LAYER2_INDEX,
            size: 500,
        },
    ];
    for frame in INTER_FRAMES {
        rate_controller.estimate_inter_frame_qp(frame.layer, timestamp);
        rate_controller.finish_inter_frame(frame.layer, frame.size, timestamp);
    }

    assert_eq!(
        10000,
        rate_controller
            .temporal_layers(K_LAYER0_INDEX)
            .get_buffer_bytes_at_time(timestamp)
    );
    assert_eq!(
        13000,
        rate_controller
            .temporal_layers(K_LAYER1_INDEX)
            .get_buffer_bytes_at_time(timestamp)
    );
    assert_eq!(
        14500,
        rate_controller
            .temporal_layers(K_LAYER2_INDEX)
            .get_buffer_bytes_at_time(timestamp)
    );

    let mut buffer_fullness = [0i32; K_L1T3_NUM_TEMPORAL_LAYERS];
    rate_controller.get_hrd_buffer_fullness(&mut buffer_fullness, timestamp);
    assert_eq!(50, buffer_fullness[K_LAYER0_INDEX]);
    assert_eq!(46, buffer_fullness[K_LAYER1_INDEX]);
    assert_eq!(36, buffer_fullness[K_LAYER2_INDEX]);
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_test() {
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    let mut rate_controller = H264RateController::new(settings);
    const FRAME_SIZES: [usize; 3] = [8333, 3333, 2500];
    const FRAME_COUNT: i64 = 120;

    for i in 0..FRAME_COUNT {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            rate_controller.finish_intra_frame(FRAME_SIZES[K_LAYER0_INDEX] * 3 / 2, timestamp);
            continue;
        }

        rate_controller.estimate_inter_frame_qp(layer, timestamp);
        let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
        if layer != K_LAYER0_INDEX {
            let base_qp = rate_controller
                .temporal_layers(K_LAYER0_INDEX)
                .curr_frame_qp();
            assert!(qp >= base_qp, "frame {i}");
            assert!(qp <= base_qp + 6, "frame {i}");
        }
        rate_controller.finish_inter_frame(layer, FRAME_SIZES[layer], timestamp);

        for tl in layer..K_L1T3_NUM_TEMPORAL_LAYERS {
            assert!(
                !rate_controller.temporal_layers(tl).is_buffer_full(),
                "frame {i} layer {tl}"
            );
        }
    }

    let mean0 = rate_controller
        .temporal_layers(K_LAYER0_INDEX)
        .get_frame_rate_mean();
    let mean1 = rate_controller
        .temporal_layers(K_LAYER1_INDEX)
        .get_frame_rate_mean();
    let mean2 = rate_controller
        .temporal_layers(K_LAYER2_INDEX)
        .get_frame_rate_mean();
    assert!((7.5 - mean0).abs() <= 0.1, "{mean0}");
    assert!((7.5 - mean1).abs() <= 0.1, "{mean1}");
    assert!((15.0 - mean2).abs() <= 0.1, "{mean2}");
}

/// The encoded size at a QP, for a layer with the size `sizes_at_qp26`. The
/// size doubles every six QP steps down.
fn frame_size_at_qp(sizes_at_qp26: f64, qp: u32) -> usize {
    (sizes_at_qp26 * 2f64.powf((26.0 - f64::from(qp)) / 6.0)) as usize
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_limit_lower_layers_qp_test() {
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    let mut rate_controller = H264RateController::new(settings);
    const FRAME_SIZES_AT_QP26: [f64; 3] = [16666.0, 9428.0, 20000.0];
    const FRAME_COUNT: i64 = 300;
    const WARM_UP_FRAME_COUNT: i64 = 30;
    let mut max_top_layer_buffer_fullness = 0;
    let mut base_layer_qp_sum: u32 = 0;
    let mut base_layer_frame_count: u32 = 0;

    for i in 0..FRAME_COUNT {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            let qp = rate_controller
                .temporal_layers(K_LAYER0_INDEX)
                .curr_frame_qp();
            rate_controller.finish_intra_frame(
                frame_size_at_qp(FRAME_SIZES_AT_QP26[K_LAYER0_INDEX], qp),
                timestamp,
            );
            continue;
        }

        rate_controller.estimate_inter_frame_qp(layer, timestamp);
        let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
        rate_controller.finish_inter_frame(
            layer,
            frame_size_at_qp(FRAME_SIZES_AT_QP26[layer], qp),
            timestamp,
        );

        if i >= WARM_UP_FRAME_COUNT {
            if layer == K_LAYER0_INDEX {
                base_layer_qp_sum += rate_controller
                    .temporal_layers(K_LAYER0_INDEX)
                    .curr_frame_qp();
                base_layer_frame_count += 1;
            }
            assert!(
                !rate_controller
                    .temporal_layers(K_LAYER2_INDEX)
                    .is_buffer_full(),
                "frame {i}"
            );
            let mut buffer_fullness = [0i32; K_L1T3_NUM_TEMPORAL_LAYERS];
            rate_controller.get_hrd_buffer_fullness(&mut buffer_fullness, timestamp);
            max_top_layer_buffer_fullness =
                max_top_layer_buffer_fullness.max(buffer_fullness[K_LAYER2_INDEX]);
        }
    }

    assert!(max_top_layer_buffer_fullness < 70);
    assert!(f64::from(base_layer_qp_sum) / f64::from(base_layer_frame_count) >= 34.0);
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_steady_bitrate_test() {
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    let mut rate_controller = H264RateController::new(settings);
    const FRAME_SIZES_AT_QP26: [f64; 3] = [16666.0, 9428.0, 20000.0];
    const SECONDS: i64 = 20;
    const SETTLE_SECONDS: usize = 3;
    let mut bytes_per_second = [0usize; SECONDS as usize];

    for i in 0..SECONDS * K_COMMON_FPS {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        let encoded_size;
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            let qp = rate_controller
                .temporal_layers(K_LAYER0_INDEX)
                .curr_frame_qp();
            encoded_size = frame_size_at_qp(FRAME_SIZES_AT_QP26[K_LAYER0_INDEX], qp);
            rate_controller.finish_intra_frame(encoded_size, timestamp);
        } else {
            rate_controller.estimate_inter_frame_qp(layer, timestamp);
            let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
            encoded_size = frame_size_at_qp(FRAME_SIZES_AT_QP26[layer], qp);
            rate_controller.finish_inter_frame(layer, encoded_size, timestamp);
        }
        bytes_per_second[(i / K_COMMON_FPS) as usize] += encoded_size;
    }

    for (second, bytes) in bytes_per_second.iter().enumerate().skip(SETTLE_SECONDS) {
        let bitrate_ratio = 8.0 * *bytes as f64 / f64::from(K_COMMON_AVG_BITRATE);
        assert!(bitrate_ratio > 0.9, "second {second}");
        assert!(bitrate_ratio < 1.1, "second {second}");
    }
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_base_layer_qp_ramp_test() {
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    let mut rate_controller = H264RateController::new(settings);
    const SMALL_FRAME_SIZE: usize = 500;
    const FRAME_COUNT: i64 = 33;
    let mut previous_base_layer_qp: u32 = 0;
    let mut num_lowered_base_layer_qps = 0;

    for i in 0..FRAME_COUNT {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            rate_controller.finish_intra_frame(SMALL_FRAME_SIZE, timestamp);
            continue;
        }

        rate_controller.estimate_inter_frame_qp(layer, timestamp);
        let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
        if layer == K_LAYER0_INDEX {
            if previous_base_layer_qp > 0 {
                assert_eq!(previous_base_layer_qp.wrapping_sub(4), qp, "frame {i}");
                num_lowered_base_layer_qps += 1;
            }
            previous_base_layer_qp = qp;
        } else {
            assert_eq!(
                rate_controller
                    .temporal_layers(K_LAYER0_INDEX)
                    .curr_frame_qp(),
                qp,
                "frame {i}"
            );
        }
        rate_controller.finish_inter_frame(layer, SMALL_FRAME_SIZE, timestamp);
    }
    assert_eq!(7, num_lowered_base_layer_qps);
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_base_layer_qp_ramp_at_low_fps_test() {
    const SMALL_FRAME_SIZE: usize = 500;
    const FRAME_COUNT: i64 = 17;
    for (fps, qp_step) in [(8i64, 4u32), (2, 8)] {
        let mut settings = common_settings();
        set_up_three_temporal_layers(&mut settings);
        let mut rate_controller = H264RateController::new(settings);
        let mut previous_base_layer_qp: u32 = 0;
        let mut num_lowered_base_layer_qps = 0;

        for i in 0..FRAME_COUNT {
            let timestamp = seconds_over_fps(i, fps);
            let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
            rate_controller
                .temporal_layers(layer)
                .shrink_hrd_buffer(timestamp);
            if i == 0 {
                rate_controller.estimate_intra_frame_qp(timestamp);
                rate_controller.finish_intra_frame(SMALL_FRAME_SIZE, timestamp);
                continue;
            }

            rate_controller.estimate_inter_frame_qp(layer, timestamp);
            let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
            if layer == K_LAYER0_INDEX {
                if previous_base_layer_qp > 0 {
                    assert_eq!(
                        previous_base_layer_qp.wrapping_sub(qp_step),
                        qp,
                        "{fps} fps frame {i}"
                    );
                    num_lowered_base_layer_qps += 1;
                }
                previous_base_layer_qp = qp;
            }
            rate_controller.finish_inter_frame(layer, SMALL_FRAME_SIZE, timestamp);
        }
        assert_eq!(3, num_lowered_base_layer_qps, "{fps} fps");
    }
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_burst_raises_lower_layers_qp_test() {
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    let mut rate_controller = H264RateController::new(settings);
    const FRAME_SIZES_AT_QP26: [f64; 3] = [16666.0, 9428.0, 4000.0];
    const BURST_START_FRAME: i64 = 150;
    const BURST_GROWTH: f64 = 12.0;
    let frame_size = |frame: i64, layer: usize, qp: u32| {
        let growth = if layer == K_LAYER2_INDEX && frame >= BURST_START_FRAME {
            BURST_GROWTH
        } else {
            1.0
        };
        (FRAME_SIZES_AT_QP26[layer] * growth * 2f64.powf((26.0 - f64::from(qp)) / 6.0)) as usize
    };
    const FRAME_COUNT: i64 = 200;
    let mut lower_layers_qp_raised = false;

    for i in 0..FRAME_COUNT {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            let qp = rate_controller
                .temporal_layers(K_LAYER0_INDEX)
                .curr_frame_qp();
            rate_controller.finish_intra_frame(frame_size(i, K_LAYER0_INDEX, qp), timestamp);
            continue;
        }

        let mut buffer_fullness = [0i32; K_L1T3_NUM_TEMPORAL_LAYERS];
        rate_controller.get_hrd_buffer_fullness(&mut buffer_fullness, timestamp);
        rate_controller.estimate_inter_frame_qp(layer, timestamp);
        let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
        if layer == K_LAYER0_INDEX
            && !lower_layers_qp_raised
            && buffer_fullness[K_LAYER2_INDEX] > 95
        {
            assert!(
                qp + 2
                    >= rate_controller
                        .temporal_layers(K_LAYER2_INDEX)
                        .curr_frame_qp(),
                "frame {i}"
            );
            lower_layers_qp_raised = true;
        }
        rate_controller.finish_inter_frame(layer, frame_size(i, layer, qp), timestamp);
    }
    assert!(lower_layers_qp_raised);
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_fixed_delta_qp_test() {
    const FIXED_DELTA_QP: i32 = 2;
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    settings.fixed_delta_qp = Some(FIXED_DELTA_QP);
    let mut rate_controller = H264RateController::new(settings);
    const FRAME_SIZES: [usize; 3] = [8333, 3333, 2500];
    const FRAME_COUNT: i64 = 60;

    for i in 0..FRAME_COUNT {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            rate_controller.finish_intra_frame(FRAME_SIZES[K_LAYER0_INDEX], timestamp);
            continue;
        }

        rate_controller.estimate_inter_frame_qp(layer, timestamp);
        if layer != K_LAYER0_INDEX {
            let base_qp = rate_controller
                .temporal_layers(K_LAYER0_INDEX)
                .curr_frame_qp();
            assert_eq!(
                rate_controller.temporal_layers(layer).curr_frame_qp(),
                base_qp.wrapping_add(FIXED_DELTA_QP as u32),
                "frame {i} layer {layer}"
            );
        }
        rate_controller.finish_inter_frame(layer, FRAME_SIZES[layer], timestamp);
    }
}

#[test]
fn run_h264_rate_controller_3_temporal_layers_fixed_delta_qp_base_layer_follows_test() {
    const FIXED_DELTA_QP: i32 = 0;
    let mut settings = common_settings();
    set_up_three_temporal_layers(&mut settings);
    settings.fixed_delta_qp = Some(FIXED_DELTA_QP);
    let mut rate_controller = H264RateController::new(settings);
    const FRAME_SIZES: [usize; 3] = [8333, 3333, 2500];
    const OVERFLOW_FRAME_INDEX: i64 = 42;
    const OVERFLOW_BUFFER_BYTES: usize = K_COMMON_HRD_BUFFER_SIZE + 6000;
    const SMALL_FRAME_SIZE: usize = 500;
    let mut top_layer_qp: u32 = 0;

    for i in 0..=OVERFLOW_FRAME_INDEX + 2 {
        let timestamp = seconds_over_fps(i, K_COMMON_FPS);
        let layer = K_L1T3_LAYER_PATTERN[i as usize % K_L1T3_LAYER_PATTERN.len()];
        rate_controller
            .temporal_layers(layer)
            .shrink_hrd_buffer(timestamp);
        if i == 0 {
            rate_controller.estimate_intra_frame_qp(timestamp);
            rate_controller.finish_intra_frame(FRAME_SIZES[K_LAYER0_INDEX], timestamp);
            continue;
        }

        rate_controller.estimate_inter_frame_qp(layer, timestamp);
        let qp = rate_controller.temporal_layers(layer).curr_frame_qp();
        let mut frame_size = FRAME_SIZES[layer];
        if i == OVERFLOW_FRAME_INDEX {
            assert_eq!(K_LAYER1_INDEX, layer);
            frame_size = OVERFLOW_BUFFER_BYTES
                - rate_controller
                    .temporal_layers(K_LAYER2_INDEX)
                    .get_buffer_bytes_at_time(timestamp);
        } else if i == OVERFLOW_FRAME_INDEX + 1 {
            assert_eq!(K_LAYER2_INDEX, layer);
            assert_eq!(K_COMMON_QP_MAX, qp);
            top_layer_qp = qp;
            frame_size = SMALL_FRAME_SIZE;
        } else if i == OVERFLOW_FRAME_INDEX + 2 {
            assert_eq!(K_LAYER0_INDEX, layer);
            assert!(
                rate_controller
                    .temporal_layers(K_LAYER2_INDEX)
                    .get_buffer_bytes_at_time(timestamp)
                    < K_COMMON_HRD_BUFFER_SIZE
            );
            assert!(qp >= top_layer_qp.wrapping_sub(FIXED_DELTA_QP as u32));
        }
        rate_controller.finish_inter_frame(layer, frame_size, timestamp);
    }
}
