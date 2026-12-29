// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/commerce_feature_list.{h,cc}`.
//!
//! The C++ names `kName` are `NAME` here. A feature's name is the stringified
//! identifier of `BASE_FEATURE`, as in C++. The Linux and ChromeOS side is
//! ported. The Android and iOS parts are not (see `lib.rs`).
//!
//! The C++ reads three process globals: the feature list, the heuristics
//! singleton and the RE2 patterns. Here they are passed in through [`Context`]
//! or as arguments.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;
use components_optimization_guide_s1::commerce_pref_names::SHOPPING_LIST_ENABLED_PREF_NAME;
use components_prefs_s2::pref_service::PrefService;
use url_s2::gurl::GURL;

use crate::commerce_heuristics::CommerceHeuristicsData;
use crate::re2::{Re2Engine, Re2Pattern};

/// Stand-in for `components/search/ntp_features.h`: the feature and the
/// parameters that this file uses, with the values of `ntp_features.cc`.
pub mod ntp_features {
    use chromium_base::feature::Feature;

    /// `ntp_features::kNtpChromeCartModule`. Enabled except on Android.
    pub const NTP_CHROME_CART_MODULE: Feature = Feature {
        name: "kNtpChromeCartModule",
        enabled_by_default: true,
    };
    pub const NTP_CHROME_CART_MODULE_DATA_PARAM: &str = "NtpChromeCartModuleDataParam";
    pub const NTP_CHROME_CART_MODULE_ABANDONED_CART_DISCOUNT_PARAM: &str =
        "NtpChromeCartModuleAbandonedCartDiscountParam";
}

/// `DiscountDialogAutoPopupBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscountDialogAutoPopupBehavior {
    /// Only popup for the first time.
    AutoPopupOnce = 0,
    AlwaysAutoPopup = 1,
    NoAutoPopup = 2,
}

/// What the functions below read from the process state of the C++ code.
pub struct Context<'a> {
    pub features: &'a FeatureList,
    pub heuristics: &'a CommerceHeuristicsData,
    pub re2: &'a dyn Re2Engine,
}

pub const COMMERCE_ALLOW_LOCAL_IMAGES: Feature = Feature {
    name: "kCommerceAllowLocalImages",
    enabled_by_default: false,
};
pub const COMMERCE_ALLOW_ON_DEMAND_BOOKMARK_UPDATES: Feature = Feature {
    name: "kCommerceAllowOnDemandBookmarkUpdates",
    enabled_by_default: true,
};
pub const COMMERCE_MERCHANT_VIEWER: Feature = Feature {
    name: "kCommerceMerchantViewer",
    enabled_by_default: false,
};
pub const DELETE_ALL_MERCHANTS_ON_CLEAR_BROWSING_HISTORY: FeatureParam<bool> = FeatureParam {
    feature: &COMMERCE_MERCHANT_VIEWER,
    name: "delete_all_merchants_on_clear_history",
    default: false,
};

pub const PRICE_ANNOTATIONS: Feature = Feature {
    name: "kPriceAnnotations",
    enabled_by_default: false,
};

/// Feature flag for Price Insights.
pub const PRICE_INSIGHTS: Feature = Feature {
    name: "kPriceInsights",
    enabled_by_default: false,
};
pub const PRICE_INSIGHTS_DELAY_CHIP_PARAM: &str = "price-inishgts-delay-chip";
pub const PRICE_INSIGHTS_DELAY_CHIP: FeatureParam<bool> = FeatureParam {
    feature: &PRICE_INSIGHTS,
    name: PRICE_INSIGHTS_DELAY_CHIP_PARAM,
    default: false,
};
pub const PRICE_INSIGHTS_CHIP_LABEL_EXPAND_ON_HIGH_PRICE_PARAM: &str = "chip-expand-on-high-price";
pub const PRICE_INSIGHTS_CHIP_LABEL_EXPAND_ON_HIGH_PRICE: FeatureParam<bool> = FeatureParam {
    feature: &PRICE_INSIGHTS,
    name: PRICE_INSIGHTS_CHIP_LABEL_EXPAND_ON_HIGH_PRICE_PARAM,
    default: false,
};
pub const PRICE_INSIGHTS_SHOW_FEEDBACK_PARAM: &str = "price-insights-show-feedback";
pub const PRICE_INSIGHTS_SHOW_FEEDBACK: FeatureParam<bool> = FeatureParam {
    feature: &PRICE_INSIGHTS,
    name: PRICE_INSIGHTS_SHOW_FEEDBACK_PARAM,
    default: true,
};
pub const PRICE_INSIGHTS_USE_CACHE_PARAM: &str = "price-insights-use-cache";
pub const PRICE_INSIGHTS_USE_CACHE: FeatureParam<bool> = FeatureParam {
    feature: &PRICE_INSIGHTS,
    name: PRICE_INSIGHTS_USE_CACHE_PARAM,
    default: true,
};
pub const TAB_RESUMPTION_SHOP_CARD: Feature = Feature {
    name: "kTabResumptionShopCard",
    enabled_by_default: false,
};

pub const SHOPPING_LIST: Feature = Feature {
    name: "kShoppingList",
    enabled_by_default: false,
};
pub const PRICE_TRACKING_SUBSCRIPTION_SERVICE_LOCALE_KEY: Feature = Feature {
    name: "kPriceTrackingSubscriptionServiceLocaleKey",
    enabled_by_default: true,
};
pub const SHOPPING_PAGE_TYPES: Feature = Feature {
    name: "kShoppingPageTypes",
    enabled_by_default: false,
};
pub const SHOPPING_PDP_METRICS: Feature = Feature {
    name: "kShoppingPDPMetrics",
    enabled_by_default: false,
};
pub const SUBSCRIPTIONS_API: Feature = Feature {
    name: "kSubscriptionsApi",
    enabled_by_default: false,
};

/// Feature flag for detecting out of stock product, showing the user a
/// notification, and allowing the user to subscribe to in stock notifications.
pub const IN_STOCK_NOTIFICATION: Feature = Feature {
    name: "kInStockNotification",
    enabled_by_default: false,
};

/// Feature flag for showing discounts on checkout autofill.
pub const DISCOUNT_AUTOFILL: Feature = Feature {
    name: "kDiscountAutofill",
    enabled_by_default: false,
};

/// Feature flag for Discounts on navigation.
pub const ENABLE_DISCOUNT_INFO_API: Feature = Feature {
    name: "kEnableDiscountInfoApi",
    enabled_by_default: false,
};
pub const DISCOUNT_DIALOG_AUTO_POPUP_BEHAVIOR_SETTING: Feature = Feature {
    name: "kDiscountDialogAutoPopupBehaviorSetting",
    enabled_by_default: true,
};
pub const DISCOUNT_DIALOG_AUTO_POPUP_COUNTERFACTUAL: Feature = Feature {
    name: "kDiscountDialogAutoPopupCounterfactual",
    enabled_by_default: false,
};
pub const HISTORY_CLUSTERS_BEHAVIOR_PARAM: &str = "history-cluster-behavior";
pub const HISTORY_CLUSTERS_BEHAVIOR: FeatureParam<i32> = FeatureParam {
    feature: &DISCOUNT_DIALOG_AUTO_POPUP_BEHAVIOR_SETTING,
    name: HISTORY_CLUSTERS_BEHAVIOR_PARAM,
    default: 1,
};
pub const MERCHANT_WIDE_BEHAVIOR_PARAM: &str = "merchant-wide-behavior";
pub const MERCHANT_WIDE_BEHAVIOR: FeatureParam<i32> = FeatureParam {
    feature: &DISCOUNT_DIALOG_AUTO_POPUP_BEHAVIOR_SETTING,
    name: MERCHANT_WIDE_BEHAVIOR_PARAM,
    default: 2,
};
pub const NON_MERCHANT_WIDE_BEHAVIOR_PARAM: &str = "non-merchant-wide-behavior";
pub const NON_MERCHANT_WIDE_BEHAVIOR: FeatureParam<i32> = FeatureParam {
    feature: &DISCOUNT_DIALOG_AUTO_POPUP_BEHAVIOR_SETTING,
    name: NON_MERCHANT_WIDE_BEHAVIOR_PARAM,
    default: 0,
};
pub const DISCOUNT_ON_SHOPPY_PAGE_PARAM: &str = "discount-on-shoppy-page";
/// Enabled on Linux, as in C++.
pub const DISCOUNT_ON_SHOPPY_PAGE: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_DISCOUNT_INFO_API,
    name: DISCOUNT_ON_SHOPPY_PAGE_PARAM,
    default: true,
};

pub const DISCOUNTS_UI_REFACTOR: Feature = Feature {
    name: "kDiscountsUiRefactor",
    enabled_by_default: false,
};

/// Shopping list update interval.
pub const SHOPPING_LIST_BOOKMARKPDATE_INTERVAL_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SHOPPING_LIST,
    name: "shopping-list-bookmark-update-interval",
    default: TimeDelta::from_hours(6),
};

/// Shopping list revert page action icon on failure.
pub const REVERT_ICON_ON_FAILURE_PARAM: &str = "shopping-list-revert-page-action-icon-on-failure";
pub const REVERT_ICON_ON_FAILURE: FeatureParam<bool> = FeatureParam {
    feature: &SHOPPING_LIST,
    name: REVERT_ICON_ON_FAILURE_PARAM,
    default: false,
};

/// Feature parameters for ChromeCart on Desktop.
pub const DISCOUNT_FETCH_DELAY_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ntp_features::NTP_CHROME_CART_MODULE,
    name: "discount-fetch-delay",
    default: TimeDelta::from_hours(6),
};

// The heuristics of cart pages are from top 100 US shopping domains.
// https://colab.corp.google.com/drive/1fTGE_SQw_8OG4ubzQvWcBuyHEhlQ-pwQ?usp=sharing
pub const CART_PATTERN: FeatureParam<&'static str> = FeatureParam {
    feature: &ntp_features::NTP_CHROME_CART_MODULE,
    name: "cart-pattern",
    default: concat!(
        "(^https?://cart\\.)",
        "|",
        "(/(",
        "(((my|co|shopping|view)[-_]?)?(cart|bag)(view|display)?)",
        "|",
        "(checkout/([^/]+/)?(basket|bag))",
        "|",
        "(checkoutcart(display)?view)",
        "|",
        "(bundles/shop)",
        "|",
        "((ajax)?orderitemdisplay(view)?)",
        "|",
        "(cart-show)",
        ")(/|\\.|$))"
    ),
};

pub const CART_PATTERN_MAPPING: FeatureParam<&'static str> = FeatureParam {
    feature: &ntp_features::NTP_CHROME_CART_MODULE,
    name: "cart-pattern-mapping",
    // Empty JSON string.
    default: "",
};

pub const CHECKOUT_PATTERN: FeatureParam<&'static str> = FeatureParam {
    feature: &ntp_features::NTP_CHROME_CART_MODULE,
    name: "checkout-pattern",
    default: concat!(
        "/(",
        "(",
        "(",
        "(begin|billing|cart|payment|start|review|final|order|secure|new)",
        "[-_]?",
        ")?",
        "(checkout|chkout)(s)?",
        "([-_]?(begin|billing|cart|payment|start|review))?",
        ")",
        "|",
        "(\\w+(checkout|chkout)(s)?)",
        ")(#|/|\\.|$|\\?)"
    ),
};

pub const CHECKOUT_PATTERN_MAPPING: FeatureParam<&'static str> = FeatureParam {
    feature: &ntp_features::NTP_CHROME_CART_MODULE,
    name: "checkout-pattern-mapping",
    // Empty JSON string.
    default: "",
};

/// `kRulePartnerMerchantPattern`. The default regex does not match anything.
pub const RULE_PARTNER_MERCHANT_PATTERN: FeatureParam<&'static str> = FeatureParam {
    feature: &ntp_features::NTP_CHROME_CART_MODULE,
    name: "partner-merchant-pattern",
    default: r"\b\B",
};

/// The locales that are allowed in one country.
type AllowedLocales = &'static [&'static str];
/// The countries that are allowed for one feature, with their locales.
type AllowedCountries = &'static [(&'static str, AllowedLocales)];

/// The allowed countries and locales of each feature, as the C++ map
/// `GetAllowedCountryToLocaleMap()`, keyed by feature name. The Android and iOS
/// entries are not here. Countries and locales are lower case.
pub fn allowed_country_to_locale_map() -> &'static [(&'static str, AllowedCountries)] {
    &[
        ("kEnableDiscountInfoApi", &[("us", &["en-us"])]),
        ("kNtpChromeCartModule", &[("us", &["en-us"])]),
        ("kPriceInsights", &[("us", &["en-us"])]),
        ("kShoppingList", &[("us", &["en-us"])]),
        ("kShoppingPageTypes", &[("us", &["en-us"])]),
        ("kShoppingPDPMetrics", &[("us", &["en-us"])]),
        (
            "kSubscriptionsApi",
            &[
                ("us", &["en", "en-gb", "en-us"]),
                ("au", &["en", "en-au", "en-gb", "en-us"]),
                ("ca", &["en", "en-ca", "en-gb", "en-us"]),
                ("in", &["en", "en-gb", "en-in", "en-us"]),
                ("jp", &["ja", "ja-jp"]),
            ],
        ),
        ("kDiscountAutofill", &[]),
    ]
}

/// `GetRulePartnerMerchantPattern()`. On a non-Android platform the component
/// pattern is used when the feature parameter has its default value. Otherwise
/// the feature parameter is used, case insensitive.
///
/// Difference from the C++: the C++ builds the RE2 once, on first use, and keeps
/// it for the process. This returns the pattern on each call.
pub fn rule_partner_merchant_pattern(ctx: &Context<'_>) -> Re2Pattern {
    if let Some(from_component) = &ctx.heuristics.rule_discount_partner_merchant_pattern {
        if RULE_PARTNER_MERCHANT_PATTERN.get_string(ctx.features)
            == RULE_PARTNER_MERCHANT_PATTERN.default
        {
            return from_component.clone();
        }
    }
    Re2Pattern {
        source: RULE_PARTNER_MERCHANT_PATTERN.get_string(ctx.features),
        case_sensitive: false,
    }
}

/// `IsPartnerMerchant`: a partner merchant of any type of discount.
pub fn is_partner_merchant(ctx: &Context<'_>, url: &GURL) -> bool {
    is_coupon_discount_partner_merchant(ctx, url) || is_rule_discount_partner_merchant(ctx, url)
}

/// `IsRuleDiscountPartnerMerchant`.
pub fn is_rule_discount_partner_merchant(ctx: &Context<'_>, url: &GURL) -> bool {
    ctx.re2
        .partial_match(url.spec(), &rule_partner_merchant_pattern(ctx))
}

/// `IsCouponDiscountPartnerMerchant`. False when the component has no pattern.
pub fn is_coupon_discount_partner_merchant(ctx: &Context<'_>, url: &GURL) -> bool {
    match &ctx.heuristics.coupon_discount_partner_merchant_pattern {
        Some(pattern) => ctx.re2.partial_match(url.spec(), pattern),
        None => false,
    }
}

/// `IsCartDiscountFeatureEnabled`.
pub fn is_cart_discount_feature_enabled(features: &FeatureList) -> bool {
    FeatureParam {
        feature: &ntp_features::NTP_CHROME_CART_MODULE,
        name: ntp_features::NTP_CHROME_CART_MODULE_ABANDONED_CART_DISCOUNT_PARAM,
        default: false,
    }
    .get(features)
}

/// `IsFakeDataEnabled`: the data parameter is `"fake"`.
pub fn is_fake_data_enabled(features: &FeatureList) -> bool {
    features
        .param(
            &ntp_features::NTP_CHROME_CART_MODULE,
            ntp_features::NTP_CHROME_CART_MODULE_DATA_PARAM,
        )
        .unwrap_or("")
        == "fake"
}

/// `IsShoppingListAllowedForEnterprise`. Allowed unless the preference is
/// managed and off.
pub fn is_shopping_list_allowed_for_enterprise(prefs: &PrefService) -> bool {
    prefs.get_boolean(SHOPPING_LIST_ENABLED_PREF_NAME)
        || !prefs.is_managed_preference(SHOPPING_LIST_ENABLED_PREF_NAME)
}

/// `IsEnabledForCountryAndLocale`. Compares the country and locale in lower
/// case, ASCII only.
pub fn is_enabled_for_country_and_locale(feature: &Feature, country: &str, locale: &str) -> bool {
    let Some(entry) = allowed_country_to_locale_map()
        .iter()
        .find(|entry| entry.0 == feature.name)
    else {
        return false;
    };
    let country = country.to_ascii_lowercase();
    let Some(country_entry) = entry.1.iter().find(|entry| entry.0 == country) else {
        return false;
    };
    let locale = locale.to_ascii_lowercase();
    country_entry.1.iter().any(|allowed| *allowed == locale)
}

/// `IsRegionLockedFeatureEnabled`. `locale_tag` is `LanguageTag::tag_string()`.
pub fn is_region_locked_feature_enabled(
    features: &FeatureList,
    feature: &Feature,
    country_code: &str,
    locale_tag: &str,
) -> bool {
    // A feature with a server-side state uses that state, not the region map.
    if features.is_overridden(feature) {
        return features.is_enabled(feature);
    }
    let flag_enabled = features.is_enabled(feature);
    let region_launched = is_enabled_for_country_and_locale(feature, country_code, locale_tag);
    flag_enabled || region_launched
}

/// `GetDiscountFetchDelay`. The component value wins when the feature
/// parameter has its default value.
pub fn get_discount_fetch_delay(ctx: &Context<'_>) -> TimeDelta {
    if let Some(from_component) = ctx.heuristics.discount_fetch_delay {
        if DISCOUNT_FETCH_DELAY_PARAM.get(ctx.features) == DISCOUNT_FETCH_DELAY_PARAM.default {
            return from_component;
        }
    }
    DISCOUNT_FETCH_DELAY_PARAM.get(ctx.features)
}

/// `IsNoDiscountMerchant`. Matches the host of the URL. Without a component
/// pattern, every merchant has no discounts.
pub fn is_no_discount_merchant(ctx: &Context<'_>, url: &GURL) -> bool {
    match &ctx.heuristics.no_discount_merchant_pattern {
        None => true,
        Some(pattern) => ctx.re2.partial_match(url.host(), pattern),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use std::cell::RefCell;

    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use url_parse_s1::gurl;

    use super::*;
    use crate::commerce_heuristics::CommerceHeuristicsData;

    /// A literal substring engine. The patterns of these tests are plain words,
    /// so this matches as RE2 does. `\b\B` is also literal here and matches
    /// nothing in the URLs of the tests.
    struct LiteralRe2;

    impl Re2Engine for LiteralRe2 {
        fn partial_match(&self, text: &[u8], pattern: &Re2Pattern) -> bool {
            let fold = |bytes: &[u8]| -> Vec<u8> {
                if pattern.case_sensitive {
                    bytes.to_vec()
                } else {
                    bytes.to_ascii_lowercase()
                }
            };
            let needle = fold(pattern.source.as_bytes());
            if needle.is_empty() {
                return true;
            }
            let haystack = fold(text);
            haystack
                .windows(needle.len())
                .any(|window| window == needle.as_slice())
        }
    }

    /// Feature list with `NtpChromeCartModule` enabled and the given parameters.
    fn features_with_params(params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&ntp_features::NTP_CHROME_CART_MODULE, true);
        for (name, value) in params {
            features.set_param(&ntp_features::NTP_CHROME_CART_MODULE, name, value);
        }
        features
    }

    /// The parameters of `kRulePartnerMerchantParams` in the C++ test.
    fn rule_partner_merchant_params() -> FeatureList {
        features_with_params(&[
            ("partner-merchant-pattern", "foo"),
            ("discount-fetch-delay", "6h"),
        ])
    }

    /// The global heuristics JSON of the C++ test, as the values it gives.
    fn global_heuristics() -> CommerceHeuristicsData {
        let pattern = |source: &str| Re2Pattern {
            source: source.to_owned(),
            case_sensitive: false,
        };
        CommerceHeuristicsData {
            rule_discount_partner_merchant_pattern: Some(pattern("baz")),
            coupon_discount_partner_merchant_pattern: Some(pattern("qux")),
            no_discount_merchant_pattern: Some(pattern("corge")),
            discount_fetch_delay: Some(TimeDelta::from_hours(10)),
        }
    }

    #[test]
    fn test_rule_partner_merchant_from_feature_param() {
        let features = rule_partner_merchant_params();
        let heuristics = CommerceHeuristicsData::default();
        let ctx = Context {
            features: &features,
            heuristics: &heuristics,
            re2: &LiteralRe2,
        };

        assert!(is_rule_discount_partner_merchant(
            &ctx,
            &gurl("https://www.foo.com")
        ));
        assert!(!is_rule_discount_partner_merchant(
            &ctx,
            &gurl("https://www.bar.com")
        ));
    }

    #[test]
    fn test_rule_partner_merchant_from_component() {
        let features = FeatureList::default();
        let heuristics = global_heuristics();
        let ctx = Context {
            features: &features,
            heuristics: &heuristics,
            re2: &LiteralRe2,
        };

        assert!(is_rule_discount_partner_merchant(
            &ctx,
            &gurl("https://www.baz.com")
        ));
        assert!(!is_rule_discount_partner_merchant(
            &ctx,
            &gurl("https://www.qux.com")
        ));
        assert!(is_coupon_discount_partner_merchant(
            &ctx,
            &gurl("https://www.qux.com")
        ));
        assert!(!is_coupon_discount_partner_merchant(
            &ctx,
            &gurl("https://www.baz.com")
        ));
    }

    #[test]
    fn test_rule_partner_merchant_priority() {
        let features = rule_partner_merchant_params();
        let heuristics = global_heuristics();
        let ctx = Context {
            features: &features,
            heuristics: &heuristics,
            re2: &LiteralRe2,
        };

        assert!(is_rule_discount_partner_merchant(
            &ctx,
            &gurl("https://www.foo.com")
        ));
        assert!(!is_rule_discount_partner_merchant(
            &ctx,
            &gurl("https://www.baz.com")
        ));
    }

    #[test]
    fn test_get_discount_fetch_delay_from_feature_param() {
        let features = rule_partner_merchant_params();
        let heuristics = CommerceHeuristicsData::default();
        let ctx = Context {
            features: &features,
            heuristics: &heuristics,
            re2: &LiteralRe2,
        };

        assert_eq!(get_discount_fetch_delay(&ctx), TimeDelta::from_hours(6));
    }

    #[test]
    fn test_get_discount_fetch_delay_from_component() {
        let features = rule_partner_merchant_params();
        let heuristics = global_heuristics();
        let ctx = Context {
            features: &features,
            heuristics: &heuristics,
            re2: &LiteralRe2,
        };

        assert_eq!(get_discount_fetch_delay(&ctx), TimeDelta::from_hours(10));
    }

    #[test]
    fn test_no_discount_merchant() {
        let features = FeatureList::default();
        let heuristics = global_heuristics();
        let ctx = Context {
            features: &features,
            heuristics: &heuristics,
            re2: &LiteralRe2,
        };

        assert!(is_no_discount_merchant(
            &ctx,
            &gurl("https://www.corge.com")
        ));
        assert!(!is_no_discount_merchant(&ctx, &gurl("https://www.qux.com")));
        // Matching host only.
        assert!(!is_no_discount_merchant(
            &ctx,
            &gurl("https://www.qux.com/corge")
        ));
    }

    #[test]
    fn test_enabled_for_country_and_locale() {
        // The known success cases with different character cases.
        assert!(is_enabled_for_country_and_locale(
            &SHOPPING_PDP_METRICS,
            "US",
            "en-us"
        ));
        assert!(is_enabled_for_country_and_locale(
            &SHOPPING_PDP_METRICS,
            "us",
            "en-US"
        ));
        // Allowed country with a disallowed (fake) locale.
        assert!(!is_enabled_for_country_and_locale(
            &SHOPPING_PDP_METRICS,
            "us",
            "zz-zz"
        ));
        // Allowed locale in a disallowed (fake) country.
        assert!(!is_enabled_for_country_and_locale(
            &SHOPPING_PDP_METRICS,
            "zz",
            "en-us"
        ));
        // Empty values.
        assert!(!is_enabled_for_country_and_locale(
            &SHOPPING_PDP_METRICS,
            "",
            ""
        ));
    }

    /// A managed preference store that keeps its values in memory.
    #[derive(Default)]
    struct ManagedStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for ManagedStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl ManagedStore {
        fn set(&self, key: &str, value: Value) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }
    }

    /// A user preference store that keeps its values in memory and has no disk.
    #[derive(Default)]
    struct UserStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for UserStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for UserStore {
        fn set_value(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.values.borrow_mut().get_mut(key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for UserStore {
        fn read_only(&self) -> bool {
            false
        }
        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    #[test]
    fn test_is_shopping_list_enabled() {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            SHOPPING_LIST_ENABLED_PREF_NAME,
            Value::Bool(true),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let user = Rc::new(UserStore::default());
        let managed = Rc::new(ManagedStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(user.clone()));
        factory.set_managed_prefs(Some(managed.clone()));
        let prefs = factory.create(registry);

        assert!(is_shopping_list_allowed_for_enterprise(&prefs));

        // A user value that is not managed.
        prefs.set_boolean(SHOPPING_LIST_ENABLED_PREF_NAME, false);
        assert!(is_shopping_list_allowed_for_enterprise(&prefs));

        managed.set(SHOPPING_LIST_ENABLED_PREF_NAME, Value::Bool(true));
        assert!(is_shopping_list_allowed_for_enterprise(&prefs));

        managed.set(SHOPPING_LIST_ENABLED_PREF_NAME, Value::Bool(false));
        assert!(!is_shopping_list_allowed_for_enterprise(&prefs));
    }
}
