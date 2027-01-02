// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_info/core/features.{h,cc}`.
//!
//! The C++ `base::FeatureList::IsEnabled` reads the global feature list. Here
//! the feature list is passed to each function.
//!
//! `base::i18n::LanguageTag` is in no crate yet. [`LanguageTag`] keeps the tag
//! text, and gives the language subtag, which is all these features use.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `base::i18n::LanguageTag`: a language tag such as `en-US`. Only the text of
/// the tag is kept.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// `base::i18n::GetKnownLanguageTag`: the tag with the given text.
    pub fn known(tag: &str) -> Self {
        Self(tag.to_owned())
    }

    /// `WithLanguageSubtagOnly()`: the tag without the subtags after the
    /// language, so `en-US` becomes `en`.
    pub fn with_language_subtag_only(&self) -> Self {
        let language = self.0.split('-').next().unwrap_or_default();
        Self(language.to_owned())
    }
}

/// `kDefaultLangs`: the languages of the first set of AboutThisSite.
static DEFAULT_LANGS: LazyLock<BTreeSet<LanguageTag>> = LazyLock::new(|| {
    [
        "ar", "bg", "ca", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "he", "hi", "hr",
        "hu", "id", "it", "ja", "ko", "lt", "lv", "nb", "nl", "pl", "pt", "ro", "ru", "sk", "sl",
        "sr", "sv", "sw", "th", "tr", "uk", "vi", "zh",
    ]
    .iter()
    .map(|tag| LanguageTag::known(tag))
    .collect()
});

/// `kMerchantTrustEnabledForCountry`.
const MERCHANT_TRUST_ENABLED_FOR_COUNTRY: &str = "us";

/// `kMerchantTrustEnabledForLocale`.
static MERCHANT_TRUST_ENABLED_FOR_LOCALE: LazyLock<LanguageTag> =
    LazyLock::new(|| LanguageTag::known("en-US"));

/// `kPageInfoAboutThisSite`.
pub static PAGE_INFO_ABOUT_THIS_SITE: Feature = Feature {
    name: "PageInfoAboutThisSite",
    enabled_by_default: true,
};

/// `kPageInfoAboutThisSiteMoreLangs`.
pub static PAGE_INFO_ABOUT_THIS_SITE_MORE_LANGS: Feature = Feature {
    name: "PageInfoAboutThisSiteMoreLangs",
    enabled_by_default: false,
};

/// `kShowSampleContent`.
pub static SHOW_SAMPLE_CONTENT: FeatureParam<bool> = FeatureParam {
    feature: &PAGE_INFO_ABOUT_THIS_SITE,
    name: "ShowSampleContent",
    default: false,
};

/// `kMerchantTrust`.
pub static MERCHANT_TRUST: Feature = Feature {
    name: "MerchantTrust",
    enabled_by_default: true,
};

/// `kMerchantTrustEnabledWithSampleDataName`.
pub const MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA_NAME: &str = "enabled-with-sample-data";

/// `kMerchantTrustEnabledWithSampleData`.
pub static MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA: FeatureParam<bool> = FeatureParam {
    feature: &MERCHANT_TRUST,
    name: MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA_NAME,
    default: false,
};

/// `kMerchantTrustForceShowUIForTestingName`.
pub const MERCHANT_TRUST_FORCE_SHOW_UI_FOR_TESTING_NAME: &str = "force-show-ui-for-testing";

/// `kMerchantTrustForceShowUIForTesting`.
pub static MERCHANT_TRUST_FORCE_SHOW_UI_FOR_TESTING: FeatureParam<bool> = FeatureParam {
    feature: &MERCHANT_TRUST,
    name: MERCHANT_TRUST_FORCE_SHOW_UI_FOR_TESTING_NAME,
    default: false,
};

/// `kMerchantTrustWithoutSummaryName`.
pub const MERCHANT_TRUST_WITHOUT_SUMMARY_NAME: &str = "enable-without-summary";

/// `kMerchantTrustWithoutSummary`.
pub static MERCHANT_TRUST_WITHOUT_SUMMARY: FeatureParam<bool> = FeatureParam {
    feature: &MERCHANT_TRUST,
    name: MERCHANT_TRUST_WITHOUT_SUMMARY_NAME,
    default: true,
};

/// `IsAboutThisSiteFeatureEnabled`: the first set of languages uses
/// `kPageInfoAboutThisSite`, and every other language uses
/// `kPageInfoAboutThisSiteMoreLangs`.
pub fn is_about_this_site_feature_enabled(features: &FeatureList, locale: &LanguageTag) -> bool {
    if DEFAULT_LANGS.contains(&locale.with_language_subtag_only()) {
        return features.is_enabled(&PAGE_INFO_ABOUT_THIS_SITE);
    }
    features.is_enabled(&PAGE_INFO_ABOUT_THIS_SITE_MORE_LANGS)
}

/// `IsMerchantTrustWithoutSummaryEnabled`: the parameter as a boolean. Without
/// the feature, or with a value that is not `true` or `false`, the default is
/// true.
pub fn is_merchant_trust_without_summary_enabled(features: &FeatureList) -> bool {
    match features.param(&MERCHANT_TRUST, MERCHANT_TRUST_WITHOUT_SUMMARY_NAME) {
        Some("true") => true,
        Some("false") => false,
        _ => true,
    }
}

/// `IsMerchantTrustFeatureEnabled`: the forced test UI, or the feature for
/// the one country and locale.
pub fn is_merchant_trust_feature_enabled(
    features: &FeatureList,
    country_code: &str,
    locale: &LanguageTag,
) -> bool {
    if MERCHANT_TRUST_FORCE_SHOW_UI_FOR_TESTING.get(features) {
        return true;
    }
    features.is_enabled(&MERCHANT_TRUST)
        && country_code.eq_ignore_ascii_case(MERCHANT_TRUST_ENABLED_FOR_COUNTRY)
        && *locale == *MERCHANT_TRUST_ENABLED_FOR_LOCALE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(text: &str) -> LanguageTag {
        LanguageTag::known(text)
    }

    #[test]
    fn language_subtag_only_drops_the_region() {
        assert_eq!(tag("en-US").with_language_subtag_only(), tag("en"));
        assert_eq!(tag("zh-Hant-TW").with_language_subtag_only(), tag("zh"));
        assert_eq!(tag("fi").with_language_subtag_only(), tag("fi"));
    }

    #[test]
    fn about_this_site_uses_the_first_set_for_default_languages() {
        let features = FeatureList::default();
        // Enabled by default, and the more-languages feature is disabled.
        assert!(is_about_this_site_feature_enabled(&features, &tag("en-US")));
        assert!(!is_about_this_site_feature_enabled(&features, &tag("xx")));

        let mut features = FeatureList::default();
        features.set_enabled(&PAGE_INFO_ABOUT_THIS_SITE_MORE_LANGS, true);
        assert!(is_about_this_site_feature_enabled(&features, &tag("xx")));
        features.set_enabled(&PAGE_INFO_ABOUT_THIS_SITE, false);
        assert!(!is_about_this_site_feature_enabled(
            &features,
            &tag("de-DE")
        ));
        assert!(is_about_this_site_feature_enabled(&features, &tag("xx")));
    }

    #[test]
    fn merchant_trust_without_summary_defaults_to_true() {
        let features = FeatureList::default();
        assert!(is_merchant_trust_without_summary_enabled(&features));

        let mut features = FeatureList::default();
        features.set_enabled(&MERCHANT_TRUST, true);
        features.set_param(
            &MERCHANT_TRUST,
            MERCHANT_TRUST_WITHOUT_SUMMARY_NAME,
            "false",
        );
        assert!(!is_merchant_trust_without_summary_enabled(&features));
        features.set_param(
            &MERCHANT_TRUST,
            MERCHANT_TRUST_WITHOUT_SUMMARY_NAME,
            "maybe",
        );
        assert!(is_merchant_trust_without_summary_enabled(&features));
    }

    #[test]
    fn merchant_trust_feature_needs_the_country_and_locale() {
        let features = FeatureList::default();
        assert!(is_merchant_trust_feature_enabled(
            &features,
            "US",
            &tag("en-US")
        ));
        assert!(!is_merchant_trust_feature_enabled(
            &features,
            "de",
            &tag("en-US")
        ));
        assert!(!is_merchant_trust_feature_enabled(
            &features,
            "US",
            &tag("de-DE")
        ));

        let mut features = FeatureList::default();
        features.set_enabled(&MERCHANT_TRUST, false);
        assert!(!is_merchant_trust_feature_enabled(
            &features,
            "US",
            &tag("en-US")
        ));

        let mut features = FeatureList::default();
        features.set_enabled(&MERCHANT_TRUST, true);
        features.set_param(
            &MERCHANT_TRUST,
            MERCHANT_TRUST_FORCE_SHOW_UI_FOR_TESTING_NAME,
            "true",
        );
        assert!(is_merchant_trust_feature_enabled(
            &features,
            "de",
            &tag("de-DE")
        ));
    }
}
