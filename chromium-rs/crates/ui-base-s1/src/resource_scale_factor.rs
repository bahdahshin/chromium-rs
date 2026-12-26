// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/resource/resource_scale_factor.{h,cc}`: the scale factors
//! of the resources and the scales that the platform supports.
//!
//! `ui-gfx-s1` already holds this port, because the image classes need it, and
//! it owns the state (the list of supported scales). The functions here are the
//! ones of this C++ file, and they call that port. Their names and results are
//! the same as in `ui-gfx-s1`: where C++ aborts because the list was never set,
//! they return `None`.

pub use ui_gfx_s1::resource_scale_factor::{ResourceScaleFactor, NUM_SCALE_FACTORS};

/// `ui::GetScaleForResourceScaleFactor`.
pub fn get_scale_for_resource_scale_factor(scale_factor: ResourceScaleFactor) -> f32 {
    ui_gfx_s1::resource_scale_factor::get_scale_for_resource_scale_factor(scale_factor)
}

/// `ui::SetSupportedResourceScaleFactors`. An empty list is refused, as the C++
/// `CHECK` refuses it, and `false` is returned.
pub fn set_supported_resource_scale_factors(scale_factors: &[ResourceScaleFactor]) -> bool {
    ui_gfx_s1::resource_scale_factor::set_supported_resource_scale_factors(scale_factors)
}

/// `ui::GetSupportedResourceScaleFactors`, in ascending order. `None` before the
/// list is set.
pub fn get_supported_resource_scale_factors() -> Option<Vec<ResourceScaleFactor>> {
    ui_gfx_s1::resource_scale_factor::get_supported_resource_scale_factors()
}

/// `ui::GetSupportedResourceScaleFactor`: the supported factor closest to
/// `scale`. `None` before the list is set.
pub fn get_supported_resource_scale_factor(scale: f32) -> Option<ResourceScaleFactor> {
    ui_gfx_s1::resource_scale_factor::get_supported_resource_scale_factor(scale)
}

/// `ui::GetSupportedResourceScaleFactorForRescale`: a factor whose image can be
/// scaled to `scale` with little loss. `None` before the list is set.
pub fn get_supported_resource_scale_factor_for_rescale(scale: f32) -> Option<ResourceScaleFactor> {
    ui_gfx_s1::resource_scale_factor::get_supported_resource_scale_factor_for_rescale(scale)
}

/// `ui::GetMaxSupportedResourceScaleFactor`. `None` before the list is set.
pub fn get_max_supported_resource_scale_factor() -> Option<ResourceScaleFactor> {
    ui_gfx_s1::resource_scale_factor::get_max_supported_resource_scale_factor()
}

/// `ui::GetScaleForMaxSupportedResourceScaleFactor`. `None` before the list is
/// set.
pub fn get_scale_for_max_supported_resource_scale_factor() -> Option<f32> {
    ui_gfx_s1::resource_scale_factor::get_scale_for_max_supported_resource_scale_factor()
}

/// `ui::IsScaleFactorSupported`: true if `scale_factor` is in the supported list.
pub fn is_scale_factor_supported(scale_factor: ResourceScaleFactor) -> bool {
    ui_gfx_s1::resource_scale_factor::is_scale_factor_supported(scale_factor)
}

/// `ui::test`: the test helpers of this file.
pub mod test {
    use super::ResourceScaleFactor;

    /// `ui::test::ScopedSetSupportedResourceScaleFactors`: sets the supported
    /// scales until it is dropped, then puts back the list that was there.
    pub struct ScopedSetSupportedResourceScaleFactors {
        inner:
            Option<ui_gfx_s1::resource_scale_factor::test::ScopedSetSupportedResourceScaleFactors>,
    }

    impl ScopedSetSupportedResourceScaleFactors {
        /// Sets the supported scales to `new_scale_factors`.
        pub fn new(new_scale_factors: &[ResourceScaleFactor]) -> Self {
            Self {
                inner: Some(
                    ui_gfx_s1::resource_scale_factor::test::ScopedSetSupportedResourceScaleFactors::new(
                        new_scale_factors,
                    ),
                ),
            }
        }
    }

    impl Drop for ScopedSetSupportedResourceScaleFactors {
        /// Puts back the list that was there before, by releasing the guard of
        /// `ui-gfx-s1`.
        fn drop(&mut self) {
            self.inner.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test::ScopedSetSupportedResourceScaleFactors;
    use super::*;

    #[test]
    fn get_resource_scale_factor_scale() {
        assert_eq!(
            get_scale_for_resource_scale_factor(ResourceScaleFactor::K100Percent),
            1.0
        );
        assert_eq!(
            get_scale_for_resource_scale_factor(ResourceScaleFactor::K200Percent),
            2.0
        );
        assert_eq!(
            get_scale_for_resource_scale_factor(ResourceScaleFactor::K300Percent),
            3.0
        );
    }

    #[test]
    fn get_scale_factor_from_scale_partly_supported() {
        let _scoped = ScopedSetSupportedResourceScaleFactors::new(&[
            ResourceScaleFactor::K100Percent,
            ResourceScaleFactor::K200Percent,
        ]);
        let closest = |scale| get_supported_resource_scale_factor(scale);
        assert_eq!(closest(0.1), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(0.9), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(1.0), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(1.41), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(1.6), Some(ResourceScaleFactor::K200Percent));
        assert_eq!(closest(2.0), Some(ResourceScaleFactor::K200Percent));
        assert_eq!(closest(999.0), Some(ResourceScaleFactor::K200Percent));
    }

    #[test]
    fn get_scale_factor_from_scale_all_supported() {
        let all = [
            ResourceScaleFactor::ScaleFactorNone,
            ResourceScaleFactor::K100Percent,
            ResourceScaleFactor::K200Percent,
            ResourceScaleFactor::K300Percent,
        ];
        let supported: Vec<ResourceScaleFactor> = all[1..].to_vec();
        assert_eq!(supported.len(), NUM_SCALE_FACTORS - 1);
        let _scoped = ScopedSetSupportedResourceScaleFactors::new(&supported);
        let closest = |scale| get_supported_resource_scale_factor(scale);
        assert_eq!(closest(0.1), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(0.9), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(1.0), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(1.49), Some(ResourceScaleFactor::K100Percent));
        assert_eq!(closest(1.51), Some(ResourceScaleFactor::K200Percent));
        assert_eq!(closest(2.0), Some(ResourceScaleFactor::K200Percent));
        assert_eq!(closest(2.49), Some(ResourceScaleFactor::K200Percent));
        assert_eq!(closest(2.51), Some(ResourceScaleFactor::K300Percent));
        assert_eq!(closest(3.0), Some(ResourceScaleFactor::K300Percent));
        assert_eq!(closest(3.1), Some(ResourceScaleFactor::K300Percent));
        assert_eq!(closest(999.0), Some(ResourceScaleFactor::K300Percent));
    }
}
