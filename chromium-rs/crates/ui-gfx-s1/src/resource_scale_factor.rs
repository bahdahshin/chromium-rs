// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/base/resource/resource_scale_factor.h` and `.cc`.
//!
//! These files are not in this slice. The image code needs them to pick the
//! scale of each representation, so they are ported here as well. The list of
//! supported scales is per thread, as the C++ global is per process.
//!
//! The C++ aborts when the list was never set. Here the functions that would
//! abort return `None`, and the list starts out unset.

use std::cell::RefCell;

/// `ui::ResourceScaleFactor`: the index into the table of scales.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceScaleFactor {
    /// Density-independent resources, such as strings.
    ScaleFactorNone = 0,
    K100Percent = 1,
    K200Percent = 2,
    K300Percent = 3,
}

/// `NUM_SCALE_FACTORS`.
pub const NUM_SCALE_FACTORS: usize = 4;

/// `kResourceScaleFactorScales`.
const RESOURCE_SCALE_FACTOR_SCALES: [f32; NUM_SCALE_FACTORS] = [1.0, 1.0, 2.0, 3.0];

/// `kFallbackToSmallerScaleDiff`. A scale this much below the requested one is
/// used instead of the next larger one.
const FALLBACK_TO_SMALLER_SCALE_DIFF: f32 = 0.20;

thread_local! {
    static SUPPORTED_SCALE_FACTORS: RefCell<Option<Vec<ResourceScaleFactor>>> =
        const { RefCell::new(None) };
}

/// Returns the image scale for `scale_factor`.
pub fn get_scale_for_resource_scale_factor(scale_factor: ResourceScaleFactor) -> f32 {
    RESOURCE_SCALE_FACTOR_SCALES[scale_factor as usize]
}

/// Sets the supported scale factors, sorted by scale. Returns `false` and changes
/// nothing if `scale_factors` is empty; the C++ CHECKs that it is not.
///
/// The C++ sorts with `std::sort`, which may order equal scales either way. Here
/// they keep the order given.
pub fn set_supported_resource_scale_factors(scale_factors: &[ResourceScaleFactor]) -> bool {
    if scale_factors.is_empty() {
        return false;
    }
    let mut sorted = scale_factors.to_vec();
    sorted.sort_by(|lhs, rhs| {
        get_scale_for_resource_scale_factor(*lhs)
            .total_cmp(&get_scale_for_resource_scale_factor(*rhs))
    });
    SUPPORTED_SCALE_FACTORS.with(|cell| *cell.borrow_mut() = Some(sorted));
    true
}

/// Returns the supported scale factors in ascending order. `None` if they were
/// never set.
pub fn get_supported_resource_scale_factors() -> Option<Vec<ResourceScaleFactor>> {
    SUPPORTED_SCALE_FACTORS.with(|cell| cell.borrow().clone())
}

/// Returns the supported scale factor that is closest to `scale`. `None` if the
/// list was never set, or if the closest one is `ScaleFactorNone`, which the C++
/// CHECKs against.
pub fn get_supported_resource_scale_factor(scale: f32) -> Option<ResourceScaleFactor> {
    let supported = get_supported_resource_scale_factors()?;
    let mut closest_match = ResourceScaleFactor::K100Percent;
    let mut smallest_diff = f32::MAX;
    for scale_factor in supported {
        let diff = (get_scale_for_resource_scale_factor(scale_factor) - scale).abs();
        if diff < smallest_diff {
            closest_match = scale_factor;
            smallest_diff = diff;
        } else {
            break;
        }
    }
    (closest_match != ResourceScaleFactor::ScaleFactorNone).then_some(closest_match)
}

/// Returns a supported scale factor that can be used to load a resource that will
/// later be scaled to `scale` with the least loss. It is the first supported one
/// that is at most `FALLBACK_TO_SMALLER_SCALE_DIFF` below `scale`, or else the
/// first one at or above it, or else the largest. `None` if the list was never
/// set, or as `get_max_supported_resource_scale_factor`.
pub fn get_supported_resource_scale_factor_for_rescale(scale: f32) -> Option<ResourceScaleFactor> {
    let supported = get_supported_resource_scale_factors()?;
    for supported_scale in supported {
        if get_scale_for_resource_scale_factor(supported_scale) + FALLBACK_TO_SMALLER_SCALE_DIFF
            >= scale
        {
            return Some(supported_scale);
        }
    }
    get_max_supported_resource_scale_factor()
}

/// Returns the largest supported scale factor. `None` if the list was never set,
/// or if it is `ScaleFactorNone`.
pub fn get_max_supported_resource_scale_factor() -> Option<ResourceScaleFactor> {
    let max_scale = get_supported_resource_scale_factors()?.last().copied()?;
    (max_scale != ResourceScaleFactor::ScaleFactorNone).then_some(max_scale)
}

/// Returns the scale of the largest supported scale factor.
pub fn get_scale_for_max_supported_resource_scale_factor() -> Option<f32> {
    get_max_supported_resource_scale_factor().map(get_scale_for_resource_scale_factor)
}

/// Returns true if `scale_factor` is in the supported list. `false` if the list
/// was never set.
pub fn is_scale_factor_supported(scale_factor: ResourceScaleFactor) -> bool {
    get_supported_resource_scale_factors().is_some_and(|list| list.contains(&scale_factor))
}

/// `ui::test`.
pub mod test {
    use super::{
        get_supported_resource_scale_factors, set_supported_resource_scale_factors,
        ResourceScaleFactor, SUPPORTED_SCALE_FACTORS,
    };

    /// Changes the supported scale factors for as long as it lives, and then puts
    /// back the list that was there before.
    pub struct ScopedSetSupportedResourceScaleFactors {
        original_scale_factors: Option<Vec<ResourceScaleFactor>>,
    }

    impl ScopedSetSupportedResourceScaleFactors {
        /// Sets the supported scale factors to `new_scale_factors`. Empty input
        /// is ignored, as in `set_supported_resource_scale_factors`.
        pub fn new(new_scale_factors: &[ResourceScaleFactor]) -> Self {
            let original_scale_factors = get_supported_resource_scale_factors();
            set_supported_resource_scale_factors(new_scale_factors);
            Self {
                original_scale_factors,
            }
        }
    }

    impl Drop for ScopedSetSupportedResourceScaleFactors {
        fn drop(&mut self) {
            let original = self.original_scale_factors.take();
            SUPPORTED_SCALE_FACTORS.with(|cell| *cell.borrow_mut() = original);
        }
    }
}
