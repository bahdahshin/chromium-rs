// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_settings.h` and `.cc`.
//!
//! The C++ computes the settings on a thread pool and replies on the calling
//! sequence. This port computes them on the calling thread and calls the
//! callback before returning. The random numbers come from the [`Random`] that
//! the caller passes, and the feature parameters from the [`FeatureList`].
//!
//! `base::RandomizeByPercentage` is in `base/rand_util.h`, which is not ported
//! here. Its integer form is written below in the form that the quota code uses.
//! Where the C++ CHECKs its arguments, the port returns `None`, and the settings
//! are not computed.

use std::path::Path;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use chromium_base::token::Random;

use super::quota_device_info_helper::QuotaDeviceInfoHelper;
use super::quota_features::{
    K_MUST_REMAIN_AVAILABLE_BYTES, K_MUST_REMAIN_AVAILABLE_RATIO, K_POOL_SIZE_BYTES,
    K_POOL_SIZE_RATIO, K_SHOULD_REMAIN_AVAILABLE_BYTES, K_SHOULD_REMAIN_AVAILABLE_RATIO,
};

const K_MBYTES: i64 = 1024 * 1024;
const K_RANDOMIZED_PERCENTAGE: f64 = 10.0;
const K_DEFAULT_PER_STORAGE_KEY_RATIO: f64 = 0.75;
const K_INCOGNITO_QUOTA_RATIO_LOWER_BOUND: f64 = 0.15;
const K_INCOGNITO_QUOTA_RATIO_UPPER_BOUND: f64 = 0.2;

/// `QuotaSettings`: the limits that the quota system applies. All sizes are in
/// bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuotaSettings {
    /// The target size of the shared pool of disk space that websites using HTML5
    /// storage APIs may use.
    pub pool_size: i64,
    /// The amount of the pool that an individual site may use. It must be at most
    /// `pool_size`.
    pub per_storage_key_quota: i64,
    /// The amount allotted to origins that are session only.
    pub session_only_per_storage_key_quota: i64,
    /// The amount of space that should remain available on the storage volume. As
    /// the volume approaches this limit, the quota system evicts data more
    /// aggressively.
    pub should_remain_available: i64,
    /// The amount of space that must remain available on the storage volume. As
    /// the volume approaches this limit, the quota system disallows new data.
    pub must_remain_available: i64,
    /// The quota system queries the embedder for the settings, at most once per
    /// refresh interval.
    pub refresh_interval: TimeDelta,
}

impl Default for QuotaSettings {
    fn default() -> Self {
        Self {
            pool_size: 0,
            per_storage_key_quota: 0,
            session_only_per_storage_key_quota: 0,
            should_remain_available: 0,
            must_remain_available: 0,
            refresh_interval: TimeDelta::MAX,
        }
    }
}

impl QuotaSettings {
    /// `QuotaSettings(pool_size, per_storage_key_quota, should_remain_available,
    /// must_remain_available)`. The session only quota is the same as the per
    /// storage key quota, and the refresh interval is the maximum.
    pub fn new(
        pool_size: i64,
        per_storage_key_quota: i64,
        should_remain_available: i64,
        must_remain_available: i64,
    ) -> Self {
        Self {
            pool_size,
            per_storage_key_quota,
            session_only_per_storage_key_quota: per_storage_key_quota,
            should_remain_available,
            must_remain_available,
            refresh_interval: TimeDelta::MAX,
        }
    }
}

/// `GetHardCodedSettings`: the settings derived from a per storage key quota.
/// The product wraps on overflow.
pub fn get_hard_coded_settings(per_storage_key_quota: i64) -> QuotaSettings {
    QuotaSettings::new(
        per_storage_key_quota.wrapping_mul(5),
        per_storage_key_quota,
        per_storage_key_quota,
        per_storage_key_quota,
    )
}

/// `GetIncognitoQuotaRatioLowerBound_ForTesting`.
pub fn incognito_quota_ratio_lower_bound_for_testing() -> f64 {
    K_INCOGNITO_QUOTA_RATIO_LOWER_BOUND
}

/// `GetIncognitoQuotaRatioUpperBound_ForTesting`.
pub fn incognito_quota_ratio_upper_bound_for_testing() -> f64 {
    K_INCOGNITO_QUOTA_RATIO_UPPER_BOUND
}

/// `RandGenerator(range)`: a random number in `[0, range)`. `range` must not be 0.
fn rand_generator(rng: &dyn Random, range: u64) -> u64 {
    // Numbers past the last full range would make the first ones likelier.
    let limit = u64::MAX - u64::MAX % range;
    loop {
        let number = rng.next_u64();
        if number < limit {
            return number % range;
        }
    }
}

/// `base::RandomizeByPercentage` for `int64_t`. Returns `value` changed by a
/// random amount of at most `percentage` percent of its absolute value, in either
/// direction. `None` when `percentage` is negative or not finite, or when the
/// result does not fit in an `i64` (the C++ CHECKs both).
fn randomize_by_percentage(value: i64, percentage: f64, rng: &dyn Random) -> Option<i64> {
    if !percentage.is_finite() || percentage < 0.0 {
        return None;
    }
    let abs_value = value.unsigned_abs();
    // The adjustment can be larger than an i64, so this is done in u64.
    let max_abs_adjustment = (abs_value as f64 * percentage / 100.0).round() as u64;
    if max_abs_adjustment == 0 {
        return Some(value);
    }
    let mut abs_adjustment = rand_generator(rng, max_abs_adjustment);
    // A random sign bit for the adjustment.
    let subtract = rand_generator(rng, 2) == 1;
    let result = if subtract {
        // Translate the adjustment to the other side of `value`, so that the
        // range of the result stays half-closed.
        abs_adjustment = max_abs_adjustment - abs_adjustment;
        i128::from(value) - i128::from(abs_adjustment)
    } else {
        i128::from(value) + i128::from(abs_adjustment)
    };
    i64::try_from(result).ok()
}

/// `CalculateIncognitoDynamicSettings`: the pool is a random fraction of the
/// physical memory, between the incognito bounds.
fn calculate_incognito_dynamic_settings(
    physical_memory_amount: u64,
    rng: &dyn Random,
) -> QuotaSettings {
    // The incognito pool size is a fraction of the amount of system memory.
    let incognito_pool_size_ratio = K_INCOGNITO_QUOTA_RATIO_LOWER_BOUND
        + rng.double()
            * (K_INCOGNITO_QUOTA_RATIO_UPPER_BOUND - K_INCOGNITO_QUOTA_RATIO_LOWER_BOUND);
    let mut settings = QuotaSettings::default();
    settings.pool_size = (physical_memory_amount as f64 * incognito_pool_size_ratio) as i64;
    settings.per_storage_key_quota = settings.pool_size / 3;
    settings.session_only_per_storage_key_quota = settings.per_storage_key_quota;
    settings.refresh_interval = TimeDelta::MAX;
    settings
}

/// `CalculateNominalDynamicSettings`. `None` when the size of the disk cannot be
/// queried, or when the random numbers cannot be used.
fn calculate_nominal_dynamic_settings(
    partition_path: &Path,
    is_incognito: bool,
    device_info_helper: &dyn QuotaDeviceInfoHelper,
    features: &FeatureList,
    rng: &dyn Random,
) -> Option<QuotaSettings> {
    if is_incognito {
        return Some(calculate_incognito_dynamic_settings(
            device_info_helper.amount_of_physical_memory(),
            rng,
        ));
    }

    // The fraction of the device's storage the browser is willing to use for
    // temporary storage.
    let temporary_pool_size_ratio = K_POOL_SIZE_RATIO.get(features);
    // The fixed size in bytes the browser is willing to use for temporary storage.
    // If both the ratio and the absolute size are set, the lower value is used.
    let temporary_pool_size_fixed = K_POOL_SIZE_BYTES.get(features) as i64;
    // The amount of the device's storage the browser attempts to keep free. If
    // there is less than this amount free, the browser grants no quota.
    let should_remain_available_fixed = K_SHOULD_REMAIN_AVAILABLE_BYTES.get(features) as i64;
    let should_remain_available_ratio = K_SHOULD_REMAIN_AVAILABLE_RATIO.get(features);
    // The amount of the device's storage the browser attempts to keep free at all
    // costs. Data is evicted aggressively.
    let must_remain_available_fixed = K_MUST_REMAIN_AVAILABLE_BYTES.get(features) as i64;
    let must_remain_available_ratio = K_MUST_REMAIN_AVAILABLE_RATIO.get(features);
    // The fraction of the temporary pool that a single storage key may use.
    let per_storage_key_temporary_ratio = K_DEFAULT_PER_STORAGE_KEY_RATIO;
    // Session only origins are allotted a fraction of the normal quota, and the
    // amount is capped to a hard limit.
    let session_only_storage_key_quota_ratio = 0.1;
    let max_session_only_storage_key_quota = 300 * K_MBYTES;

    let mut settings = QuotaSettings::default();
    let total = device_info_helper.amount_of_total_disk_space(partition_path);
    if total == -1 {
        // The C++ logs an error here.
        return None;
    }

    // Pool size calculated by ratio.
    let pool_size_by_ratio = (total as f64 * temporary_pool_size_ratio) as i64;
    let pool_size = if temporary_pool_size_fixed > 0 {
        temporary_pool_size_fixed.min(pool_size_by_ratio)
    } else {
        pool_size_by_ratio
    };
    settings.pool_size = pool_size;
    settings.should_remain_available =
        should_remain_available_fixed.min((total as f64 * should_remain_available_ratio) as i64);
    settings.must_remain_available =
        must_remain_available_fixed.min((total as f64 * must_remain_available_ratio) as i64);
    settings.per_storage_key_quota = (pool_size as f64 * per_storage_key_temporary_ratio) as i64;
    let randomized = randomize_by_percentage(
        max_session_only_storage_key_quota,
        K_RANDOMIZED_PERCENTAGE,
        rng,
    )?;
    let by_ratio = (settings.per_storage_key_quota as f64 * session_only_storage_key_quota_ratio)
        .round() as i64;
    settings.session_only_per_storage_key_quota = randomized.min(by_ratio);
    settings.refresh_interval = TimeDelta::from_secs(60);
    Some(settings)
}

/// `GetNominalDynamicSettings`: calls `callback` with the settings, or with
/// `None` when they cannot be computed.
pub fn get_nominal_dynamic_settings(
    partition_path: &Path,
    is_incognito: bool,
    device_info_helper: &dyn QuotaDeviceInfoHelper,
    features: &FeatureList,
    rng: &dyn Random,
    callback: Box<dyn FnOnce(Option<QuotaSettings>)>,
) {
    callback(calculate_nominal_dynamic_settings(
        partition_path,
        is_incognito,
        device_info_helper,
        features,
        rng,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;

    use chromium_base::feature::Feature;
    use chromium_base::token::TestRandom;

    use super::super::quota_features::K_STORAGE_QUOTA_SETTINGS;

    const K_LOW_PHYSICAL_MEMORY: u64 = 1024 * 1024;
    const K_HIGH_PHYSICAL_MEMORY: u64 = 65536 * K_LOW_PHYSICAL_MEMORY;

    /// A device with a fixed disk and memory. Counts the memory queries.
    struct MockQuotaDeviceInfoHelper {
        total_disk: Option<i64>,
        physical_memory: u64,
        physical_memory_calls: Cell<u32>,
    }

    impl QuotaDeviceInfoHelper for MockQuotaDeviceInfoHelper {
        fn os_amount_of_total_disk_space(&self, _path: &Path) -> Option<i64> {
            self.total_disk
        }

        fn os_amount_of_total_physical_memory(&self) -> u64 {
            self.physical_memory_calls
                .set(self.physical_memory_calls.get() + 1);
            self.physical_memory
        }
    }

    fn mock(total_disk: i64) -> MockQuotaDeviceInfoHelper {
        MockQuotaDeviceInfoHelper {
            total_disk: Some(total_disk),
            physical_memory: 0,
            physical_memory_calls: Cell::new(0),
        }
    }

    fn profile_path() -> PathBuf {
        PathBuf::from("/profile")
    }

    /// The synchronous form of `get_nominal_dynamic_settings`.
    fn get_settings(
        is_incognito: bool,
        device: &dyn QuotaDeviceInfoHelper,
        features: &FeatureList,
    ) -> Option<QuotaSettings> {
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        get_nominal_dynamic_settings(
            &profile_path(),
            is_incognito,
            device,
            features,
            &TestRandom(Cell::new(7)),
            Box::new(move |settings| *sink.borrow_mut() = Some(settings)),
        );
        let settings = *result.borrow();
        settings.flatten()
    }

    fn enable_params(params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&K_STORAGE_QUOTA_SETTINGS, true);
        for (name, value) in params {
            features.set_param(&K_STORAGE_QUOTA_SETTINGS, name, value);
        }
        features
    }

    #[test]
    fn default() {
        let device = mock(2000);
        let settings = get_settings(false, &device, &FeatureList::default());
        let settings = settings.expect("settings");
        // 1600 = 2000 * default PoolSizeRatio (0.8)
        assert_eq!(settings.pool_size, 1600);
        // 1200 = 1600 * default PerStorageKeyRatio (.75)
        assert_eq!(settings.per_storage_key_quota, 1200);
    }

    #[test]
    fn feature_params_with_large_fixed_quota() {
        let features = enable_params(&[
            ("MustRemainAvailableBytes", "500"),
            ("MustRemainAvailableRatio", "0.01"),
            ("PoolSizeBytes", "2000"),
            ("PoolSizeRatio", "0.8"),
            ("ShouldRemainAvailableBytes", "600"),
            ("ShouldRemainAvailableRatio", "0.1"),
        ]);
        let settings = get_settings(false, &mock(2000), &features).expect("settings");
        assert_eq!(settings.pool_size, 1600);
        assert_eq!(settings.must_remain_available, 20);
        assert_eq!(settings.should_remain_available, 200);
    }

    #[test]
    fn feature_params_with_small_fixed_quota() {
        let features = enable_params(&[
            ("MustRemainAvailableBytes", "5"),
            ("MustRemainAvailableRatio", "0.01"),
            ("PoolSizeBytes", "20"),
            ("PoolSizeRatio", "0.8"),
            ("ShouldRemainAvailableBytes", "60"),
            ("ShouldRemainAvailableRatio", "0.1"),
        ]);
        let settings = get_settings(false, &mock(2000), &features).expect("settings");
        assert_eq!(settings.pool_size, 20);
        assert_eq!(settings.must_remain_available, 5);
        assert_eq!(settings.should_remain_available, 60);
    }

    #[test]
    fn feature_params_without_fixed_quota() {
        let features = enable_params(&[
            ("MustRemainAvailableRatio", "0.01"),
            ("PoolSizeRatio", "0.8"),
            ("ShouldRemainAvailableRatio", "0.1"),
        ]);
        let settings = get_settings(false, &mock(2000), &features).expect("settings");
        assert_eq!(settings.pool_size, 1600);
        assert_eq!(settings.must_remain_available, 20);
        assert_eq!(settings.should_remain_available, 200);
    }

    fn incognito_test(physical_memory: u64) {
        let device = MockQuotaDeviceInfoHelper {
            total_disk: None,
            physical_memory,
            physical_memory_calls: Cell::new(0),
        };
        let settings = get_settings(true, &device, &FeatureList::default()).expect("settings");
        // The memory is queried once.
        assert_eq!(device.physical_memory_calls.get(), 1);
        let pool_size = u64::try_from(settings.pool_size).expect("non-negative pool");
        assert!(
            physical_memory as f64 * incognito_quota_ratio_lower_bound_for_testing()
                <= pool_size as f64
        );
        assert!(
            physical_memory as f64 * incognito_quota_ratio_upper_bound_for_testing()
                >= pool_size as f64
        );
    }

    #[test]
    fn incognito_dynamic_quota_low_physical_memory() {
        incognito_test(K_LOW_PHYSICAL_MEMORY);
    }

    #[test]
    fn incognito_dynamic_quota_high_physical_memory() {
        incognito_test(K_HIGH_PHYSICAL_MEMORY);
    }

    #[test]
    fn unknown_disk_size_gives_no_settings() {
        let device = MockQuotaDeviceInfoHelper {
            total_disk: None,
            physical_memory: 0,
            physical_memory_calls: Cell::new(0),
        };
        assert_eq!(get_settings(false, &device, &FeatureList::default()), None);
    }

    #[test]
    fn hard_coded_settings_are_derived_from_the_quota() {
        assert_eq!(
            get_hard_coded_settings(10),
            QuotaSettings::new(50, 10, 10, 10)
        );
    }

    #[test]
    fn randomize_by_percentage_stays_in_range() {
        let rng = TestRandom(Cell::new(3));
        for _ in 0..100 {
            let value = randomize_by_percentage(1000, 10.0, &rng).expect("in range");
            assert!((900..=1100).contains(&value), "{value}");
        }
        assert_eq!(randomize_by_percentage(0, 100.0, &rng), Some(0));
        assert_eq!(randomize_by_percentage(100, 0.0, &rng), Some(100));
        assert_eq!(randomize_by_percentage(100, -1.0, &rng), None);
    }

    #[test]
    fn feature_is_enabled_only_when_set() {
        let mut features = FeatureList::default();
        let feature: &Feature = &K_STORAGE_QUOTA_SETTINGS;
        assert!(!features.is_enabled(feature));
        features.set_enabled(feature, true);
        assert!(features.is_enabled(feature));
    }
}
