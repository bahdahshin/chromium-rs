// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `RandomSelector`: picks strings according to weights. Port of
//! `chrome/browser/metrics/perf/random_selector.{h,cc}`.

use chromium_base::token::Random;
use std::fmt;

/// `RandomSelector::WeightAndValue`.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightAndValue {
    /// Probability weight for selecting this value.
    pub weight: f64,
    /// Value to be returned by `select`, if selected.
    pub value: String,
}

impl WeightAndValue {
    /// `WeightAndValue(double weight, const std::string& value)`.
    pub fn new(weight: f64, value: &str) -> Self {
        Self {
            weight,
            value: value.to_owned(),
        }
    }
}

/// `operator<<` of `WeightAndValue`: `{weight, "value"}`. Used for messages.
impl fmt::Display for WeightAndValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}, \"{}\"}}", self.weight, self.value)
    }
}

/// Picks values with the probabilities set by `set_odds`.
#[derive(Clone, Debug, Default)]
pub struct RandomSelector {
    /// A dictionary representing the strings to choose from and associated odds.
    odds: Vec<WeightAndValue>,
    /// Sum of the probability weights.
    sum_of_weights: f64,
}

impl RandomSelector {
    /// `RandomSelector::RandomSelector()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the probabilities. Returns false and keeps the old values if `odds`
    /// contains an invalid weight (<= 0.0) or is empty.
    pub fn set_odds(&mut self, odds: &[WeightAndValue]) -> bool {
        let sum = Self::sum_weights(odds);
        if sum <= 0.0 {
            return false;
        }
        self.odds = odds.to_vec();
        self.sum_of_weights = sum;
        true
    }

    /// Randomly selects one of the values. `None` only if no odds were set.
    pub fn select(&self, random: &dyn Random) -> Option<&str> {
        self.select_with(&mut |max| max * random.double())
    }

    /// `Select()` with the number generator given as `rand_up_to`, which
    /// returns a number from 0.0 up to `max` (`RandDoubleUpTo`).
    pub fn select_with(&self, rand_up_to: &mut dyn FnMut(f64) -> f64) -> Option<&str> {
        if self.sum_of_weights <= 0.0 {
            return None;
        }
        // Get a random double between 0 and the sum.
        let random = rand_up_to(self.sum_of_weights);
        // Figure out what it belongs to.
        self.get_value_for(random)
    }

    /// Returns the number of string entries.
    pub fn num_values(&self) -> usize {
        self.odds.len()
    }

    /// The odds that were set.
    pub fn odds(&self) -> &[WeightAndValue] {
        &self.odds
    }

    /// Sum of the `weight` fields. Returns -1.0 if `odds` contains any weight
    /// <= 0.0.
    pub fn sum_weights(odds: &[WeightAndValue]) -> f64 {
        let mut sum = 0.0;
        for odd in odds {
            if odd.weight <= 0.0 {
                return -1.0;
            }
            sum += odd.weight;
        }
        sum
    }

    /// Returns the value for `random`, which is between zero and the sum of
    /// the weights. `None` if `random` is not below the sum.
    fn get_value_for(&self, random: f64) -> Option<&str> {
        let mut current = 0.0;
        for odd in &self.odds {
            current += odd.weight;
            if random < current {
                return Some(&odd.value);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::Random;
    use std::cell::Cell;
    use std::collections::BTreeMap;

    /// A generator that repeats with `period` calls: the numbers are
    /// increasing steps from 0.0 up to `max`, as in `RandomSelectorWithCustomRNG`.
    struct CustomRng {
        period: u32,
        current_index: Cell<u32>,
    }

    impl CustomRng {
        fn rand_up_to(&self, max: f64) -> f64 {
            let index = (self.current_index.get() + 1) % self.period;
            self.current_index.set(index);
            max * f64::from(index) / f64::from(self.period)
        }
    }

    /// Uses a generator that returns fixed numbers, for `Random::double`.
    struct NeverRandom;

    impl Random for NeverRandom {
        fn next_u64(&self) -> u64 {
            0
        }
    }

    fn generate_results(
        iterations: usize,
        selector: &RandomSelector,
        rng: &CustomRng,
        results: &mut BTreeMap<String, usize>,
    ) {
        for _ in 0..iterations {
            let next = selector
                .select_with(&mut |max| rng.rand_up_to(max))
                .expect("odds were set");
            *results.entry(next.to_owned()).or_insert(0) += 1;
        }
    }

    /// Checks the results are within 1% of the odds.
    fn check_results_against_odds(odds: &[WeightAndValue], results: &BTreeMap<String, usize>) {
        const EPSILON: f64 = 0.01;
        assert_eq!(odds.len(), results.len());
        let odds_sum = RandomSelector::sum_weights(odds);
        let results_sum: usize = results.values().sum();
        for odd in odds {
            let count = results.get(&odd.value).copied();
            assert!(count.is_some(), "missing {}", odd.value);
            let results_ratio = count.unwrap_or(0) as f64 / results_sum as f64;
            let odds_ratio = odd.weight / odds_sum;
            let abs_diff = (results_ratio - odds_ratio).abs();
            assert!(abs_diff < EPSILON);
        }
    }

    #[test]
    fn simple_accessors() {
        let odds = vec![
            WeightAndValue::new(1.0, "a 1"),
            WeightAndValue::new(3.0, "b --help"),
            WeightAndValue::new(107.0, "c bar"),
        ];
        assert_eq!(111.0, RandomSelector::sum_weights(&odds));
        let mut random_selector = RandomSelector::new();
        assert!(random_selector.set_odds(&odds));
        assert_eq!(3, random_selector.num_values());
        assert_eq!(odds.as_slice(), random_selector.odds());
    }

    /// Ensure RandomSelector is able to generate results from given odds.
    #[test]
    fn generate_test() {
        const LARGE_NUMBER: u32 = 2000;
        let odds = vec![
            WeightAndValue::new(1.0, "a 1"),
            WeightAndValue::new(2.0, "b --help"),
            WeightAndValue::new(3.0, "c bar"),
        ];
        let mut random_selector = RandomSelector::new();
        assert!(random_selector.set_odds(&odds));
        let rng = CustomRng {
            period: LARGE_NUMBER,
            current_index: Cell::new(0),
        };
        let mut results = BTreeMap::new();
        generate_results(LARGE_NUMBER as usize, &random_selector, &rng, &mut results);
        check_results_against_odds(&odds, &results);
    }

    #[test]
    fn select_uses_the_generator() {
        let odds = vec![
            WeightAndValue::new(1.0, "a 1"),
            WeightAndValue::new(2.0, "b --help"),
        ];
        let mut random_selector = RandomSelector::new();
        assert!(random_selector.set_odds(&odds));
        assert_eq!(Some("a 1"), random_selector.select(&NeverRandom));
        assert_eq!(None, RandomSelector::new().select(&NeverRandom));
    }

    #[test]
    fn invalid_weights() {
        let good_odds = vec![
            WeightAndValue::new(1.0, "a 1"),
            WeightAndValue::new(2.0, "b --help"),
            WeightAndValue::new(3.0, "c bar"),
        ];
        let mut random_selector = RandomSelector::new();
        assert!(random_selector.set_odds(&good_odds));
        assert_eq!(good_odds.as_slice(), random_selector.odds());

        let mut bad_odds = vec![
            WeightAndValue::new(1.0, "a 1"),
            WeightAndValue::new(2.0, "b --help"),
            WeightAndValue::new(-3.5, "c bar"),
        ];
        assert!(!random_selector.set_odds(&bad_odds));
        assert_eq!(good_odds.as_slice(), random_selector.odds());

        bad_odds[2].weight = 0.0;
        assert!(!random_selector.set_odds(&bad_odds));
        assert_eq!(good_odds.as_slice(), random_selector.odds());
    }

    #[test]
    fn empty_weights() {
        let good_odds = vec![
            WeightAndValue::new(1.0, "a 1"),
            WeightAndValue::new(2.0, "b --help"),
            WeightAndValue::new(3.0, "c bar"),
        ];
        let mut random_selector = RandomSelector::new();
        assert!(random_selector.set_odds(&good_odds));
        assert_eq!(good_odds.as_slice(), random_selector.odds());

        let empty_odds: Vec<WeightAndValue> = Vec::new();
        assert!(!random_selector.set_odds(&empty_odds));
        assert_eq!(good_odds.as_slice(), random_selector.odds());
    }

    #[test]
    fn display_matches_the_stream_format() {
        assert_eq!("{1, \"a 1\"}", WeightAndValue::new(1.0, "a 1").to_string());
    }
}
