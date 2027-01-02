// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/randomized_confidence_utils.{h,cc}`.
//!
//! The confidence is encoded with randomized response: with probability
//! `randomized_trigger_rate` the answer is replaced by a coin toss.
//!
//! `blink::mojom::ConfidenceLevel` is generated from
//! `third_party/blink/public/mojom/confidence_level.mojom`, which no crate
//! has, so its two values are written here with the mojom numbers.
//!
//! The C++ functions read `base::RandDouble()` and `base::RandBool()` from the
//! global generator and the feature from the global feature list. Here the
//! generator is a `Random` argument, and the feature list is passed in.

use chromium_base::feature::FeatureList;
use chromium_base::token::Random;
use content_public_s1::content_features::NAVIGATION_CONFIDENCE_EPSILON_VALUE;

/// `blink::mojom::ConfidenceLevel`, numbered as in the mojom file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfidenceLevel {
    /// The metrics are not believed to be outliers.
    High = 0,
    /// The metrics are believed to be outliers.
    Low = 1,
}

impl ConfidenceLevel {
    /// `kMaxValue`: the last value of the enum, which is `kLow`.
    pub const K_MAX_VALUE: Self = Self::Low;
}

/// `GetConfidenceRandomizedTriggerRate`: the probability that the answer is
/// replaced by a coin toss, rounded to seven decimals and kept in [0, 1].
pub fn get_confidence_randomized_trigger_rate(features: &FeatureList) -> f64 {
    // A value of 18 here is large enough that computing the navigation flip
    // probability returns 0.
    const MAX_NAVIGATION_CONFIDENCE_EPSILON: f64 = 18.0;
    let state_count = 1 + ConfidenceLevel::K_MAX_VALUE as i32;
    let navigation_confidence_epsilon = 0.0_f64.max(
        MAX_NAVIGATION_CONFIDENCE_EPSILON.min(NAVIGATION_CONFIDENCE_EPSILON_VALUE.get(features)),
    );
    let state_count = f64::from(state_count);
    let randomized_response_rate =
        state_count / ((state_count - 1.0) + navigation_confidence_epsilon.exp());
    let rounded_rate = (randomized_response_rate * 10_000_000.0).round() / 10_000_000.0;
    0.0_f64.max(1.0_f64.min(rounded_rate))
}

/// `GenerateRandomizedConfidenceLevel`. `rng` supplies the two coin tosses.
///
/// The first toss is a `float` in C++, so it is rounded to `f32` before the
/// comparison.
pub fn generate_randomized_confidence_level(
    rng: &dyn Random,
    randomized_trigger_rate: f64,
    confidence: ConfidenceLevel,
) -> ConfidenceLevel {
    // Encode the confidence using the differential-privacy scheme described in
    // https://blog.chromium.org/2014/10/learning-statistics-with-privacy-aided.html
    //
    // The general algorithm is: toss a coin. If heads, answer honestly. If
    // tails, toss the coin again and answer "high" if heads, "low" if tails.
    let mut maybe_flipped_confidence = confidence;

    // Step 1: toss a coin, by generating a random double between 0 and 1.
    let first_coin_flip = rng.double() as f32;

    // Step 2: if the random number is greater than or equal to the flip
    // probability (heads), use the computed confidence level.
    if f64::from(first_coin_flip) < randomized_trigger_rate {
        // Step 3: if the random number is less than the flip probability
        // (tails), toss the coin again by generating a random boolean. If true
        // (heads), return `High`, else return `Low`. `base::RandBool()` is
        // `RandGenerator(2)`.
        maybe_flipped_confidence = if rng.int_in(0, 1) == 1 {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Low
        };
    }
    maybe_flipped_confidence
}
