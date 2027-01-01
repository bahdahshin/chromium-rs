// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/performance_manager/policies/background_tab_loading_policy_helpers.{h,cc}`.

/// Computes the number of tabs that can load at the same time.
///
/// `upper_bound` of 0 means that there is no upper bound, and `cores_per_load`
/// of 0 means that no per-core limit is applied. The result is never less than
/// `lower_bound`.
///
/// # Panics
///
/// Panics if `upper_bound` is not 0 and is less than `lower_bound`, or if
/// `num_cores` is 0.
pub fn calculate_max_simultaneous_tab_loads(
    lower_bound: usize,
    upper_bound: usize,
    cores_per_load: usize,
    num_cores: usize,
) -> usize {
    assert!(upper_bound == 0 || lower_bound <= upper_bound);
    assert!(num_cores > 0);

    // With `cores_per_load` of 0 there is no per-core limit.
    let mut loads = num_cores.checked_div(cores_per_load).unwrap_or(usize::MAX);
    // If `upper_bound` isn't zero then apply the maximum that it implies.
    if upper_bound != 0 {
        loads = loads.min(upper_bound);
    }
    loads.max(lower_bound)
}

/// Calculates a score for the "age" of the tab. This is a value between 0
/// (inclusive) and 1 (exclusive), where higher values are attributed to newer
/// tabs.
///
/// # Panics
///
/// Panics if `last_visibility_change_seconds` is NaN.
pub fn calculate_age_score(last_visibility_change_seconds: f64) -> f32 {
    // Cap absolute values less than 1 so that the inverse will be between -1
    // and 1.
    let mut score = last_visibility_change_seconds;
    if score.abs() < 1.0 {
        score = if score > 0.0 { 1.0 } else { -1.0 };
    }
    assert!(1.0 <= score.abs());

    // Invert the score (1 / score).
    // Really old (infinity) maps to 0 (lowest priority).
    // Really young positive age (1) maps to 1 (moderate priority).
    // A little in the future (-1) maps to -1 (moderate priority).
    // Really far in the future (-infinity) maps to 0 (highest priority).
    // Shifting negative scores from [-1, 0] to [1, 2] keeps the scores
    // increasing with priority.
    score = if score < 0.0 {
        2.0 + 1.0 / score
    } else {
        1.0 / score
    };
    assert!(0.0 <= score);
    assert!(2.0 >= score);

    // Rescale the age score to the range [0, 1] so that it can be added to the
    // category scores already calculated. Divide by 2 + epsilon so that no
    // score will end up rounding up to 1.0, but instead be capped at 0.999.
    score /= 2.002;
    assert!(0.0 <= score);
    assert!(1.0 > score);
    score as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_max_simultaneous_tab_loads_cases() {
        // The lower bound is enforced.
        assert_eq!(10, calculate_max_simultaneous_tab_loads(10, 20, 1, 1));
        // The upper bound is enforced.
        assert_eq!(20, calculate_max_simultaneous_tab_loads(10, 20, 1, 30));
        // The per-core calculation is correct.
        assert_eq!(15, calculate_max_simultaneous_tab_loads(10, 20, 1, 15));
        assert_eq!(15, calculate_max_simultaneous_tab_loads(10, 20, 2, 30));
        // If no per-core is specified then upper_bound is returned.
        assert_eq!(5, calculate_max_simultaneous_tab_loads(1, 5, 0, 10));
        // If no per-core and no upper_bound is applied, then the maximum is
        // returned.
        assert_eq!(usize::MAX, calculate_max_simultaneous_tab_loads(3, 0, 0, 4));
    }

    #[test]
    #[should_panic]
    fn calculate_max_simultaneous_tab_loads_rejects_zero_cores() {
        calculate_max_simultaneous_tab_loads(1, 2, 1, 0);
    }

    #[test]
    #[should_panic]
    fn calculate_max_simultaneous_tab_loads_rejects_inverted_bounds() {
        calculate_max_simultaneous_tab_loads(3, 2, 1, 4);
    }

    /// A linear congruential generator, so that the random ages repeat.
    struct Lcg(u64);

    impl Lcg {
        /// An integer in `[min, max]`, as `base::RandIntInclusive`.
        fn int_inclusive(&mut self, min: i64, max: i64) -> i64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let range = (max - min + 1) as u64;
            min + ((self.0 >> 33) % range) as i64
        }
    }

    #[test]
    fn calculate_age_score_known_values() {
        // A score of 1 second gives 1 / 2.002.
        assert_eq!((1.0f64 / 2.002) as f32, calculate_age_score(1.0));
        // A score of -1 second gives 1 / 2.002, as -1 maps to 1.
        assert_eq!((1.0f64 / 2.002) as f32, calculate_age_score(-1.0));
        // Sub-second ages count as one second.
        assert_eq!(calculate_age_score(1.0), calculate_age_score(0.001));
        assert_eq!(calculate_age_score(-1.0), calculate_age_score(-0.5));
    }

    #[test]
    fn calculate_age_score_is_decreasing_in_age() {
        // Ages in seconds, from the edge cases and a logarithmic selection.
        let mut ages: Vec<f64> = vec![
            -1.001,
            -1.0,
            -0.999,
            -0.5,
            0.0,
            0.5,
            0.999,
            1.0,
            1.001,
            -1_000_000.0,
            -100_000.0,
            -10_000.0,
            -1_000.0,
            -100.0,
            -10.0,
            10.0,
            100.0,
            1_000.0,
            10_000.0,
            100_000.0,
            1_000_000.0,
            10_000_000.0,
        ];
        // Random ages within a month in either direction.
        let month_in_seconds: i64 = 60 * 60 * 24 * 31;
        let mut random = Lcg(1);
        while ages.len() < 1000 {
            ages.push(random.int_inclusive(-month_in_seconds, month_in_seconds) as f64);
        }

        // Sort by increasing age. The scores must then not increase: a newer
        // tab (a larger age value) never gets a higher score.
        ages.sort_by(|a, b| a.total_cmp(b));
        let scores: Vec<f32> = ages.iter().map(|&age| calculate_age_score(age)).collect();
        assert!(scores.windows(2).all(|pair| pair[0] >= pair[1]));
        assert!(scores.iter().all(|&score| (0.0..1.0).contains(&score)));
    }
}
