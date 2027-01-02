// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/service/glic_instance_limit_calculator.{h,cc}`.
//!
//! Computes the awake-instances limit of Glic from the memory limit of the
//! system, by piecewise linear interpolation across three anchor points.
//!
//! Differences from the C++:
//! - The feature parameters are read from a [`FeatureList`] that the caller
//!   passes, because the C++ reads the global feature list.
//! - `std::lerp` is written out as the libc++ formula. Its source is not in
//!   the tree, so the last bit of a result was not compared with it.
//! - `base::ClampRound<size_t>` is `round()` followed by Rust's saturating
//!   cast, which is the same for every finite value.

use cc_base_s3::memory_coordinator::MemoryLimit;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `kGlicMaxAwakeInstances`, enabled on every platform.
pub static GLIC_MAX_AWAKE_INSTANCES: Feature = Feature {
    name: "GlicMaxAwakeInstances",
    enabled_by_default: true,
};

/// `kGlicMaxAwakeInstancesLimit`: the baseline limit, 15 by default.
pub static GLIC_MAX_AWAKE_INSTANCES_LIMIT: FeatureParam<i32> = FeatureParam {
    feature: &GLIC_MAX_AWAKE_INSTANCES,
    name: "limit",
    default: 15,
};

/// `kGlicMaxAwakeInstancesModeratePressureLimit`: 8 by default.
pub static GLIC_MAX_AWAKE_INSTANCES_MODERATE_PRESSURE_LIMIT: FeatureParam<usize> = FeatureParam {
    feature: &GLIC_MAX_AWAKE_INSTANCES,
    name: "moderate_pressure_limit",
    default: 8,
};

/// `kGlicMaxAwakeInstancesCriticalPressureLimit`: 0 by default.
pub static GLIC_MAX_AWAKE_INSTANCES_CRITICAL_PRESSURE_LIMIT: FeatureParam<usize> = FeatureParam {
    feature: &GLIC_MAX_AWAKE_INSTANCES,
    name: "critical_pressure_limit",
    default: 0,
};

// The thresholds are constants, so their order is checked at compile time.
const _: () = assert!(
    MemoryLimit::moderate_pressure_threshold().percent()
        > MemoryLimit::critical_pressure_threshold().percent()
);
const _: () = assert!(
    MemoryLimit::no_pressure_threshold().percent()
        > MemoryLimit::moderate_pressure_threshold().percent()
);

/// `std::lerp(a, b, t)`, with the libc++ formula.
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    if (a <= 0.0 && b >= 0.0) || (a >= 0.0 && b <= 0.0) {
        return t * b + (1.0 - t) * a;
    }
    if t == 1.0 {
        return b;
    }
    let x = a + t * (b - a);
    if (t > 1.0) == (b > a) {
        if b < x {
            x
        } else {
            b
        }
    } else if b < x {
        b
    } else {
        x
    }
}

/// `LerpBetweenThresholds`: the value at `memory_limit` on the line from
/// `start_limit` at `start_threshold` to `end_limit` at `end_threshold`.
fn lerp_between_thresholds(
    start_limit: usize,
    end_limit: usize,
    start_threshold: MemoryLimit,
    end_threshold: MemoryLimit,
    memory_limit: MemoryLimit,
) -> f64 {
    let t = f64::from(memory_limit.percent() - start_threshold.percent())
        / f64::from(end_threshold.percent() - start_threshold.percent());
    lerp(start_limit as f64, end_limit as f64, t)
}

/// `CalculateAwakeInstancesLimit(default_limit, memory_limit)`. The feature
/// parameters are read from `features`.
///
/// Panics if `default_limit` is 0, as the C++ `CHECK_GT` does.
pub fn calculate_awake_instances_limit(
    default_limit: usize,
    memory_limit: MemoryLimit,
    features: &FeatureList,
) -> usize {
    assert!(default_limit > 0, "CHECK_GT(default_limit, 0u)");

    // Clamp the scaled limits to at least 1, so that even under critical
    // memory pressure at least one instance stays awake.
    let moderate_limit = GLIC_MAX_AWAKE_INSTANCES_MODERATE_PRESSURE_LIMIT
        .get(features)
        .clamp(1, default_limit);
    let critical_limit = GLIC_MAX_AWAKE_INSTANCES_CRITICAL_PRESSURE_LIMIT
        .get(features)
        .clamp(1, moderate_limit);

    let scaled_value = if memory_limit <= MemoryLimit::moderate_pressure_threshold() {
        lerp_between_thresholds(
            critical_limit,
            moderate_limit,
            MemoryLimit::critical_pressure_threshold(),
            MemoryLimit::moderate_pressure_threshold(),
            memory_limit,
        )
    } else {
        lerp_between_thresholds(
            moderate_limit,
            default_limit,
            MemoryLimit::moderate_pressure_threshold(),
            MemoryLimit::no_pressure_threshold(),
            memory_limit,
        )
    };
    // `base::ClampRound<size_t>`: round half away from zero, saturated.
    scaled_value.round() as usize
}
