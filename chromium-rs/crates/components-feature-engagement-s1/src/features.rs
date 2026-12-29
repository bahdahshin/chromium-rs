// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The mobile promos on desktop, from
//! `components/desktop_to_mobile_promos/features.h` and `features.cc`.
//!
//! The C++ functions read the global `base::FeatureList`. Here each function
//! takes the `FeatureList` to read as its first argument.

use std::collections::BTreeSet;

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

use crate::promos_types::BubbleType;

/// `MobilePromoOnDesktopPromoType`: the promo types of `kMobilePromoOnDesktop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MobilePromoOnDesktopPromoType {
    /// All types of promos are enabled for the device. Also the minimum value.
    AllPromos = 0,
    LensPromo = 1,
    EsbPromo = 2,
    AutofillPromo = 3,
    TabGroups = 4,
    PriceTracking = 5,
    Safety = 6,
}

impl MobilePromoOnDesktopPromoType {
    /// `MobilePromoOnDesktopPromoType::kMinValue`, the same as `AllPromos`.
    pub const MIN_VALUE: MobilePromoOnDesktopPromoType = MobilePromoOnDesktopPromoType::AllPromos;
    /// `MobilePromoOnDesktopPromoType::kMaxValue`.
    pub const MAX_VALUE: MobilePromoOnDesktopPromoType = MobilePromoOnDesktopPromoType::Safety;
}

/// `MobilePromoOnDesktopPromoTypeSet`: a set of promo types. The C++ `EnumSet`
/// is a `BTreeSet` here.
pub type MobilePromoOnDesktopPromoTypeSet = BTreeSet<MobilePromoOnDesktopPromoType>;

/// `IOSPromoBubbleForceType`: the forced promo type of
/// `kMobilePromoOnDesktopForcePromoType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum IOSPromoBubbleForceType {
    QRCode = 0,
    Reminder = 1,
    NoOverride = 2,
}

/// `MobileNTPPromoOnDesktopVariation`: the variations of `kMobileNTPPromoOnDesktop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MobileNTPPromoOnDesktopVariation {
    General = 0,
    Passwords = 1,
    All = 2,
}

/// `sync_preferences::features::kEnableCrossDevicePrefTracker`. Its definition is
/// in `components/sync_preferences/features.cc`, which no crate ports, so it is
/// defined here. It is off by default on Linux and ChromeOS.
pub const ENABLE_CROSS_DEVICE_PREF_TRACKER: Feature = Feature {
    name: "EnableCrossDevicePrefTracker",
    enabled_by_default: false,
};

/// `kMobilePromoOnDesktopWithReminder`.
pub const MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER: Feature = Feature {
    name: "MobilePromoOnDesktopWithReminder",
    enabled_by_default: false,
};
/// `kMobilePromoOnDesktopWithReminderWave1`.
pub const MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1: Feature = Feature {
    name: "MobilePromoOnDesktopWithReminderWave1",
    enabled_by_default: false,
};
/// `kMobilePromoOnDesktopWithReminderWave2`.
pub const MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE2: Feature = Feature {
    name: "MobilePromoOnDesktopWithReminderWave2",
    enabled_by_default: false,
};
/// `kMobilePromoOnDesktopRecordActiveDays`.
pub const MOBILE_PROMO_ON_DESKTOP_RECORD_ACTIVE_DAYS: Feature = Feature {
    name: "MobilePromoOnDesktopRecordActiveDays",
    enabled_by_default: true,
};
/// `kMobilePromoOnDesktopWithQRCode`.
pub const MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE: Feature = Feature {
    name: "MobilePromoOnDesktopWithQRCode",
    enabled_by_default: false,
};
/// `kMobilePromoOnDesktopWithQRCodeWave1`.
pub const MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE1: Feature = Feature {
    name: "MobilePromoOnDesktopWithQRCodeWave1",
    enabled_by_default: false,
};
/// `kMobilePromoOnDesktopWithQRCodeWave2`.
pub const MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE2: Feature = Feature {
    name: "MobilePromoOnDesktopWithQRCodeWave2",
    enabled_by_default: false,
};
/// `kMobilePromoOnDesktopForcePromoType`.
pub const MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE: Feature = Feature {
    name: "MobilePromoOnDesktopForcePromoType",
    enabled_by_default: false,
};
/// `kMobileNTPPromoOnDesktop`.
pub const MOBILE_NTP_PROMO_ON_DESKTOP: Feature = Feature {
    name: "MobileNTPPromoOnDesktop",
    enabled_by_default: false,
};

/// `kMobilePromoOnDesktopPromoTypeParam`.
pub const MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM: &str = "mobile_promo_on_desktop_promo_type";
/// `kMobilePromoOnDesktopNotificationParam`.
pub const MOBILE_PROMO_ON_DESKTOP_NOTIFICATION_PARAM: &str = "mobile_promo_on_desktop_notification";
/// `kMobilePromoOnDesktopForcePromoTypeParam`. The name has no underscore before
/// "force", as in the C++.
pub const MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE_PARAM: &str =
    "mobile_promo_on_desktopforce_force_promo_type";
/// `kMobileNTPPromoOnDesktopVariationParam`.
pub const MOBILE_NTP_PROMO_ON_DESKTOP_VARIATION_PARAM: &str =
    "mobile_ntp_promo_on_desktop_promo_type";

/// `MobilePromoOnDesktopEnabled()`: the pref tracker is on, and at least one of
/// the promo features is on.
pub fn mobile_promo_on_desktop_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_CROSS_DEVICE_PREF_TRACKER)
        && [
            &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER,
            &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE,
            &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE1,
            &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1,
            &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE2,
            &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE2,
        ]
        .iter()
        .any(|feature| features.is_enabled(feature))
}

/// `IsMobilePromoOnDesktopRecordActiveDaysEnabled()`.
pub fn is_mobile_promo_on_desktop_record_active_days_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MOBILE_PROMO_ON_DESKTOP_RECORD_ACTIVE_DAYS)
}

/// `MobilePromoOnDesktopTypeEnabled(type)`: true if `promo_type` is enabled for
/// either bubble.
pub fn mobile_promo_on_desktop_type_enabled(
    features: &FeatureList,
    promo_type: MobilePromoOnDesktopPromoType,
) -> bool {
    if !mobile_promo_on_desktop_enabled(features) {
        return false;
    }
    mobile_promo_on_desktop_type_enabled_for_bubble(features, promo_type, BubbleType::QRCode)
        || mobile_promo_on_desktop_type_enabled_for_bubble(
            features,
            promo_type,
            BubbleType::Reminder,
        )
}

/// `MobilePromoOnDesktopTypeEnabled(type, bubble_type)`. The feature for the
/// promo type and bubble is chosen, and its parameter lists the enabled promo
/// types. A missing parameter enables all promo types.
pub fn mobile_promo_on_desktop_type_enabled_for_bubble(
    features: &FeatureList,
    promo_type: MobilePromoOnDesktopPromoType,
    bubble_type: BubbleType,
) -> bool {
    let is_qr_code = bubble_type == BubbleType::QRCode;
    let feature: &Feature = match promo_type {
        MobilePromoOnDesktopPromoType::EsbPromo
        | MobilePromoOnDesktopPromoType::AutofillPromo
        | MobilePromoOnDesktopPromoType::AllPromos => {
            if is_qr_code {
                &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE
            } else {
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER
            }
        }
        MobilePromoOnDesktopPromoType::LensPromo
        | MobilePromoOnDesktopPromoType::TabGroups
        | MobilePromoOnDesktopPromoType::PriceTracking => {
            if is_qr_code {
                &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE1
            } else {
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1
            }
        }
        MobilePromoOnDesktopPromoType::Safety => {
            if is_qr_code {
                &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE2
            } else {
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE2
            }
        }
    };
    if !features.is_enabled(&ENABLE_CROSS_DEVICE_PREF_TRACKER) || !features.is_enabled(feature) {
        return false;
    }
    // An unset parameter, or one that is read while the feature is off, is empty.
    let param_value = features
        .param(feature, MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM)
        .unwrap_or("");
    if param_value.is_empty() {
        // Defaults to all promos when no parameter is set.
        return true;
    }
    // A comma-separated list. Each item is trimmed of ASCII whitespace, and empty
    // items are skipped. An item that is not an integer enables nothing.
    param_value
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|item| !item.is_empty())
        .filter_map(|item| item.parse::<i32>().ok())
        .any(|enabled| {
            enabled == MobilePromoOnDesktopPromoType::AllPromos as i32
                || enabled == promo_type as i32
        })
}

/// Trims the ASCII whitespace of both ends, as `base::TRIM_WHITESPACE` does for
/// `std::string`.
fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{000b}' | '\u{000c}' | '\r'))
}

/// `IsMobilePromoOnDesktopNotificationsEnabled()`: true if the notification
/// parameter is set to true for one of the reminder features.
pub fn is_mobile_promo_on_desktop_notifications_enabled(features: &FeatureList) -> bool {
    [
        &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER,
        &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1,
        &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE2,
    ]
    .iter()
    .into_iter()
    .any(|feature| {
        FeatureParam {
            feature,
            name: MOBILE_PROMO_ON_DESKTOP_NOTIFICATION_PARAM,
            default: false,
        }
        .get(features)
    })
}

/// `GetMobilePromoOnDesktopForcePromoType()`. The C++ casts any integer to the
/// enum. Here an integer that is not a listed value gives `None`, and no case
/// of the C++ `switch` matches it either.
pub fn get_mobile_promo_on_desktop_force_promo_type(
    features: &FeatureList,
) -> Option<IOSPromoBubbleForceType> {
    if !features.is_enabled(&MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE) {
        return Some(IOSPromoBubbleForceType::NoOverride);
    }
    let value = FeatureParam {
        feature: &MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE,
        name: MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE_PARAM,
        default: IOSPromoBubbleForceType::Reminder as i32,
    }
    .get(features);
    match value {
        0 => Some(IOSPromoBubbleForceType::QRCode),
        1 => Some(IOSPromoBubbleForceType::Reminder),
        2 => Some(IOSPromoBubbleForceType::NoOverride),
        _ => None,
    }
}

/// `IsMobileNTPPromoOnDesktopEnabled()`.
pub fn is_mobile_ntp_promo_on_desktop_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MOBILE_NTP_PROMO_ON_DESKTOP)
}

/// `IsMobileNTPPromoOnDesktopVariationEnabled(variation)`. The parameter is the
/// enabled variation, and `All` (the default) enables every variation.
pub fn is_mobile_ntp_promo_on_desktop_variation_enabled(
    features: &FeatureList,
    variation: MobileNTPPromoOnDesktopVariation,
) -> bool {
    if !is_mobile_ntp_promo_on_desktop_enabled(features) {
        return false;
    }
    let enabled_variation = FeatureParam {
        feature: &MOBILE_NTP_PROMO_ON_DESKTOP,
        name: MOBILE_NTP_PROMO_ON_DESKTOP_VARIATION_PARAM,
        default: MobileNTPPromoOnDesktopVariation::All as i32,
    }
    .get(features);
    enabled_variation == MobileNTPPromoOnDesktopVariation::All as i32
        || enabled_variation == variation as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The feature list of the C++ fixture: the pref tracker is on, and the
    /// given features are on with their parameters.
    fn features_with(enabled: &[&Feature], params: &[(&Feature, &str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_CROSS_DEVICE_PREF_TRACKER, true);
        for feature in enabled {
            features.set_enabled(feature, true);
        }
        for (feature, name, value) in params {
            features.set_param(feature, name, value);
        }
        features
    }

    #[test]
    fn default_all_promos() {
        let features = features_with(
            &[
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER,
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1,
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE2,
            ],
            &[],
        );
        // No param set -> All promos enabled.
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::LensPromo
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::EsbPromo
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::AutofillPromo
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::PriceTracking
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::TabGroups
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::Safety
        ));
    }

    #[test]
    fn single_integer() {
        let features = features_with(
            &[&MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1],
            // kLensPromo = 1
            &[(
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER_WAVE1,
                MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM,
                "1",
            )],
        );
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::LensPromo
        ));
        assert!(!mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::PriceTracking
        ));
        assert!(!mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::TabGroups
        ));
    }

    #[test]
    fn wave2_single_integer() {
        let features = features_with(
            &[&MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE2],
            // kSafety = 6
            &[(
                &MOBILE_PROMO_ON_DESKTOP_WITH_QR_CODE_WAVE2,
                MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM,
                "6",
            )],
        );
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::Safety
        ));
    }

    #[test]
    fn comma_separated_list() {
        let features = features_with(
            &[&MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER],
            // ESB(2), Autofill(3)
            &[(
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER,
                MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM,
                "2,3",
            )],
        );
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::EsbPromo
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::AutofillPromo
        ));
    }

    #[test]
    fn comma_separated_list_with_whitespace() {
        let features = features_with(
            &[&MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER],
            &[(
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER,
                MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM,
                " 2 , 3 ",
            )],
        );
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::EsbPromo
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::AutofillPromo
        ));
    }

    #[test]
    fn list_with_zero() {
        let features = features_with(
            &[&MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER],
            // 0 = All
            &[(
                &MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER,
                MOBILE_PROMO_ON_DESKTOP_PROMO_TYPE_PARAM,
                "0,2",
            )],
        );
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::EsbPromo
        ));
        assert!(mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::AutofillPromo
        ));
    }

    #[test]
    fn nothing_enabled_without_pref_tracker() {
        let mut features = FeatureList::default();
        features.set_enabled(&MOBILE_PROMO_ON_DESKTOP_WITH_REMINDER, true);
        assert!(!mobile_promo_on_desktop_enabled(&features));
        assert!(!mobile_promo_on_desktop_type_enabled(
            &features,
            MobilePromoOnDesktopPromoType::Safety
        ));
    }

    #[test]
    fn force_promo_type_defaults() {
        // Off: no override.
        let features = FeatureList::default();
        assert_eq!(
            get_mobile_promo_on_desktop_force_promo_type(&features),
            Some(IOSPromoBubbleForceType::NoOverride)
        );
        // On with no parameter: the reminder, which is kReminder = 1.
        let mut features = FeatureList::default();
        features.set_enabled(&MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE, true);
        assert_eq!(
            get_mobile_promo_on_desktop_force_promo_type(&features),
            Some(IOSPromoBubbleForceType::Reminder)
        );
        features.set_param(
            &MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE,
            MOBILE_PROMO_ON_DESKTOP_FORCE_PROMO_TYPE_PARAM,
            "7",
        );
        assert_eq!(
            get_mobile_promo_on_desktop_force_promo_type(&features),
            None
        );
    }

    #[test]
    fn ntp_variation_defaults_to_all() {
        let mut features = FeatureList::default();
        features.set_enabled(&MOBILE_NTP_PROMO_ON_DESKTOP, true);
        assert!(is_mobile_ntp_promo_on_desktop_variation_enabled(
            &features,
            MobileNTPPromoOnDesktopVariation::General
        ));
        assert!(is_mobile_ntp_promo_on_desktop_variation_enabled(
            &features,
            MobileNTPPromoOnDesktopVariation::Passwords
        ));
        features.set_param(
            &MOBILE_NTP_PROMO_ON_DESKTOP,
            MOBILE_NTP_PROMO_ON_DESKTOP_VARIATION_PARAM,
            "1",
        );
        assert!(!is_mobile_ntp_promo_on_desktop_variation_enabled(
            &features,
            MobileNTPPromoOnDesktopVariation::General
        ));
        assert!(is_mobile_ntp_promo_on_desktop_variation_enabled(
            &features,
            MobileNTPPromoOnDesktopVariation::Passwords
        ));
    }
}
