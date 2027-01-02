// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cast/encoding/frame_complexity_estimator.{h,cc}`.

use media_base_s4::video_types::is_yuv_planar;
use media_base_s7::video_frame::{Plane, VideoFrame};
use ui_gfx_s1::geometry::size::Size;

/// Percentage of the rows of a frame that are examined.
const FRAME_SAMPLING_PERCENTAGE: i32 = 10;
/// Number of buckets of the pixel difference histogram: -255 to 255.
const QUANTIZATION_HISTOGRAM_SIZE: usize = 511;
/// Entropy values typically peak around 7.5.
const ENTROPY_AT_MAX_COMPLEXITY: f64 = 7.5;

/// `media::cast::FrameComplexityEstimator`.
///
/// Estimates the complexity of frames from the Shannon entropy of the
/// differences between neighbouring pixels (key frames) or between the pixels of
/// two frames (delta frames).
#[derive(Debug, Default)]
pub struct FrameComplexityEstimator {
    /// A cache of a subset of rows of pixels from the last frame examined, for
    /// the Y plane. The entropy of the difference between frames is computed
    /// from it.
    last_frame_pixel_buffer: Vec<u8>,
    last_frame_size: Size,
}

impl FrameComplexityEstimator {
    /// `FrameComplexityEstimator::FrameComplexityEstimator()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FrameComplexityEstimator::Reset`: discards any state related to the
    /// processing of prior frames.
    pub fn reset(&mut self) {
        self.last_frame_pixel_buffer.clear();
    }

    /// `FrameComplexityEstimator::EstimateForKeyFrame` (spatial complexity).
    /// Returns `None` if the frame cannot be examined.
    pub fn estimate_for_key_frame(&mut self, frame: &VideoFrame) -> Option<f64> {
        if !Self::can_examine_frame(frame) {
            return None;
        }
        // If the size of the frame is different from the last frame, allocate a
        // new buffer. The buffer only needs to be a fraction of the size of the
        // entire frame, since the entropy analysis only examines a subset of
        // each frame.
        let size = *frame.visible_rect().size();
        let rows_in_subset = self.get_sample_count_and_setup_buffer(&size);

        // Compute a histogram where each bucket represents the number of times
        // two neighboring pixels were different by a specific amount.
        let mut histogram = [0i32; QUANTIZATION_HISTOGRAM_SIZE];
        self.populate_histogram_for_key_frame(frame, rows_in_subset, &mut histogram);

        // Estimate a complexity value depending on the difference data in the
        // histogram.
        let num_samples = (size.width() - 1) * rows_in_subset;
        Some(to_complexity_ratio(compute_entropy_from_histogram(
            &histogram,
            num_samples,
        )))
    }

    /// `FrameComplexityEstimator::EstimateForDeltaFrame` (temporal and spatial
    /// complexity). Returns `None` if the frame cannot be examined.
    pub fn estimate_for_delta_frame(&mut self, frame: &VideoFrame) -> Option<f64> {
        if !Self::can_examine_frame(frame) {
            return None;
        }
        // If the size of the frame has changed, no difference can be examined.
        // In this case, process this frame as if it were a key frame.
        let size = *frame.visible_rect().size();
        if self.last_frame_size != size || self.last_frame_pixel_buffer.is_empty() {
            return self.estimate_for_key_frame(frame);
        }
        let rows_in_subset = self.get_sample_count_and_setup_buffer(&size);

        // Compute a histogram where each bucket represents the number of times
        // the same pixel in this frame versus the last frame was different by a
        // specific amount.
        let mut histogram = [0i32; QUANTIZATION_HISTOGRAM_SIZE];
        self.populate_histogram_for_delta_frame(frame, rows_in_subset, &mut histogram);

        let num_samples = size.width() * rows_in_subset;
        Some(to_complexity_ratio(compute_entropy_from_histogram(
            &histogram,
            num_samples,
        )))
    }

    /// `FrameComplexityEstimator::GetSampleCountAndSetupBuffer`: prepares the
    /// buffer for the given frame size and returns the number of rows to sample.
    fn get_sample_count_and_setup_buffer(&mut self, size: &Size) -> i32 {
        let rows_in_subset = std::cmp::max(
            1,
            size.height().saturating_mul(FRAME_SAMPLING_PERCENTAGE) / 100,
        );
        if self.last_frame_size != *size || self.last_frame_pixel_buffer.is_empty() {
            let width = usize::try_from(size.width()).unwrap_or(0);
            let rows = usize::try_from(rows_in_subset).unwrap_or(0);
            self.last_frame_pixel_buffer.resize(width * rows, 0);
            self.last_frame_size = *size;
        }
        rows_in_subset
    }

    /// `FrameComplexityEstimator::PopulateHistogramForKeyFrame`: compares
    /// neighbouring pixels within the same frame, and copies the sampled rows
    /// into the buffer for later delta frames.
    fn populate_histogram_for_key_frame(
        &mut self,
        frame: &VideoFrame,
        rows_in_subset: i32,
        histogram: &mut [i32],
    ) {
        let size = *frame.visible_rect().size();
        let width = usize::try_from(size.width()).unwrap_or(0);
        let row_skip = size.height() / rows_in_subset;
        let y_plane = frame.get_visible_plane_data(Plane::Y);
        let stride = frame.stride(Plane::Y);
        let mut y: i32 = 0;
        for i in 0..rows_in_subset {
            let Some(row) = usize::try_from(y)
                .ok()
                .and_then(|y| y.checked_mul(stride))
                .and_then(|start| y_plane.get(start..start.checked_add(width)?))
            else {
                break;
            };
            let Some(&first) = row.first() else {
                break;
            };
            let mut left_hand_pixel_value = i32::from(first);
            for &pixel in row.iter().skip(1) {
                let right_hand_pixel_value = i32::from(pixel);
                let difference = right_hand_pixel_value - left_hand_pixel_value;
                let histogram_index = difference + 255;
                if let Some(bucket) = usize::try_from(histogram_index)
                    .ok()
                    .and_then(|index| histogram.get_mut(index))
                {
                    *bucket += 1;
                }
                // For the next iteration.
                left_hand_pixel_value = right_hand_pixel_value;
            }
            // Copy the row of pixels into the buffer. This will be used when
            // generating histograms for future delta frames.
            let buffer_start = usize::try_from(i).unwrap_or(0) * width;
            if let Some(last_frame_row) = self
                .last_frame_pixel_buffer
                .get_mut(buffer_start..buffer_start + width)
            {
                last_frame_row.copy_from_slice(row);
            }
            y += row_skip;
        }
    }

    /// `FrameComplexityEstimator::PopulateHistogramForDeltaFrame`: compares the
    /// pixels of this frame with the corresponding pixels of the last frame, and
    /// then replaces them in the buffer.
    fn populate_histogram_for_delta_frame(
        &mut self,
        frame: &VideoFrame,
        rows_in_subset: i32,
        histogram: &mut [i32],
    ) {
        let size = *frame.visible_rect().size();
        let width = usize::try_from(size.width()).unwrap_or(0);
        let row_skip = size.height() / rows_in_subset;
        let y_plane = frame.get_visible_plane_data(Plane::Y);
        let stride = frame.stride(Plane::Y);
        let mut y: i32 = 0;
        for i in 0..rows_in_subset {
            let Some(row) = usize::try_from(y)
                .ok()
                .and_then(|y| y.checked_mul(stride))
                .and_then(|start| y_plane.get(start..start.checked_add(width)?))
            else {
                break;
            };
            let buffer_start = usize::try_from(i).unwrap_or(0) * width;
            let Some(last_frame_row) = self
                .last_frame_pixel_buffer
                .get_mut(buffer_start..buffer_start + width)
            else {
                break;
            };
            for (last, &pixel) in last_frame_row.iter_mut().zip(row.iter()) {
                let difference = i32::from(pixel) - i32::from(*last);
                let histogram_index = difference + 255;
                if let Some(bucket) = usize::try_from(histogram_index)
                    .ok()
                    .and_then(|index| histogram.get_mut(index))
                {
                    *bucket += 1;
                }
                // Copy the pixel into the buffer for future delta frames.
                *last = pixel;
            }
            y += row_skip;
        }
    }

    /// `FrameComplexityEstimator::CanExamineFrame`: true if the frame is in a
    /// planar YUV format and is not empty.
    fn can_examine_frame(frame: &VideoFrame) -> bool {
        debug_assert_eq!(
            8,
            VideoFrame::plane_horizontal_bits_per_pixel(frame.format(), Plane::Y)
        );
        is_yuv_planar(frame.format()) && !frame.visible_rect().is_empty()
    }
}

/// `FrameComplexityEstimator::ComputeEntropyFromHistogram`: a value in the range
/// [0, log2(num_buckets)], the Shannon entropy of the values in `histogram`.
fn compute_entropy_from_histogram(histogram: &[i32], num_samples: i32) -> f64 {
    debug_assert!(0 < num_samples);
    let mut entropy = 0.0;
    for &value in histogram {
        let probability = f64::from(value) / f64::from(num_samples);
        if probability > 0.0 {
            entropy -= probability * probability.log2();
        }
    }
    entropy
}

/// `FrameComplexityEstimator::ToComplexityRatio`: maps the Shannon entropy to a
/// normalized [0.0, 1.0] complexity ratio.
fn to_complexity_ratio(shannon_entropy: f64) -> f64 {
    debug_assert!(shannon_entropy >= 0.0);
    // This math is based on an analysis of data produced by running a wide
    // range of mirroring content in a Cast streaming session on a Chromebook
    // Pixel (2013 edition). A linear mapping of the entropy seems to produce
    // reasonable estimates.
    let complexity = shannon_entropy / ENTROPY_AT_MAX_COMPLEXITY;
    // `std::min<double>(1.0, complexity)`.
    if complexity < 1.0 {
        complexity
    } else {
        1.0
    }
}
