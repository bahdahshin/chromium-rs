// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_pool_additional_capacity.{h,cc}`.
//!
//! The C++ class reads the feature flags and the random numbers, and it
//! records UMA histograms. Here the caller supplies these:
//!
//! - the feature list, as a `&FeatureList` argument to [`SocketPoolAdditionalCapacity::create`],
//! - the random numbers, as a [`RandomSource`],
//! - the histograms, as a `&Histograms`, which records each sample in place of
//!   UMA.

use std::fmt;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use net_base_s3::features::{
    TCP_SOCKET_POOL_LIMIT_RANDOMIZATION, TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_BASE,
    TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_MINIMUM, TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_NOISE,
};

/// The histogram of the errors in the configuration.
const ERROR_HISTOGRAM_NAME: &str = "Net.TcpSocketPoolLimitRandomization.Error";

/// Whether a pool may open sockets beyond its soft cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketPoolExpandability {
    Uncapped,
    Capped,
}

/// What a pool did, for the histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketPoolAction {
    Allocation,
    Release,
}

/// The configuration errors, with the value that is recorded for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SocketPoolAdditionalCapacityError {
    Base = 0,
    Capacity = 1,
    Minimum = 2,
    Noise = 3,
    SocketSoftCap = 4,
    SocketInUse = 5,
    SocketAllocation = 6,
}

/// The random numbers that the expandability decision uses. The caller
/// supplies them.
pub trait RandomSource {
    /// A number in `[0, 1)`, as `base::RandDouble`.
    fn rand_double(&mut self) -> f64;
    /// A random boolean, as `base::RandBool`.
    fn rand_bool(&mut self) -> bool;
}

/// `std::min(a, b)` with the C++ rule for NaN: the result is `a` unless `b < a`.
fn cpp_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max(a, b)` with the C++ rule for NaN: the result is `b` if `a < b`,
/// and `a` otherwise.
fn cpp_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// The extra sockets a pool may open beyond its soft cap.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SocketPoolAdditionalCapacity {
    base: f64,
    capacity: usize,
    minimum: f64,
    noise: f64,
}

impl SocketPoolAdditionalCapacity {
    /// Reads the feature parameters. If the feature is off, the result has no
    /// additional capacity.
    pub fn create(
        additional_capacity: usize,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> Self {
        if features.is_enabled(&TCP_SOCKET_POOL_LIMIT_RANDOMIZATION) {
            return Self::new(
                TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_BASE.get(features),
                additional_capacity,
                TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_MINIMUM.get(features),
                TCP_SOCKET_POOL_LIMIT_RANDOMIZATION_NOISE.get(features),
                histograms,
            );
        }
        Self::default()
    }

    /// Returns a value with no additional capacity.
    pub fn create_empty() -> Self {
        Self::default()
    }

    /// Makes a value with the given parameters, for tests.
    pub fn create_for_test(
        base: f64,
        capacity: usize,
        minimum: f64,
        noise: f64,
        histograms: &Histograms,
    ) -> Self {
        Self::new(base, capacity, minimum, noise, histograms)
    }

    /// The number of additional sockets.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns the expandability of the pool after an allocation, and records
    /// the transition.
    pub fn next_expandability_before_allocation(
        &self,
        current_expandability: SocketPoolExpandability,
        sockets_in_use: usize,
        socket_soft_cap: usize,
        rng: &mut dyn RandomSource,
        histograms: &Histograms,
    ) -> SocketPoolExpandability {
        let next_expandability = self.next_expandability_before_allocation_impl(
            current_expandability,
            sockets_in_use,
            socket_soft_cap,
            rng,
            histograms,
        );
        Self::log_expandability_transition(
            SocketPoolAction::Allocation,
            current_expandability,
            next_expandability,
            sockets_in_use,
            histograms,
        );
        next_expandability
    }

    /// Returns the expandability of the pool after a release, and records the
    /// transition.
    pub fn next_expandability_after_release(
        &self,
        current_expandability: SocketPoolExpandability,
        sockets_in_use: usize,
        socket_soft_cap: usize,
        rng: &mut dyn RandomSource,
        histograms: &Histograms,
    ) -> SocketPoolExpandability {
        let next_expandability = self.next_expandability_after_release_impl(
            current_expandability,
            sockets_in_use,
            socket_soft_cap,
            rng,
            histograms,
        );
        Self::log_expandability_transition(
            SocketPoolAction::Release,
            current_expandability,
            next_expandability,
            sockets_in_use,
            histograms,
        );
        next_expandability
    }

    /// Records a transition between expandabilities.
    pub fn log_expandability_transition(
        action: SocketPoolAction,
        current_expandability: SocketPoolExpandability,
        next_expandability: SocketPoolExpandability,
        sockets_in_use: usize,
        histograms: &Histograms,
    ) {
        let action_name = match action {
            SocketPoolAction::Allocation => "Allocation",
            SocketPoolAction::Release => "Release",
        };
        let current_name = match current_expandability {
            SocketPoolExpandability::Uncapped => "Uncapped",
            SocketPoolExpandability::Capped => "Capped",
        };
        let next_name = match next_expandability {
            SocketPoolExpandability::Uncapped => "Uncapped",
            SocketPoolExpandability::Capped => "Capped",
        };
        histograms.record(
            &format!(
                "Net.TcpSocketPoolLimitRandomization.Transition.{action_name}.{current_name}To{next_name}"
            ),
            sockets_in_use as i64,
        );
    }

    /// Makes the value from its parameters. An invalid parameter is recorded,
    /// and then all the parameters are set to zero, so that no additional
    /// sockets are used.
    fn new(base: f64, capacity: usize, minimum: f64, noise: f64, histograms: &Histograms) -> Self {
        let mut value = SocketPoolAdditionalCapacity {
            base,
            capacity,
            minimum,
            noise,
        };
        let mut is_invalid = false;
        let mut record_error = |error: SocketPoolAdditionalCapacityError| {
            histograms.record(ERROR_HISTOGRAM_NAME, error as i64);
            is_invalid = true;
        };
        if !(0.0..=1.0).contains(&value.base) {
            record_error(SocketPoolAdditionalCapacityError::Base);
        }
        if value.capacity > 256 {
            record_error(SocketPoolAdditionalCapacityError::Capacity);
        }
        if !(0.0..=1.0).contains(&value.minimum) {
            record_error(SocketPoolAdditionalCapacityError::Minimum);
        }
        if !(0.0..=1.0).contains(&value.noise) {
            record_error(SocketPoolAdditionalCapacityError::Noise);
        }
        // If any part of the config is invalid we should prevent use of additional
        // socket space to ensure no impact to browser functionality.
        if is_invalid {
            value.base = 0.0;
            value.capacity = 0;
            value.minimum = 0.0;
            value.noise = 0.0;
        }
        value
    }

    fn next_expandability_before_allocation_impl(
        &self,
        current_expandability: SocketPoolExpandability,
        sockets_in_use: usize,
        socket_soft_cap: usize,
        rng: &mut dyn RandomSource,
        histograms: &Histograms,
    ) -> SocketPoolExpandability {
        if let Some(common_expandability) =
            self.next_expandability_common_impl(sockets_in_use, socket_soft_cap, histograms)
        {
            return common_expandability;
        }
        // As we are using additional capacity, a socket allocation cannot transition
        // the pool to be uncapped.
        if current_expandability == SocketPoolExpandability::Capped {
            return SocketPoolExpandability::Capped;
        }
        // At this point we know we are uncapped and are using more sockets than the
        // soft cap, so we calculate the probability using the amount of free capacity
        // so the probability exponentially converges to 1 as capacity goes to 0.
        if self.should_transition_expandability(
            SocketPoolAction::Allocation,
            socket_soft_cap + self.capacity - sockets_in_use,
            rng,
            histograms,
        ) {
            SocketPoolExpandability::Capped
        } else {
            SocketPoolExpandability::Uncapped
        }
    }

    fn next_expandability_after_release_impl(
        &self,
        current_expandability: SocketPoolExpandability,
        sockets_in_use: usize,
        socket_soft_cap: usize,
        rng: &mut dyn RandomSource,
        histograms: &Histograms,
    ) -> SocketPoolExpandability {
        if let Some(common_expandability) =
            self.next_expandability_common_impl(sockets_in_use, socket_soft_cap, histograms)
        {
            return common_expandability;
        }
        // As we are reclaiming capacity, a socket release cannot transition the pool
        // to be capped.
        if current_expandability == SocketPoolExpandability::Uncapped {
            return SocketPoolExpandability::Uncapped;
        }
        // At this point we know we are capped and are using more sockets than the
        // soft cap, so we calculate the probability using the amount of used capacity
        // so the probability exponentially converges to 1 as usage goes to 0.
        if self.should_transition_expandability(
            SocketPoolAction::Release,
            sockets_in_use - socket_soft_cap,
            rng,
            histograms,
        ) {
            SocketPoolExpandability::Uncapped
        } else {
            SocketPoolExpandability::Capped
        }
    }

    /// The decisions that do not depend on the action. Returns `None` if the
    /// action must decide.
    fn next_expandability_common_impl(
        &self,
        sockets_in_use: usize,
        socket_soft_cap: usize,
        histograms: &Histograms,
    ) -> Option<SocketPoolExpandability> {
        // We don't want to throw in this code, so for range errors we simply log and
        // cap the pool to prevent overallocation of sockets.
        if socket_soft_cap > u16::MAX as usize {
            histograms.record(
                ERROR_HISTOGRAM_NAME,
                SocketPoolAdditionalCapacityError::SocketSoftCap as i64,
            );
            return Some(SocketPoolExpandability::Capped);
        }
        if sockets_in_use > u16::MAX as usize {
            histograms.record(
                ERROR_HISTOGRAM_NAME,
                SocketPoolAdditionalCapacityError::SocketInUse as i64,
            );
            return Some(SocketPoolExpandability::Capped);
        }
        // At this point we know all three numbers are below an uint16_t, so there's
        // no risk doing math with them.
        // We cannot allow more sockets than the maximum allowed to be in use.
        if sockets_in_use > socket_soft_cap + self.capacity {
            histograms.record(
                ERROR_HISTOGRAM_NAME,
                SocketPoolAdditionalCapacityError::SocketAllocation as i64,
            );
            return Some(SocketPoolExpandability::Capped);
        }
        // If we are using fewer sockets than the soft cap we are always uncapped.
        if sockets_in_use < socket_soft_cap {
            return Some(SocketPoolExpandability::Uncapped);
        }
        // If we are using all possible sockets we are always capped.
        if sockets_in_use == socket_soft_cap + self.capacity {
            return Some(SocketPoolExpandability::Capped);
        }
        // Otherwise, the logic is not shared.
        None
    }

    /// Returns true if the pool should change its expandability, after
    /// `actions_taken` actions out of the additional capacity.
    ///
    /// The C++ code checks its bounds with `CHECK`, which aborts. Here the
    /// bounds always hold: the fields are only set by [`Self::new`], which keeps
    /// them in range, and the callers keep `actions_taken` within `capacity`.
    /// The checks are therefore not repeated.
    fn should_transition_expandability(
        &self,
        action: SocketPoolAction,
        actions_taken: usize,
        rng: &mut dyn RandomSource,
        histograms: &Histograms,
    ) -> bool {
        // First, we determine the percentage of the actions remaining.
        let percentage_used = actions_taken as f64 / self.capacity as f64;
        // Second, we calculate the random noise we want to apply.
        let noise_sign = if rng.rand_bool() { 1.0 } else { -1.0 };
        let noise_multiple = 1.0 + self.noise * rng.rand_double() * noise_sign;
        // Third, we calculate the unbound probability.
        let unbound_probability = noise_multiple * self.base.powf(percentage_used);
        // Fourth, we calculate and log the bound probability.
        let bound_probability = cpp_max(self.minimum, cpp_min(1.0, unbound_probability));
        let action_name = match action {
            SocketPoolAction::Allocation => "Allocation",
            SocketPoolAction::Release => "Release",
        };
        histograms.record(
            &format!("Net.TcpSocketPoolLimitRandomization.Probability.{action_name}"),
            (bound_probability * 100.0) as i64,
        );
        // Finally, we return the result.
        rng.rand_double() < bound_probability
    }
}

/// Formats `value` the way C's `%e` does, with six digits after the point and
/// an exponent of at least two digits.
fn format_c_exponent(value: f64) -> String {
    // The C library spells these in lower case, and keeps the sign of zero.
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value == 0.0 {
        return format!("{sign}0.000000e+00");
    }
    let magnitude = value.abs();
    let mut exponent = magnitude.log10().floor() as i32;
    let mut mantissa = magnitude / 10f64.powi(exponent);
    // Rounding to six digits can make the mantissa 10, which needs one more step.
    if format!("{mantissa:.6}").starts_with("10") {
        exponent += 1;
        mantissa = magnitude / 10f64.powi(exponent);
    }
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{mantissa:.6}e{exponent_sign}{:02}", exponent.abs())
}

impl fmt::Display for SocketPoolAdditionalCapacity {
    /// The text form, as the C++ `explicit operator std::string` gives it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SocketPoolAdditionalCapacity(base:{},capacity:{},minimum:{},noise:{})",
            format_c_exponent(self.base),
            self.capacity,
            format_c_exponent(self.minimum),
            format_c_exponent(self.noise),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A random source that returns fixed values.
    struct FixedRandom {
        double: f64,
        boolean: bool,
    }

    impl RandomSource for FixedRandom {
        fn rand_double(&mut self) -> f64 {
            self.double
        }
        fn rand_bool(&mut self) -> bool {
            self.boolean
        }
    }

    #[test]
    fn text_form_matches_printf_e() {
        let capacity = SocketPoolAdditionalCapacity {
            base: 1.5,
            capacity: 3,
            minimum: 0.0,
            noise: -0.00025,
        };
        assert_eq!(
            capacity.to_string(),
            "SocketPoolAdditionalCapacity(base:1.500000e+00,capacity:3,minimum:0.000000e+00,noise:-2.500000e-04)"
        );
    }

    #[test]
    fn rounding_carries_into_exponent() {
        assert_eq!(format_c_exponent(9.9999999), "1.000000e+01");
    }

    #[test]
    fn special_values_match_printf_e() {
        assert_eq!(format_c_exponent(f64::NAN), "nan");
        assert_eq!(format_c_exponent(f64::INFINITY), "inf");
        assert_eq!(format_c_exponent(f64::NEG_INFINITY), "-inf");
        assert_eq!(format_c_exponent(-0.0), "-0.000000e+00");
        assert_eq!(format_c_exponent(-1.0), "-1.000000e+00");
    }

    #[test]
    fn invalid_parameters_disable_capacity() {
        let histograms = Histograms::default();
        let capacity =
            SocketPoolAdditionalCapacity::create_for_test(1.5, 10, 0.5, 0.5, &histograms);
        assert_eq!(capacity.capacity(), 0);
        assert_eq!(histograms.count(ERROR_HISTOGRAM_NAME, 0), 1);
    }

    #[test]
    fn capacity_above_256_is_an_error() {
        let histograms = Histograms::default();
        let capacity =
            SocketPoolAdditionalCapacity::create_for_test(0.5, 257, 0.5, 0.5, &histograms);
        assert_eq!(capacity.capacity(), 0);
        assert_eq!(histograms.count(ERROR_HISTOGRAM_NAME, 1), 1);
    }

    #[test]
    fn empty_has_no_capacity() {
        assert_eq!(SocketPoolAdditionalCapacity::create_empty().capacity(), 0);
    }

    #[test]
    fn below_soft_cap_is_uncapped() {
        let histograms = Histograms::default();
        let capacity = SocketPoolAdditionalCapacity::create_for_test(0.5, 4, 0.1, 0.0, &histograms);
        let mut rng = FixedRandom {
            double: 0.0,
            boolean: true,
        };
        let next = capacity.next_expandability_before_allocation(
            SocketPoolExpandability::Capped,
            2,
            5,
            &mut rng,
            &histograms,
        );
        assert_eq!(next, SocketPoolExpandability::Uncapped);
        assert_eq!(
            histograms.count(
                "Net.TcpSocketPoolLimitRandomization.Transition.Allocation.CappedToUncapped",
                2
            ),
            1
        );
    }

    #[test]
    fn all_capacity_in_use_is_capped() {
        let histograms = Histograms::default();
        let capacity = SocketPoolAdditionalCapacity::create_for_test(0.5, 4, 0.1, 0.0, &histograms);
        let mut rng = FixedRandom {
            double: 0.0,
            boolean: true,
        };
        let next = capacity.next_expandability_after_release(
            SocketPoolExpandability::Uncapped,
            9,
            5,
            &mut rng,
            &histograms,
        );
        assert_eq!(next, SocketPoolExpandability::Capped);
    }

    #[test]
    fn too_many_sockets_in_use_is_capped_and_recorded() {
        let histograms = Histograms::default();
        let capacity = SocketPoolAdditionalCapacity::create_for_test(0.5, 4, 0.1, 0.0, &histograms);
        let mut rng = FixedRandom {
            double: 0.0,
            boolean: true,
        };
        let next = capacity.next_expandability_before_allocation(
            SocketPoolExpandability::Uncapped,
            10,
            5,
            &mut rng,
            &histograms,
        );
        assert_eq!(next, SocketPoolExpandability::Capped);
        assert_eq!(histograms.count(ERROR_HISTOGRAM_NAME, 6), 1);
    }
}
