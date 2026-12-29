// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_bitrate_allocation.h` and `.cc`.
//!
//! A `VideoBitrateAllocation` holds the bitrate of each spatial and temporal
//! layer of a video encoder, and the rate control mode. The sum of the layers
//! is kept in a cached `Bitrate`.

use media_base_s4::bitrate::{Bitrate, Mode};
use std::fmt::Write as _;

/// `VideoBitrateAllocation::kMaxSpatialLayers`.
pub const MAX_SPATIAL_LAYERS: usize = 5;

/// `VideoBitrateAllocation::kMaxTemporalLayers`.
pub const MAX_TEMPORAL_LAYERS: usize = 4;

/// The C++ `VideoBitrateAllocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoBitrateAllocation {
    // A bitrate representing a cached sum of the elements of `bitrates`, for
    // performance.
    sum_bitrate: Bitrate,
    bitrates: [[u32; MAX_TEMPORAL_LAYERS]; MAX_SPATIAL_LAYERS],
}

/// `MakeReplacementBitrate` of the C++ `.cc`: a bitrate with the mode of `old`,
/// and the given target and peak.
fn make_replacement_bitrate(old: Bitrate, target_bps: u32, peak_bps: u32) -> Bitrate {
    match old.mode() {
        Mode::Constant => Bitrate::constant_bitrate(target_bps),
        Mode::Variable => Bitrate::variable_bitrate(target_bps, peak_bps),
        Mode::External => Bitrate::external_rate_control(),
    }
}

impl Default for VideoBitrateAllocation {
    /// The C++ default argument `Bitrate::Mode::kConstant`.
    fn default() -> Self {
        Self::new(Mode::Constant)
    }
}

impl VideoBitrateAllocation {
    /// The C++ constructor, with the rate control `mode`.
    pub fn new(mode: Mode) -> Self {
        let sum_bitrate = match mode {
            Mode::Constant => Bitrate::constant_bitrate(0),
            // For variable bitrates, the peak must not be zero, as `Bitrate`
            // enforces.
            Mode::Variable => Bitrate::variable_bitrate(0, 1),
            Mode::External => Bitrate::external_rate_control(),
        };
        Self {
            sum_bitrate,
            bitrates: [[0; MAX_TEMPORAL_LAYERS]; MAX_SPATIAL_LAYERS],
        }
    }

    /// `VideoBitrateAllocation::SetPeakBps`: true if the peak can be set to
    /// `peak_bps`. The peak must be greater than the sum of the layers, and the
    /// mode must be variable.
    pub fn set_peak_bps(&mut self, peak_bps: u32) -> bool {
        if self.sum_bitrate.mode() != Mode::Variable {
            return false;
        }

        if peak_bps == 0 {
            return false;
        }

        if self.sum_bitrate.target_bps() > peak_bps {
            return false;
        }

        let old = self.sum_bitrate;
        self.sum_bitrate = make_replacement_bitrate(old, old.target_bps(), peak_bps);
        true
    }

    /// `VideoBitrateAllocation::SetBitrate`: sets the bitrate of one layer.
    /// Returns false, and keeps the old value, if the sum of the layers would
    /// overflow `u32`.
    ///
    /// # Panics
    ///
    /// Panics if `spatial_index` or `temporal_index` is out of range (C++
    /// `CHECK`s). The C++ overloads for signed and 64-bit values are not
    /// ported: the caller converts the value to `u32` first.
    pub fn set_bitrate(
        &mut self,
        spatial_index: usize,
        temporal_index: usize,
        bitrate_bps: u32,
    ) -> bool {
        assert!(
            spatial_index < MAX_SPATIAL_LAYERS,
            "spatial_index out of range"
        );
        assert!(
            temporal_index < MAX_TEMPORAL_LAYERS,
            "temporal_index out of range"
        );

        let old_bitrate_bps = self.bitrates[spatial_index][temporal_index];
        let checked_sum = self
            .sum_bitrate
            .target_bps()
            .checked_sub(old_bitrate_bps)
            .and_then(|sum| sum.checked_add(bitrate_bps));
        // Would cause an overflow of the sum.
        let Some(new_sum_bps) = checked_sum else {
            return false;
        };

        let new_peak_bps = self.sum_bitrate.peak_bps().max(new_sum_bps);
        self.sum_bitrate = make_replacement_bitrate(self.sum_bitrate, new_sum_bps, new_peak_bps);
        self.bitrates[spatial_index][temporal_index] = bitrate_bps;
        true
    }

    /// `VideoBitrateAllocation::GetBitrateBps`: the bitrate of one layer, or 0
    /// if it is not set.
    ///
    /// # Panics
    ///
    /// Panics if `spatial_index` or `temporal_index` is out of range (C++
    /// `CHECK`s).
    pub fn get_bitrate_bps(&self, spatial_index: usize, temporal_index: usize) -> u32 {
        assert!(
            spatial_index < MAX_SPATIAL_LAYERS,
            "spatial_index out of range"
        );
        assert!(
            temporal_index < MAX_TEMPORAL_LAYERS,
            "temporal_index out of range"
        );
        self.bitrates[spatial_index][temporal_index]
    }

    /// `VideoBitrateAllocation::GetSumBps`: the sum of all bitrates.
    pub fn get_sum_bps(&self) -> u32 {
        self.sum_bitrate.target_bps()
    }

    /// `VideoBitrateAllocation::GetPeakBps`: the peak bitrate.
    pub fn get_peak_bps(&self) -> u32 {
        self.sum_bitrate.peak_bps()
    }

    /// `VideoBitrateAllocation::GetSumBitrate`: a non-layered allocation. Its
    /// target equals the sum of the layers.
    pub fn get_sum_bitrate(&self) -> Bitrate {
        self.sum_bitrate
    }

    /// `VideoBitrateAllocation::GetMode`: the encoding rate control mode.
    pub fn get_mode(&self) -> Mode {
        self.sum_bitrate.mode()
    }

    /// `VideoBitrateAllocation::ToString`.
    pub fn to_string_form(&self) -> String {
        let mut num_active_spatial_layers = 0usize;
        let mut num_temporal_layers = [0usize; MAX_SPATIAL_LAYERS];
        for (sid, layers) in self.bitrates.iter().enumerate() {
            for (tid, bitrate) in layers.iter().enumerate() {
                if *bitrate > 0 {
                    if let Some(count) = num_temporal_layers.get_mut(sid) {
                        *count = tid + 1;
                    }
                }
            }
            if num_temporal_layers.get(sid).copied().unwrap_or(0) > 0 {
                num_active_spatial_layers += 1;
            }
        }

        if num_active_spatial_layers == 0 {
            // A VideoBitrateAllocation containing no positive value is used to
            // pause an encoder in WebRTC.
            return "Empty VideoBitrateAllocation".to_owned();
        }

        let mut ss = String::new();
        // Writing to a String does not fail.
        let _ = write!(ss, "active spatial layers: {num_active_spatial_layers}");
        ss.push_str(", {");

        let mut first_sid = true;
        for (sid, layers) in self.bitrates.iter().enumerate() {
            let count = num_temporal_layers.get(sid).copied().unwrap_or(0);
            if count == 0 {
                continue;
            }
            if !first_sid {
                ss.push_str(", ");
            }
            first_sid = false;
            let _ = write!(ss, "SL#{sid}: {{");
            for (tid, bitrate) in layers.iter().enumerate().take(count) {
                if tid > 0 {
                    ss.push_str(", ");
                }
                let _ = write!(ss, "{bitrate}");
            }
            ss.push('}');
        }
        ss.push_str("}, mode ");
        match self.sum_bitrate.mode() {
            Mode::Constant => {
                ss.push_str("CBR");
            }
            Mode::Variable => {
                let _ = write!(ss, "VBR with peak bps {}", self.sum_bitrate.peak_bps());
            }
            Mode::External => {
                ss.push_str("External rate control");
            }
        }
        ss
    }
}

#[cfg(test)]
#[path = "video_bitrate_allocation_tests.rs"]
mod tests;
