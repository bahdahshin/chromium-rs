// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/abr_algorithm.{h,cc}`.

/// `media::hls::ABRAlgorithm`: estimates the network speed for the choice of
/// the variant of an HLS playlist.
pub trait AbrAlgorithm {
    /// `UpdateNetworkSpeed`: adds a measurement of `network_bps` bits per second.
    fn update_network_speed(&mut self, network_bps: u64);
    /// `GetABRSpeed`: the speed to choose a variant for, in bits per second.
    fn get_abr_speed(&self) -> u64;
}

/// `media::hls::EwmaAbrAlgorithm`: two exponentially weighted moving averages.
/// The speed is the smaller of the two.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EwmaAbrAlgorithm {
    /// `weighted_old_`.
    weighted_old: u64,
    /// `weighted_new_`.
    weighted_new: u64,
}

impl EwmaAbrAlgorithm {
    /// `EwmaAbrAlgorithm()`.
    pub fn new() -> Self {
        Self::default()
    }
}

impl AbrAlgorithm for EwmaAbrAlgorithm {
    fn update_network_speed(&mut self, network_bps: u64) {
        // The C++ mixes `uint64_t` with `double`, and converts the result back.
        self.weighted_old = (self.weighted_old as f64 * 0.8 + network_bps as f64 * 0.2) as u64;
        self.weighted_new = (self.weighted_new as f64 * 0.2 + network_bps as f64 * 0.8) as u64;
    }

    fn get_abr_speed(&self) -> u64 {
        self.weighted_new.min(self.weighted_old)
    }
}

/// `media::hls::FixedAbrAlgorithm`: always gives the same speed, unless it is
/// updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedAbrAlgorithm {
    /// `fixed_bps_`.
    fixed_bps: u64,
}

impl FixedAbrAlgorithm {
    /// `FixedAbrAlgorithm(uint64_t network_bps)`.
    pub fn new(network_bps: u64) -> Self {
        Self {
            fixed_bps: network_bps,
        }
    }
}

impl AbrAlgorithm for FixedAbrAlgorithm {
    fn update_network_speed(&mut self, network_bps: u64) {
        self.fixed_bps = network_bps;
    }

    fn get_abr_speed(&self) -> u64 {
        self.fixed_bps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ewma_update_speed() {
        let mut abr = EwmaAbrAlgorithm::new();
        abr.update_network_speed(1000);
        assert_eq!(abr.get_abr_speed(), 200);
        abr.update_network_speed(2000);
        assert_eq!(abr.get_abr_speed(), 560);
        abr.update_network_speed(1000);
        assert_eq!(abr.get_abr_speed(), 648);
    }

    #[test]
    fn fixed_speed_changes_only_when_updated() {
        let mut abr = FixedAbrAlgorithm::new(5000);
        assert_eq!(abr.get_abr_speed(), 5000);
        abr.update_network_speed(1234);
        assert_eq!(abr.get_abr_speed(), 1234);
    }
}
