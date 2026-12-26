// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/gpu_video_encode_accelerator_helpers.h`: bitrate allocation and
//! buffer sizes for the hardware video encoders, and the encoding latency
//! histograms.
//!
//! The UMA histograms go to a [`Histograms`] handle that the caller passes in,
//! not to a global, as the chromium-base stand-in requires.

use std::cmp::min;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use media_base_s3::video_codecs::get_codec_name_for_uma;
use media_base_s3::video_codecs::VideoCodec;
use media_base_s4::bitrate::Bitrate;
use media_base_s4::bitrate::Mode;
use media_base_s5::video_bitrate_allocation::VideoBitrateAllocation;
use net_url_request_s2::video_encode_accelerator::Config;
use ui_gfx_s1::geometry::size::Size;

use crate::cpp::max_cpp;

const K_MAX_SPATIAL_LAYERS: usize = 3;
const K_MAX_TEMPORAL_LAYERS: usize = 3;
const K_MAX_BITSTREAM_BUFFER_SIZE_IN_BYTES: usize = 2 * 1024 * 1024; // 2MB
const K_1080P_SIZE_IN_PIXELS: i32 = 1920 * 1080;
const K_1440P_SIZE_IN_PIXELS: i32 = 2560 * 1440;

struct BitstreamBufferSizeInfo {
    coded_size_area: i32,
    bitrate_in_bps: u32,
    framerate: u32,
    buffer_size_in_bytes: u32,
}

const K_BITSTREAM_BUFFER_SIZE_TABLE: [BitstreamBufferSizeInfo; 5] = [
    BitstreamBufferSizeInfo {
        coded_size_area: 320 * 180,
        bitrate_in_bps: 100000,
        framerate: 30,
        buffer_size_in_bytes: 15000,
    },
    BitstreamBufferSizeInfo {
        coded_size_area: 640 * 360,
        bitrate_in_bps: 500000,
        framerate: 30,
        buffer_size_in_bytes: 52000,
    },
    BitstreamBufferSizeInfo {
        coded_size_area: 1280 * 720,
        bitrate_in_bps: 1200000,
        framerate: 30,
        buffer_size_in_bytes: 110000,
    },
    BitstreamBufferSizeInfo {
        coded_size_area: 1920 * 1080,
        bitrate_in_bps: 4000000,
        framerate: 30,
        buffer_size_in_bytes: 380000,
    },
    BitstreamBufferSizeInfo {
        coded_size_area: 3840 * 2160,
        bitrate_in_bps: 20000000,
        framerate: 30,
        buffer_size_in_bytes: 970000,
    },
];

/// `size.GetArea()`, which is a CHECK in C++ when the area overflows `int`.
///
/// # Panics
///
/// Panics if the area of `size` does not fit in `int`, as the C++ CHECK does.
fn get_area(size: Size) -> i32 {
    match size.get_area() {
        Some(area) => area,
        None => panic!("the area of the size overflows int"),
    }
}

fn get_max_encode_bitstream_buffer_size(size: Size) -> usize {
    let area = get_area(size);
    if area > K_1440P_SIZE_IN_PIXELS {
        return K_MAX_BITSTREAM_BUFFER_SIZE_IN_BYTES * 4;
    }
    if area > K_1080P_SIZE_IN_PIXELS {
        return K_MAX_BITSTREAM_BUFFER_SIZE_IN_BYTES * 2;
    }
    K_MAX_BITSTREAM_BUFFER_SIZE_IN_BYTES
}

/// The bitrate for each spatial and temporal layer, as the software encoder
/// divides it, for `num_temporal_layers` temporal layers and the bitrates of
/// the spatial layers in `sl_bitrates`.
///
/// # Panics
///
/// Panics if `sl_bitrates` is empty or has more than three entries, or if
/// `num_temporal_layers` is zero or more than three (C++ CHECKs).
pub fn allocate_bitrate_for_default_encoding_with_bitrates(
    sl_bitrates: &[u32],
    num_temporal_layers: usize,
    uses_vbr: bool,
) -> VideoBitrateAllocation {
    assert!(!sl_bitrates.is_empty());
    assert!(sl_bitrates.len() <= K_MAX_SPATIAL_LAYERS);
    // The same bitrate factors as the software encoder.
    // https://source.chromium.org/chromium/chromium/src/+/main:media/video/vpx_video_encoder.cc;l=131;drc=d383d0b3e4f76789a6de2a221c61d3531f4c59da
    const TEMPORAL_LAYERS_BITRATE_SCALE_FACTORS: [[f64; K_MAX_TEMPORAL_LAYERS]; 3] = [
        [1.00, 0.00, 0.00], // For one temporal layer.
        [0.60, 0.40, 0.00], // For two temporal layers.
        [0.50, 0.20, 0.30], // For three temporal layers.
    ];
    assert!(num_temporal_layers > 0);
    assert!(num_temporal_layers <= TEMPORAL_LAYERS_BITRATE_SCALE_FACTORS.len());

    let mode = if uses_vbr {
        Mode::Variable
    } else {
        Mode::Constant
    };
    let mut bitrate_allocation = VideoBitrateAllocation::new(mode);
    for (spatial_id, &bitrate_bps) in sl_bitrates.iter().enumerate() {
        for temporal_id in 0..num_temporal_layers {
            let factor = TEMPORAL_LAYERS_BITRATE_SCALE_FACTORS
                .get(num_temporal_layers - 1)
                .and_then(|row| row.get(temporal_id))
                .copied()
                .unwrap_or(0.0);
            // saturated_cast: NaN gives 0, and values out of range are clamped.
            let bps = (f64::from(bitrate_bps) * factor) as u32;
            let _ = bitrate_allocation.set_bitrate(spatial_id, temporal_id, bps);
        }
    }
    bitrate_allocation
}

/// The size of the bitstream buffer for a frame of `size`, at the given
/// bitrate and frame rate.
///
/// A zero `framerate` is a DCHECK in C++, and the division by it is not
/// defined there. A debug build asserts. A release build returns the largest
/// buffer size.
pub fn get_encode_bitstream_buffer_size(size: Size, bitrate: u32, framerate: u32) -> usize {
    debug_assert!(framerate != 0);
    if framerate == 0 {
        return get_max_encode_bitstream_buffer_size(size);
    }
    let area = get_area(size);
    for data in K_BITSTREAM_BUFFER_SIZE_TABLE.iter() {
        if area <= data.coded_size_area {
            // The buffer size is proportional to (bitrate / framerate), but linear
            // interpolation for smaller ratio is not enough. Therefore we only use
            // linear extrapolation for larger ratio.
            let numerator = 1.0_f32 * ((bitrate / framerate) as f32);
            let denominator = (data.bitrate_in_bps / data.framerate) as f32;
            let ratio = max_cpp(numerator / denominator, 1.0_f32);
            let buffer_size = (f64::from(data.buffer_size_in_bytes) * f64::from(ratio)) as usize;
            return min(buffer_size, get_max_encode_bitstream_buffer_size(size));
        }
    }
    get_max_encode_bitstream_buffer_size(size)
}

/// The buffer size for a frame of `size`, when the bitrate is not known.
pub fn get_encode_bitstream_buffer_size_for_size(size: Size) -> usize {
    get_max_encode_bitstream_buffer_size(size)
}

/// The frame rate fraction of each temporal layer, as an 8 bit value where 0
/// is 0% and 255 is 100%. Each layer's rate refers to the one before it. For
/// example, with 30 fps as the full rate, the first layer is 1/4 (7.5 fps),
/// the second 1/2 (15 fps) and the third the full rate.
///
/// Only one to three layers are valid. C++ treats other values as
/// NOTREACHED with no return value, which is an empty result here.
pub fn get_fps_allocation(num_temporal_layers: usize) -> Vec<u8> {
    debug_assert!(num_temporal_layers < 4);
    const K_FULL_ALLOCATION: u8 = 255;
    match num_temporal_layers {
        // In this case, the number of spatial layers must great than 1.
        1 => vec![K_FULL_ALLOCATION],
        2 => vec![K_FULL_ALLOCATION / 2, K_FULL_ALLOCATION],
        3 => vec![
            K_FULL_ALLOCATION / 4,
            K_FULL_ALLOCATION / 2,
            K_FULL_ALLOCATION,
        ],
        _ => Vec::new(),
    }
}

/// The bitrate allocation for an encoder configuration without an explicit
/// layer allocation.
pub fn allocate_bitrate_for_default_encoding(config: &Config) -> VideoBitrateAllocation {
    if config.bitrate.mode() == Mode::External {
        return VideoBitrateAllocation::new(Mode::External);
    }

    let use_vbr = config.bitrate.mode() == Mode::Variable;
    if config.spatial_layers.is_empty() {
        let mut allocation = allocate_bitrate_for_default_encoding_with_bitrates(
            &[config.bitrate.target_bps()],
            1,
            use_vbr,
        );
        if use_vbr {
            allocation.set_peak_bps(config.bitrate.peak_bps());
        }
        return allocation;
    }

    let num_temporal_layers = config
        .spatial_layers
        .first()
        .map_or(0, |layer| usize::from(layer.num_of_temporal_layers));
    let mut bitrates = Vec::with_capacity(config.spatial_layers.len());
    for spatial_layer in &config.spatial_layers {
        debug_assert_eq!(
            usize::from(spatial_layer.num_of_temporal_layers),
            num_temporal_layers
        );
        bitrates.push(spatial_layer.bitrate_bps);
    }
    let mut allocation = allocate_bitrate_for_default_encoding_with_bitrates(
        &bitrates,
        num_temporal_layers,
        use_vbr,
    );
    if use_vbr {
        allocation.set_peak_bps(config.bitrate.peak_bps());
    }
    allocation
}

/// The default allocation for tests, where higher spatial layers get more
/// bitrate.
///
/// # Panics
///
/// Panics if `num_spatial_layers` is zero or more than three, or if
/// `num_temporal_layers` is out of the range that
/// [`allocate_bitrate_for_default_encoding_with_bitrates`] accepts.
pub fn allocate_default_bitrate_for_testing(
    num_spatial_layers: usize,
    num_temporal_layers: usize,
    bitrate: &Bitrate,
) -> VideoBitrateAllocation {
    // Higher spatial layers (those to the right) get more bitrate.
    const SPATIAL_LAYERS_BITRATE_SCALE_FACTORS: [[f64; K_MAX_SPATIAL_LAYERS]; 3] = [
        [1.00, 0.00, 0.00], // For one spatial layer.
        [0.30, 0.70, 0.00], // For two spatial layers.
        [0.07, 0.23, 0.70], // For three spatial layers.
    ];
    assert!(num_spatial_layers > 0);
    assert!(num_spatial_layers <= SPATIAL_LAYERS_BITRATE_SCALE_FACTORS.len());

    let mut bitrates = vec![0_u32; num_spatial_layers];
    for (sid, slot) in bitrates.iter_mut().enumerate() {
        let bitrate_factor = SPATIAL_LAYERS_BITRATE_SCALE_FACTORS
            .get(num_spatial_layers - 1)
            .and_then(|row| row.get(sid))
            .copied()
            .unwrap_or(0.0);
        *slot = (f64::from(bitrate.target_bps()) * bitrate_factor) as u32;
    }

    let use_vbr = bitrate.mode() == Mode::Variable;
    let mut allocation = allocate_bitrate_for_default_encoding_with_bitrates(
        &bitrates,
        num_temporal_layers,
        use_vbr,
    );
    if use_vbr {
        allocation.set_peak_bps(bitrate.peak_bps());
    }
    allocation
}

/// A single-layer allocation with the bitrate of `bitrate`.
pub fn bitrate_to_bitrate_allocation(bitrate: &Bitrate) -> VideoBitrateAllocation {
    let mut allocation = VideoBitrateAllocation::new(bitrate.mode());
    match bitrate.mode() {
        Mode::Variable => {
            let _ = allocation.set_bitrate(0, 0, bitrate.target_bps());
            allocation.set_peak_bps(bitrate.peak_bps());
        }
        Mode::Constant => {
            let _ = allocation.set_bitrate(0, 0, bitrate.target_bps());
        }
        Mode::External => {}
    }
    allocation
}

/// Records the average encoding time of each group of frames, in
/// milliseconds, to a UMA histogram. A group ends at a key frame, or when the
/// total time would overflow.
pub struct VEAEncodingLatencyMetricsHelper {
    uma_name: String,
    frame_count: u32,
    total_encode_time_ms: i64,
    histograms: Histograms,
}

impl VEAEncodingLatencyMetricsHelper {
    /// `VEAEncodingLatencyMetricsHelper(uma_prefix, codec)`, recording to
    /// `histograms`.
    pub fn new(uma_prefix: &str, codec: VideoCodec, histograms: Histograms) -> Self {
        Self {
            uma_name: format!("{}{}", uma_prefix, get_codec_name_for_uma(codec)),
            frame_count: 0,
            total_encode_time_ms: 0,
            histograms,
        }
    }

    /// Records one frame that took `time_delta` to encode.
    pub fn encode_one_frame(&mut self, is_key_frame: bool, time_delta: TimeDelta) {
        let delta_ms = time_delta.in_millis() as u64;
        // base::CheckAdd of an int64 total and a uint64 delta: the total must
        // not be negative, and the sum must fit in uint64.
        let fits = self.total_encode_time_ms >= 0
            && (self.total_encode_time_ms as u64)
                .checked_add(delta_ms)
                .is_some();
        if !fits {
            // If overflow happens, report the metrics and reset the counters.
            if self.frame_count > 0 {
                self.record_average();
            }
            self.frame_count = 0;
            self.total_encode_time_ms = 0;
        }

        self.frame_count = self.frame_count.wrapping_add(1);
        self.total_encode_time_ms =
            (self.total_encode_time_ms as u64).wrapping_add(delta_ms) as i64;

        if is_key_frame {
            self.record_average();
            self.frame_count = 0;
            self.total_encode_time_ms = 0;
        }
    }

    /// Records the average time per frame, as `UmaHistogramCounts1000` takes
    /// it: an `int`, so the value is narrowed to 32 bits.
    fn record_average(&self) {
        if let Some(average) = self
            .total_encode_time_ms
            .checked_div(i64::from(self.frame_count))
        {
            let sample = average as i32;
            self.histograms.record(&self.uma_name, i64::from(sample));
        }
    }
}

impl Drop for VEAEncodingLatencyMetricsHelper {
    fn drop(&mut self) {
        if self.frame_count == 0 {
            return;
        }
        self.record_average();
    }
}
