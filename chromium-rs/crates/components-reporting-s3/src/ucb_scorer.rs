// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_cueing/ucb_scorer.h` and `ucb_scorer.cc`.

/// `std::max(a, b)`: returns `a` unless `a < b`. Unlike `f64::max`, a NaN is
/// passed on the same way as in C++.
fn cpp_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min(a, b)`: returns `a` unless `b < a`.
fn cpp_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// `contextual_cueing::TargetStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TargetStats {
    pub impressions: i32,
    pub clicks: i32,
    pub dismissals: i32,
}

/// `contextual_cueing::UCBHyperparameters`, with the default values of the C++
/// struct.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UCBHyperparameters {
    /// Exploration weight.
    pub c: f64,
    /// Penalty factor for dismissals.
    pub alpha: f64,
    /// Click prior (Laplace smoothing).
    pub beta: f64,
    /// Impression prior (Laplace smoothing).
    pub gamma: f64,
    /// Cap for n_total to limit explore bonus.
    pub max_explore_impressions: i32,
}

impl Default for UCBHyperparameters {
    fn default() -> Self {
        Self {
            c: 1.414,
            alpha: 1.0,
            beta: 0.5,
            gamma: 1.0,
            max_explore_impressions: 50,
        }
    }
}

/// `contextual_cueing::CalculateUCBScore`. Invalid parameters and statistics
/// are clamped, as in the C++, so that the result is never NaN for finite
/// inputs.
pub fn calculate_ucb_score(
    stats: &TargetStats,
    total_impressions: i32,
    params: &UCBHyperparameters,
) -> f64 {
    // Enforce safe gamma to prevent division by zero in release builds.
    let safe_gamma = cpp_max(params.gamma, 0.00001);

    // Guardrails: ensure parameters are non-negative and mathematically valid.
    let c = cpp_max(0.0, params.c);
    let alpha = cpp_max(0.0, params.alpha);
    let beta = cpp_max(0.0, params.beta);
    let max_explore_impressions = params.max_explore_impressions.max(0);

    // Validate stats are within expected bounds.
    let mut impressions = cpp_max(0.0, f64::from(stats.impressions));
    let clicks = cpp_max(0.0, f64::from(stats.clicks));
    let dismissals = cpp_max(0.0, f64::from(stats.dismissals));
    let mut n_total = cpp_max(0.0, f64::from(total_impressions));

    // Enforce mathematical consistency gracefully without crashing.
    impressions = cpp_max(impressions, clicks + dismissals);
    n_total = cpp_max(n_total, impressions);

    // Exploit component: adjusted engagement rate with Laplace smoothing.
    let exploit = (clicks - alpha * dismissals + beta) / (impressions + safe_gamma);

    // Explore component: uncertainty bonus. Clamped to limit maximum explore
    // bonus and prevent newly launched features from hijacking UI. Logarithm
    // input is clamped to 1.0 or greater to prevent NaN when total_impressions
    // + safe_gamma is less than 1.0.
    let n_total_clamped = cpp_min(n_total, f64::from(max_explore_impressions));
    let explore =
        c * (cpp_max(n_total_clamped + safe_gamma, 1.0).ln() / (impressions + safe_gamma)).sqrt();

    exploit + explore
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_params() -> UCBHyperparameters {
        UCBHyperparameters {
            c: 2.0_f64.sqrt(),
            alpha: 1.0,
            beta: 0.5,
            gamma: 1.0,
            max_explore_impressions: 50,
        }
    }

    // Tests that Laplace smoothing prevents divide-by-zero and initializes score.
    #[test]
    fn cold_start_zero_impressions() {
        let stats = TargetStats::default();
        let score = calculate_ucb_score(&stats, 0, &default_params());
        // Expected exploit: (0 - 0 + 0.5) / (0 + 1.0) = 0.5
        // Expected explore: c * sqrt(log(0 + 1.0) / (0 + 1.0)) = 0
        assert_eq!(score, 0.5);
    }

    // Tests that the exploration bonus decays as impressions accumulate.
    #[test]
    fn exploration_decay() {
        let params = default_params();
        let stats = TargetStats::default();
        let score_1 = calculate_ucb_score(&stats, 10, &params);
        let score_2 = calculate_ucb_score(&stats, 100, &params);
        // A source with 0 impressions gets a higher score when the total
        // impressions increase.
        assert!(score_2 > score_1);

        let stats_few = TargetStats {
            impressions: 1,
            clicks: 0,
            dismissals: 0,
        };
        let stats_many = TargetStats {
            impressions: 10,
            clicks: 0,
            dismissals: 0,
        };
        let score_few = calculate_ucb_score(&stats_few, 100, &params);
        let score_many = calculate_ucb_score(&stats_many, 100, &params);
        // The source with more impressions has a smaller explore bonus.
        assert!(score_few > score_many);
    }

    // Tests that clicks boost the score and dismissals penalize it.
    #[test]
    fn exploit_preference() {
        let params = default_params();
        let total_impressions = 100;
        let stats_clicked = TargetStats {
            impressions: 20,
            clicks: 10,
            dismissals: 0,
        };
        let stats_dismissed = TargetStats {
            impressions: 20,
            clicks: 0,
            dismissals: 10,
        };
        let score_clicked = calculate_ucb_score(&stats_clicked, total_impressions, &params);
        let score_dismissed = calculate_ucb_score(&stats_dismissed, total_impressions, &params);
        assert!(score_clicked > score_dismissed);

        let stats_ignored = TargetStats {
            impressions: 20,
            clicks: 0,
            dismissals: 0,
        };
        let score_ignored = calculate_ucb_score(&stats_ignored, total_impressions, &params);
        // Clicks > Ignored > Dismissed
        assert!(score_clicked > score_ignored);
        assert!(score_ignored > score_dismissed);
    }

    // Tests that NaN is not generated during cold start when gamma is less
    // than 1.0.
    #[test]
    fn cold_start_small_gamma_nan_prevented() {
        let stats = TargetStats::default();
        let mut params = default_params();
        params.gamma = 0.5;
        let score = calculate_ucb_score(&stats, 0, &params);
        assert!(!score.is_nan());
        assert!(score >= 0.0);
    }

    // Tests that explore bonus is capped when total impressions exceed
    // max_explore_impressions.
    #[test]
    fn explore_capped() {
        let stats = TargetStats::default();
        let mut params = default_params();
        params.max_explore_impressions = 50;
        let score_at_cap = calculate_ucb_score(&stats, 50, &params);
        let score_above_cap = calculate_ucb_score(&stats, 100, &params);
        assert_eq!(score_at_cap, score_above_cap);
    }

    // Tests that negative parameters are clamped to 0 (or safe minimum).
    #[test]
    fn negative_params_clamped() {
        let stats = TargetStats {
            impressions: 10,
            clicks: 5,
            dismissals: 2,
        };
        let params = UCBHyperparameters {
            c: -1.0,
            alpha: -0.5,
            beta: -0.2,
            gamma: -1.0,
            max_explore_impressions: -10,
        };
        let score = calculate_ucb_score(&stats, 20, &params);
        // Expected exploit: 5 / 10.00001 =~ 0.5, explore is 0.
        assert!((score - 0.5).abs() < 0.001);
    }

    // Tests that inconsistent stats are clamped to maintain mathematical validity.
    #[test]
    fn inconsistent_stats_clamped() {
        let params = default_params();
        let negative_stats = TargetStats {
            impressions: -10,
            clicks: -5,
            dismissals: -2,
        };
        let score_neg = calculate_ucb_score(&negative_stats, -20, &params);
        // Evaluates as stats = {0, 0, 0} and total_impressions = 0.
        assert_eq!(score_neg, 0.5);

        // clicks + dismissals (15) > impressions (10): impressions becomes 15,
        // and total_impressions becomes 15.
        let stats = TargetStats {
            impressions: 10,
            clicks: 10,
            dismissals: 5,
        };
        let score = calculate_ucb_score(&stats, 10, &params);
        let expected_exploit = (10.0 - 1.0 * 5.0 + 0.5) / (15.0 + 1.0);
        let expected_explore = params.c * (16.0_f64.ln() / 16.0).sqrt();
        assert_eq!(score, expected_exploit + expected_explore);
    }
}
