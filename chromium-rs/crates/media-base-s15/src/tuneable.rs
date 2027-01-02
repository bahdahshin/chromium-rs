// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/tuneable.h` and `.cc`: a value that can be set by a
//! field-trial parameter of the `kMediaOptimizer` feature.
//!
//! The C++ code reads the global feature list when a `Tuneable` is created.
//! Here the feature list is passed to the constructor, so that there is no
//! global state.

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;
use media_base_s2::media_switches::MEDIA_OPTIMIZER;

/// The types that a `Tuneable` can hold. `get_param` is the `GetParam` of
/// `tuneable.cc`: it reads the parameter, clamped to the range.
pub trait TuneableValue: Copy {
    /// Reads the parameter `name`, clamped to [`minimum_value`,
    /// `maximum_value`], or uses `default_value` when it is not set.
    fn get_param(
        features: &FeatureList,
        name: &'static str,
        minimum_value: Self,
        default_value: Self,
        maximum_value: Self,
    ) -> Self;
}

/// `GetParam<int>`: the parameter is read as an int and clamped.
impl TuneableValue for i32 {
    fn get_param(
        features: &FeatureList,
        name: &'static str,
        minimum_value: i32,
        default_value: i32,
        maximum_value: i32,
    ) -> i32 {
        let param = FeatureParam {
            feature: &MEDIA_OPTIMIZER,
            name,
            default: default_value,
        };
        param.get(features).clamp(minimum_value, maximum_value)
    }
}

/// `GetParam<size_t>`: read through `GetParam<int>`, as the C++ code does, so
/// the values are converted to `int` first.
impl TuneableValue for usize {
    fn get_param(
        features: &FeatureList,
        name: &'static str,
        minimum_value: usize,
        default_value: usize,
        maximum_value: usize,
    ) -> usize {
        // Truncating conversions, as `static_cast<int>` does.
        let value = i32::get_param(
            features,
            name,
            minimum_value as i32,
            default_value as i32,
            maximum_value as i32,
        );
        value as usize
    }
}

/// `GetParam<base::TimeDelta>`: the parameter is given in milliseconds.
impl TuneableValue for TimeDelta {
    fn get_param(
        features: &FeatureList,
        name: &'static str,
        minimum_value: TimeDelta,
        default_value: TimeDelta,
        maximum_value: TimeDelta,
    ) -> TimeDelta {
        // The C++ code passes the milliseconds as `int`, which truncates them.
        let millis = i32::get_param(
            features,
            name,
            minimum_value.in_millis() as i32,
            default_value.in_millis() as i32,
            maximum_value.in_millis() as i32,
        );
        TimeDelta::from_millis(i64::from(millis))
    }
}

/// A tuneable value, set from the `kMediaOptimizer` feature parameters when it
/// is created. It is not changed afterwards, except by `set_for_testing`.
#[derive(Clone, Copy, Debug)]
pub struct Tuneable<T> {
    t: T,
}

impl<T: TuneableValue> Tuneable<T> {
    /// Reads the parameter `name` from `features`, clamped to [`minimum_value`,
    /// `maximum_value`]. The default is used when the parameter is not set.
    pub fn new(
        features: &FeatureList,
        name: &'static str,
        minimum_value: T,
        default_value: T,
        maximum_value: T,
    ) -> Self {
        // Fetch the value from the feature parameters, clamped to the minimum
        // and maximum, and defaulted to the built-in default if it is unset.
        Self {
            t: T::get_param(features, name, minimum_value, default_value, maximum_value),
        }
    }

    /// The value.
    pub fn value(&self) -> T {
        self.t
    }

    /// Sets the value, for tests.
    pub fn set_for_testing(&mut self, value: T) {
        self.t = value;
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    const TUNEABLE_INT_SET_TO_NOT_123: &str = "t_int_not_123";
    const TUNEABLE_INT_UNSET: &str = "t_int_unset";
    const TUNEABLE_INT_0: &str = "t_int_0";
    const TUNEABLE_INT_5: &str = "t_int_5";
    const TUNEABLE_INT_10: &str = "t_int_10";
    const TUNEABLE_TIME_DELTA_FIVE_SECONDS: &str = "t_time_5s";

    struct Fixture {
        features: FeatureList,
        // Created before the parameters are set, so it keeps the built-in
        // default, as in the C++ test.
        tuneable_cached: Tuneable<i32>,
    }

    impl Fixture {
        fn new() -> Self {
            let tuneable_cached = Tuneable::new(
                &FeatureList::default(),
                TUNEABLE_INT_SET_TO_NOT_123,
                0,
                123,
                200,
            );
            let mut features = FeatureList::default();
            // The parameters set some tuneables to fixed values.
            set_finch_parameters(&mut features, TUNEABLE_INT_SET_TO_NOT_123, 124);
            set_finch_parameters(&mut features, TUNEABLE_INT_0, 0);
            set_finch_parameters(&mut features, TUNEABLE_INT_5, 5);
            set_finch_parameters(&mut features, TUNEABLE_INT_10, 100);
            // A TimeDelta is given in milliseconds.
            set_finch_parameters(&mut features, TUNEABLE_TIME_DELTA_FIVE_SECONDS, 5000);
            features.set_enabled(&MEDIA_OPTIMIZER, true);
            Self {
                features,
                tuneable_cached,
            }
        }
    }

    fn set_finch_parameters(features: &mut FeatureList, name: &str, value: i32) {
        features.set_param(&MEDIA_OPTIMIZER, name, &value.to_string());
    }

    #[test]
    fn int_tuneable_cached() {
        // `tuneable_cached` is 123, although the parameters set it to another
        // value. It was created before they were set.
        let f = Fixture::new();
        assert_eq!(f.tuneable_cached.value(), 123);
    }

    #[test]
    fn int_tuneable_from_default_with_clamps() {
        let f = Fixture::new();
        // The default is used, and clamped.
        const MIN_VALUE: i32 = 0;
        const DEFAULT_VALUE: i32 = 4;
        const MAX_VALUE: i32 = 10;
        let t_min = Tuneable::new(
            &f.features,
            TUNEABLE_INT_UNSET,
            MIN_VALUE,
            MIN_VALUE - 1,
            MAX_VALUE,
        );
        assert_eq!(t_min.value(), MIN_VALUE);
        let t_default = Tuneable::new(
            &f.features,
            TUNEABLE_INT_UNSET,
            MIN_VALUE,
            DEFAULT_VALUE,
            MAX_VALUE,
        );
        assert_eq!(t_default.value(), DEFAULT_VALUE);
        let t_max = Tuneable::new(
            &f.features,
            TUNEABLE_INT_UNSET,
            MIN_VALUE,
            MAX_VALUE + 1,
            MAX_VALUE,
        );
        assert_eq!(t_max.value(), MAX_VALUE);
    }

    #[test]
    fn int_tuneable_from_params() {
        let f = Fixture::new();
        // The parameters override the defaults, and are clamped.
        const MIN_VALUE: i32 = 1;
        const DEFAULT_VALUE: i32 = 4; // Not the same as the parameter.
        const MAX_VALUE: i32 = 9;
        let t_min = Tuneable::new(
            &f.features,
            TUNEABLE_INT_0,
            MIN_VALUE,
            DEFAULT_VALUE,
            MAX_VALUE,
        );
        assert_eq!(t_min.value(), MIN_VALUE);
        let t_param = Tuneable::new(
            &f.features,
            TUNEABLE_INT_5,
            MIN_VALUE,
            DEFAULT_VALUE,
            MAX_VALUE,
        );
        assert_eq!(t_param.value(), 5);
        let t_max = Tuneable::new(
            &f.features,
            TUNEABLE_INT_10,
            MIN_VALUE,
            DEFAULT_VALUE,
            MAX_VALUE,
        );
        assert_eq!(t_max.value(), MAX_VALUE);
    }

    #[test]
    fn other_specializations_compile() {
        let features = FeatureList::default();
        // Not set in the parameters, so the default is used.
        let min_value = TimeDelta::from_secs(0);
        let default_value = TimeDelta::from_secs(5);
        let max_value = TimeDelta::from_secs(10);
        let time_delta_tuneable =
            Tuneable::new(&features, "whatever", min_value, default_value, max_value);
        assert_eq!(time_delta_tuneable.value(), default_value);
        let size_t_tuneable: Tuneable<usize> =
            Tuneable::new(&features, "whatever_else", 0, 100, 500);
        assert_eq!(size_t_tuneable.value(), 100);
    }

    #[test]
    fn time_delta_is_specified_in_milliseconds() {
        // The parameters are written as milliseconds, so the tuneable must read
        // them that way.
        let f = Fixture::new();
        let min_value = TimeDelta::from_secs(0);
        let max_value = TimeDelta::from_secs(100);
        let t = Tuneable::new(
            &f.features,
            TUNEABLE_TIME_DELTA_FIVE_SECONDS,
            min_value,
            min_value,
            max_value,
        );
        assert_eq!(t.value(), TimeDelta::from_secs(5));
    }

    #[test]
    fn set_for_testing_changes_the_value() {
        let mut t = Tuneable::new(&FeatureList::default(), "unset", 0, 1, 2);
        assert_eq!(t.value(), 1);
        t.set_for_testing(2);
        assert_eq!(t.value(), 2);
    }
}
