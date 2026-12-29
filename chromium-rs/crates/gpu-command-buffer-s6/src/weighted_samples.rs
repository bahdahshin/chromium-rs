// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A weighted average of samples, where older samples count less. Ports
//! `remoting/base/weighted_samples.{h,cc}`.

/// Aggregates the samples and gives each of them a weight based on its age. This
/// class can help to smooth the input data.
#[derive(Clone, Debug)]
pub struct WeightedSamples {
    weight_factor: f64,
    weighted_sum: f64,
    weight: f64,
}

impl WeightedSamples {
    pub fn new(weight_factor: f64) -> Self {
        Self {
            weight_factor,
            weighted_sum: 0.0,
            weight: 0.0,
        }
    }

    /// Records `value`. The older samples are multiplied by the weight factor
    /// first.
    pub fn record(&mut self, value: f64) {
        self.weighted_sum *= self.weight_factor;
        self.weighted_sum += value;
        self.weight *= self.weight_factor;
        self.weight += 1.0;
    }

    /// The weighted average of the recorded samples, or 0 when there are none.
    pub fn weighted_average(&self) -> f64 {
        if self.weight == 0.0 {
            return 0.0;
        }
        self.weighted_sum / self.weight
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_weighted_average() {
        const WEIGHT_FACTOR: f64 = 0.9;
        let expected: [f64; 4] = [
            1.0,
            1.5263157894736843,
            2.070_110_701_107_011,
            2.6312881651642916,
        ];
        let mut samples = WeightedSamples::new(WEIGHT_FACTOR);
        for (i, expected_average) in expected.iter().enumerate() {
            samples.record((i + 1) as f64);
            assert_eq!(samples.weighted_average(), *expected_average);
        }
    }

    #[test]
    fn calculate_weighted_average_same_values() {
        let mut samples = WeightedSamples::new(0.9);
        for _ in 0..100 {
            samples.record(100.0);
        }
        assert_eq!(samples.weighted_average(), 100.0);
    }

    #[test]
    fn return_zero_if_no_records() {
        let samples = WeightedSamples::new(0.9);
        assert_eq!(samples.weighted_average(), 0.0);
    }
}
