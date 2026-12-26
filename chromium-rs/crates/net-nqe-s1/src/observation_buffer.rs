// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the inline members of `net/nqe/observation_buffer.h`.
//!
//! The class `ObservationBuffer` has its other methods in
//! `net/nqe/observation_buffer.cc`, which no crate has. The fields are kept so
//! that those methods can read them.

use std::collections::VecDeque;

use chromium_base::time::Clock;

use crate::network_quality_estimator_params::NetworkQualityEstimatorParams;
use crate::network_quality_observation::Observation;

/// `DeletedObservationSources`: for each observation source, whether its
/// observations are removed.
pub type DeletedObservationSources =
    [bool; crate::network_quality_observation_source::NETWORK_QUALITY_OBSERVATION_SOURCE_MAX];

/// `ObservationBuffer`: stores observations sorted by time, with the oldest
/// first.
pub struct ObservationBuffer<'a> {
    /// The parameters of the estimator. Read by the methods that are not ported.
    _params: &'a NetworkQualityEstimatorParams,
    /// Holds observations sorted by time, with the oldest at the front.
    observations: VecDeque<Observation>,
    /// The factor by which the weight of an observation reduces every second.
    _weight_multiplier_per_second: f64,
    /// The factor by which the weight of an observation reduces for every unit
    /// difference in the signal strength.
    _weight_multiplier_per_signal_level: f64,
    /// The clock that the buffer uses. Read by the methods that are not ported.
    _tick_clock: &'a dyn Clock,
}

impl<'a> ObservationBuffer<'a> {
    /// `Size`: returns the number of observations in this buffer.
    pub fn size(&self) -> usize {
        self.observations.len()
    }

    /// `Clear`: removes all observations from this buffer.
    pub fn clear(&mut self) {
        self.observations.clear();
    }

    /// `SetTickClockForTesting`: sets the clock that the buffer uses.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: &'a dyn Clock) {
        self._tick_clock = tick_clock;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network_quality_observation_source::NetworkQualityObservationSource;
    use chromium_base::time::{TestClock, TimeTicks};

    #[test]
    fn size_and_clear_follow_the_observations() {
        let params = NetworkQualityEstimatorParams::for_testing_without_defaults();
        let clock = TestClock::default();
        let mut buffer = ObservationBuffer {
            _params: &params,
            observations: VecDeque::new(),
            _weight_multiplier_per_second: 0.5,
            _weight_multiplier_per_signal_level: 0.5,
            _tick_clock: &clock,
        };
        assert_eq!(buffer.size(), 0);
        let timestamp = TimeTicks::default() + chromium_base::time::TimeDelta::from_secs(1);
        buffer.observations.push_back(Observation::new(
            5,
            timestamp,
            i32::MIN,
            NetworkQualityObservationSource::Http,
        ));
        assert_eq!(buffer.size(), 1);
        buffer.clear();
        assert_eq!(buffer.size(), 0);
    }
}
