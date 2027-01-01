// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safety_check/features.h` and `features.cc`: the Safety Hub
//! feature and its parameters.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `safety_check::features::kSafetyHub`.
pub static SAFETY_HUB: Feature = Feature {
    name: "SafetyHub",
    enabled_by_default: true,
};

/// `kBackgroundPasswordCheckInterval`: time between automated runs of the
/// password check.
pub static BACKGROUND_PASSWORD_CHECK_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "background-password-check-interval",
    default: TimeDelta::from_days(2),
};

/// `kPasswordCheckOverdueInterval`: when the password check did not run at its
/// scheduled time, it is scheduled within this time frame.
pub static PASSWORD_CHECK_OVERDUE_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-overdue-interval",
    default: TimeDelta::from_hours(4),
};

/// `kPasswordCheckMonWeight`: weight to randomly schedule for Mondays.
pub static PASSWORD_CHECK_MON_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-mon-weight",
    default: 5,
};

/// `kPasswordCheckTueWeight`: weight to randomly schedule for Tuesdays.
pub static PASSWORD_CHECK_TUE_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-tue-weight",
    default: 9,
};

/// `kPasswordCheckWedWeight`: weight to randomly schedule for Wednesdays.
pub static PASSWORD_CHECK_WED_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-wed-weight",
    default: 9,
};

/// `kPasswordCheckThuWeight`: weight to randomly schedule for Thursdays.
pub static PASSWORD_CHECK_THU_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-thu-weight",
    default: 9,
};

/// `kPasswordCheckFriWeight`: weight to randomly schedule for Fridays.
pub static PASSWORD_CHECK_FRI_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-fri-weight",
    default: 9,
};

/// `kPasswordCheckSatWeight`: weight to randomly schedule for Saturdays.
pub static PASSWORD_CHECK_SAT_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-sat-weight",
    default: 9,
};

/// `kPasswordCheckSunWeight`: weight to randomly schedule for Sundays.
pub static PASSWORD_CHECK_SUN_WEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &SAFETY_HUB,
    name: "password-check-sun-weight",
    default: 9,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&SAFETY_HUB));
        assert_eq!(SAFETY_HUB.name, "SafetyHub");
        assert_eq!(
            BACKGROUND_PASSWORD_CHECK_INTERVAL.get(&features),
            TimeDelta::from_days(2)
        );
        assert_eq!(
            PASSWORD_CHECK_OVERDUE_INTERVAL.get(&features),
            TimeDelta::from_hours(4)
        );
        assert_eq!(PASSWORD_CHECK_MON_WEIGHT.get(&features), 5);
        assert_eq!(PASSWORD_CHECK_TUE_WEIGHT.get(&features), 9);
        assert_eq!(PASSWORD_CHECK_SUN_WEIGHT.get(&features), 9);
    }
}
