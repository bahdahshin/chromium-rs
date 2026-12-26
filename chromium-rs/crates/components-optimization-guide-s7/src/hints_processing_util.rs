// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/hints_processing_util.h`
//! and `hints_processing_util.cc`.
//!
//! The C++ `NOTREACHED()` after the switch of [`get_string_name_for_optimization_type`]
//! has no value to return here: the Rust function returns an empty string for a
//! number that no `OptimizationType` names.

use chromium_proto::components::optimization_guide::proto::hints::{
    Hint, OptimizationType, PageHint,
};
use components_optimization_guide_s5::hints::url_pattern_with_wildcards::URLPatternWithWildcards;
use net_base_s1::url_util::is_localhost;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

// `base::PersistentHash` (`base/hash/hash.cc`): SuperFastHash, from
// `base/third_party/superfasthash`. The value is stored on disk, so it must
// not change. The code is that of the feed crate's copy, which follows the C
// source.

/// `GetStringNameForOptimizationType()`: the name that records histograms for
/// the type. For a value that the enum does not name, where the C++ switch
/// would reach `NOTREACHED()`, this gives an empty string.
pub fn get_string_name_for_optimization_type(optimization_type: OptimizationType) -> &'static str {
    match optimization_type {
        OptimizationType::TYPE_UNSPECIFIED => "Unspecified",
        OptimizationType::NOSCRIPT => "NoScript",
        OptimizationType::RESOURCE_LOADING => "ResourceLoading",
        OptimizationType::LITE_PAGE_REDIRECT => "LitePageRedirect",
        OptimizationType::METADATA_FETCH_VALIDATION => "MetadataFetchValidation",
        OptimizationType::DEFER_ALL_SCRIPT => "DeferAllScript",
        OptimizationType::PERFORMANCE_HINTS => "PerformanceHints",
        OptimizationType::LITE_PAGE => "LitePage",
        OptimizationType::COMPRESS_PUBLIC_IMAGES => "CompressPublicImages",
        OptimizationType::LOADING_PREDICTOR => "LoadingPredictor",
        OptimizationType::FAST_HOST_HINTS => "FastHostHints",
        OptimizationType::LITE_VIDEO => "LiteVideo",
        OptimizationType::LINK_PERFORMANCE => "LinkPerformance",
        OptimizationType::SHOPPING_PAGE_PREDICTOR => "ShoppingPagePredictor",
        OptimizationType::MERCHANT_TRUST_SIGNALS => "MerchantTrustSignals",
        OptimizationType::PRICE_TRACKING => "PriceTracking",
        OptimizationType::BLOOM_FILTER_VALIDATION => "BloomFilterValidation",
        OptimizationType::ABOUT_THIS_SITE => "AboutThisSite",
        OptimizationType::MERCHANT_TRUST_SIGNALS_V2 => "MerchantTrustSignalsV2",
        OptimizationType::PAGE_ENTITIES => "PageEntities",
        OptimizationType::HISTORY_CLUSTERS => "HistoryClusters",
        OptimizationType::THANK_CREATOR_ELIGIBLE => "ThankCreatorEligible",
        OptimizationType::IBAN_AUTOFILL_BLOCKED => "IBANAutofillBlocked",
        OptimizationType::SALIENT_IMAGE => "SalientImage",
        OptimizationType::AUTOFILL_SAMPLING_RATE => "AutofillSamplingRate",
        OptimizationType::VCN_MERCHANT_OPT_OUT_VISA => "VcnMerchantOptOutVisa",
        OptimizationType::PRICE_INSIGHTS => "PriceInsights",
        OptimizationType::V8_COMPILE_HINTS => "V8CompileHints",
        OptimizationType::SHOPPING_PAGE_TYPES => "ShoppingPageTypes",
        OptimizationType::SHOPPING_DISCOUNTS => "ShoppingDiscounts",
        OptimizationType::COMPOSE => "Compose",
        OptimizationType::PIX_PAYMENT_MERCHANT_ALLOWLIST => "PixPaymentMerchantAllowlist",
        OptimizationType::SHARED_CREDIT_CARD_FLIGHT_BENEFITS => "SharedCreditCardFlightBenefits",
        OptimizationType::SHARED_CREDIT_CARD_DINING_BENEFITS => "SharedCreditCardDiningBenefits",
        OptimizationType::SHARED_CREDIT_CARD_GROCERY_BENEFITS => "SharedCreditCardGroceryBenefits",
        OptimizationType::SHARED_CREDIT_CARD_ENTERTAINMENT_BENEFITS => {
            "SharedCreditCardEntertainmentBenefits"
        }
        OptimizationType::SHARED_CREDIT_CARD_STREAMING_BENEFITS => {
            "SharedCreditCardStreamingBenefits"
        }
        OptimizationType::SHARED_CREDIT_CARD_SUBSCRIPTION_BENEFITS => {
            "SharedCreditCardSubscriptionBenefits"
        }
        OptimizationType::CAPITAL_ONE_CREDIT_CARD_DINING_BENEFITS => {
            "CapitalOneCreditCardDiningBenefits"
        }
        OptimizationType::CAPITAL_ONE_CREDIT_CARD_GROCERY_BENEFITS => {
            "CapitalOneCreditCardGroceryBenefits"
        }
        OptimizationType::CAPITAL_ONE_CREDIT_CARD_ENTERTAINMENT_BENEFITS => {
            "CapitalOneCreditCardEntertainmentBenefits"
        }
        OptimizationType::CAPITAL_ONE_CREDIT_CARD_STREAMING_BENEFITS => {
            "CapitalOneCreditCardStreamingBenefits"
        }
        OptimizationType::AMERICAN_EXPRESS_CREDIT_CARD_FLIGHT_BENEFITS => {
            "AmericanExpressCreditCardFlightBenefits"
        }
        OptimizationType::AMERICAN_EXPRESS_CREDIT_CARD_SUBSCRIPTION_BENEFITS => {
            "AmericanExpressCreditCardSubscriptionBenefits"
        }
        OptimizationType::CAPITAL_ONE_CREDIT_CARD_BENEFITS_BLOCKED => {
            "CapitalOneCreditCardBenefitsBlocked"
        }
        OptimizationType::VCN_MERCHANT_OPT_OUT_DISCOVER => "VcnMerchantOptOutDiscover",
        OptimizationType::VCN_MERCHANT_OPT_OUT_MASTERCARD => "VcnMerchantOptOutMastercard",
        OptimizationType::PIX_MERCHANT_ORIGINS_ALLOWLIST => "PixMerchantOriginsAllowlist",
        OptimizationType::HISTORY_EMBEDDINGS => "HistoryEmbeddings",
        OptimizationType::AUTOFILL_ABLATION_SITES_LIST1 => "AutofillAblationSitesList1",
        OptimizationType::AUTOFILL_ABLATION_SITES_LIST2 => "AutofillAblationSitesList2",
        OptimizationType::AUTOFILL_ABLATION_SITES_LIST3 => "AutofillAblationSitesList3",
        OptimizationType::AUTOFILL_ABLATION_SITES_LIST4 => "AutofillAblationSitesList4",
        OptimizationType::AUTOFILL_ABLATION_SITES_LIST5 => "AutofillAblationSitesList5",
        OptimizationType::AUTOFILL_ABLATION_SITES_LIST6 => "AutofillAblationSitesList6",
        OptimizationType::AMOUNT_EXTRACTION_ALLOWLIST => "AmountExtractionAllowlist",
        OptimizationType::BUY_NOW_PAY_LATER_ALLOWLIST_AFFIRM => {
            "BuyNowPayLaterAllowlistAffirmDesktop"
        }
        OptimizationType::BUY_NOW_PAY_LATER_ALLOWLIST_ZIP => "BuyNowPayLaterAllowlistZipDesktop",
        OptimizationType::BUY_NOW_PAY_LATER_ALLOWLIST_KLARNA => {
            "BuyNowPayLaterAllowlistKlarnaDesktop"
        }
        OptimizationType::BUY_NOW_PAY_LATER_ALLOWLIST_AFFIRM_ANDROID => {
            "BuyNowPayLaterAllowlistAffirmAndroid"
        }
        OptimizationType::BUY_NOW_PAY_LATER_ALLOWLIST_ZIP_ANDROID => {
            "BuyNowPayLaterAllowlistZipAndroid"
        }
        OptimizationType::BUY_NOW_PAY_LATER_ALLOWLIST_KLARNA_ANDROID => {
            "BuyNowPayLaterAllowlistKlarnaAndroid"
        }
        OptimizationType::BUY_NOW_PAY_LATER_BLOCKLIST_AFFIRM => {
            "BuyNowPayLaterBlocklistAffirmDesktop"
        }
        OptimizationType::BUY_NOW_PAY_LATER_BLOCKLIST_ZIP => "BuyNowPayLaterBlocklistZipDesktop",
        OptimizationType::BUY_NOW_PAY_LATER_BLOCKLIST_KLARNA => {
            "BuyNowPayLaterBlocklistKlarnaDesktop"
        }
        OptimizationType::BUY_NOW_PAY_LATER_BLOCKLIST_AFFIRM_ANDROID => {
            "BuyNowPayLaterBlocklistAffirmAndroid"
        }
        OptimizationType::BUY_NOW_PAY_LATER_BLOCKLIST_ZIP_ANDROID => {
            "BuyNowPayLaterBlocklistZipAndroid"
        }
        OptimizationType::BUY_NOW_PAY_LATER_BLOCKLIST_KLARNA_ANDROID => {
            "BuyNowPayLaterBlocklistKlarnaAndroid"
        }
        OptimizationType::SAVED_TAB_GROUP => "SavedTabGroup",
        OptimizationType::TEXT_CLASSIFIER_ENTITY_DETECTION => "TextClassifierEntityDetection",
        OptimizationType::EWALLET_MERCHANT_ALLOWLIST => "EwalletMerchantAllowlist",
        OptimizationType::OPTIMIZATION_GUIDE_ICON_VIEW => "OptimizationGuideIconView",
        OptimizationType::PRIVACY_POLICY_ANNOTATION => "PrivacyPolicyAnnotation",
        OptimizationType::BMO_CREDIT_CARD_AIR_MILES_PARTNER_BENEFITS => {
            "BmoCreditCardAirMilesPartnerBenefits"
        }
        OptimizationType::BMO_CREDIT_CARD_ALCOHOL_STORE_BENEFITS => {
            "BmoCreditCardAlcoholStoreBenefits"
        }
        OptimizationType::BMO_CREDIT_CARD_DINING_BENEFITS => "BmoCreditCardDiningBenefits",
        OptimizationType::BMO_CREDIT_CARD_DRUGSTORE_BENEFITS => "BmoCreditCardDrugstoreBenefits",
        OptimizationType::BMO_CREDIT_CARD_ENTERTAINMENT_BENEFITS => {
            "BmoCreditCardEntertainmentBenefits"
        }
        OptimizationType::BMO_CREDIT_CARD_GROCERY_BENEFITS => "BmoCreditCardGroceryBenefits",
        OptimizationType::BMO_CREDIT_CARD_OFFICE_SUPPLY_BENEFITS => {
            "BmoCreditCardOfficeSupplyBenefits"
        }
        OptimizationType::BMO_CREDIT_CARD_RECURRING_BILL_BENEFITS => {
            "BmoCreditCardRecurringBillBenefits"
        }
        OptimizationType::BMO_CREDIT_CARD_TRANSIT_BENEFITS => "BmoCreditCardTransitBenefits",
        OptimizationType::BMO_CREDIT_CARD_TRAVEL_BENEFITS => "BmoCreditCardTravelBenefits",
        OptimizationType::BMO_CREDIT_CARD_WHOLESALE_CLUB_BENEFITS => {
            "BmoCreditCardWholesaleClubBenefits"
        }
        OptimizationType::GLIC_CONTEXTUAL_CUEING => "GlicContextualCueing",
        OptimizationType::GLIC_ZERO_STATE_SUGGESTIONS => "GlicZeroStateSuggestions",
        OptimizationType::GLIC_ACTION_PAGE_BLOCK => "GlicActionPageBlock",
        OptimizationType::FEDCM_CLICKTHROUGH_RATE => "FedCmClickthroughRate",
        OptimizationType::DIGITAL_CREDENTIALS_LOW_FRICTION => "DigitalCredentialsLowFriction",
        OptimizationType::A2A_MERCHANT_ALLOWLIST => "A2AMerchantAllowlist",
        OptimizationType::SHARED_CREDIT_CARD_FLAT_RATE_BENEFITS_BLOCKLIST => {
            "SharedCreditCardFlatRateBenefitBlocklist"
        }
        OptimizationType::WALLETABLE_PASS_DETECTION_ALLOWLIST => "WalletablePassDetectionAllowlist",
        OptimizationType::LENS_OVERLAY_EDU_ACTION_CHIP_BLOCKLIST => {
            "LensOverlayEduActionChipBlocklist"
        }
        OptimizationType::LENS_OVERLAY_EDU_ACTION_CHIP_ALLOWLIST => {
            "LensOverlayEduActionChipAllowlist"
        }
        OptimizationType::WALLETABLE_PASS_DETECTION_LOYALTY_ALLOWLIST => {
            "WalletablePassDetectionLoyaltyAllowlist"
        }
        OptimizationType::WALLETABLE_PASS_DETECTION_BOARDING_PASS_ALLOWLIST => {
            "WalletablePassDetectionBoardingPassAllowlist"
        }
        OptimizationType::WALLETABLE_PASS_DETECTION_TRANSIT_TICKET_ALLOWLIST => {
            "WalletablePassDetectionTransitTicketAllowlist"
        }
        OptimizationType::WALLETABLE_PASS_DETECTION_EVENT_PASS_ALLOWLIST => {
            "WalletablePassDetectionEventPassAllowlist"
        }
        OptimizationType::NTP_NEXT_DEEP_DIVE_ACTION_CHIP_BLOCKLIST => {
            "NtpNextDeepDiveActionChipBlocklist"
        }
        OptimizationType::NTP_NEXT_DEEP_DIVE_ACTION_CHIP_ALLOWLIST => {
            "NtpNextDeepDiveActionChipAllowlist"
        }
        OptimizationType::READER_MODE_ELIGIBLE => "ReaderModeEligible",
        OptimizationType::AUTOFILL_ACTOR_IFRAME_ORIGIN_ALLOWLIST => {
            "AutofillActorIframeOriginAllowlist"
        }
        OptimizationType::SKILLS => "Skills",
        OptimizationType::PIX_PSP_ALLOWLIST => "PixPspAllowlist",
        OptimizationType::INDIGO => "Indigo",
        OptimizationType::FINDS_PAGE_THEME => "FindsPageTheme",
        OptimizationType::OMNIBOX_AUTOFILL_IFRAME_ALLOWLIST => "OmniboxAutofillIframeAllowlist",
        OptimizationType::CURINOS_CREDIT_CARD_FLIGHT_BENEFITS => "CurinosCreditCardFlightBenefits",
        OptimizationType::CURINOS_CREDIT_CARD_HOTEL_BENEFITS => "CurinosCreditCardHotelBenefits",
        OptimizationType::CURINOS_CREDIT_CARD_CAR_RENTAL_BENEFITS => {
            "CurinosCreditCardCarRentalBenefits"
        }
        OptimizationType::FILTER_TASKS_SUPPORTED => "FilterTasksSupported",
        OptimizationType::FILTER_EXTRACT_ATTRIBUTES => "FilterExtractAttributes",
        OptimizationType::AUTOFILL_AT_MEMORY_BLOCKED => "AutofillAtMemoryBlocked",
        OptimizationType::FILTER_EXECUTION_STRATEGY => "FilterExecutionStrategy",
        OptimizationType::PAYMENT_QR_CODE_MERCHANT_URL_REGEX_ALLOWLIST => {
            "PaymentQrCodeMerchantUrlRegexAllowlist"
        }
        OptimizationType::QUICK_ANSWERS => "QuickAnswers",
        OptimizationType::DICTATION_ELIGIBLE => "DictationEligible",
        OptimizationType::WEB_PAYMENTS_TELEMETRY_ALLOWLIST => "WebPaymentsTelemetryAllowlist",
        _ => "",
    }
}

/// `FindPageHintForURL()`: the first page hint, in order, whose page pattern
/// matches `gurl`. Page hints with an empty pattern are skipped. `None` for a
/// missing hint or when no pattern matches.
pub fn find_page_hint_for_url<'a>(gurl: &GURL, hint: Option<&'a Hint>) -> Option<&'a PageHint> {
    let hint = hint?;
    let url = String::from_utf8_lossy(gurl.spec());
    hint.page_hints.iter().find(|page_hint| {
        let pattern = page_hint.page_pattern();
        if pattern.is_empty() {
            return false;
        }
        URLPatternWithWildcards::new(pattern).matches(&url)
    })
}

/// `HashHostForDictionary()`: the host, hashed as lowercase hexadecimal. Only
/// the dictionary keys need it, so collisions are allowed.
pub fn hash_host_for_dictionary(host: &str) -> String {
    format!("{:x}", persistent_hash(host.as_bytes()))
}

/// `IsValidURLForURLKeyedHint()`: a URL with a host that is not localhost and
/// not an IP address, that is HTTP or HTTPS, and that has no user name or
/// password.
pub fn is_valid_url_for_url_keyed_hint(url: &GURL) -> bool {
    if !url.has_host() {
        return false;
    }
    if is_localhost(url) {
        return false;
    }
    if url.host_is_ip_address(&Url::default()) {
        return false;
    }
    if !url.scheme_is_http_or_https() {
        return false;
    }
    if url.has_username() || url.has_password() {
        return false;
    }
    true
}

fn persistent_hash(data: &[u8]) -> u32 {
    fn get16(data: &[u8], at: usize) -> u32 {
        let lo = u32::from(data.get(at).copied().unwrap_or(0));
        let hi = u32::from(data.get(at + 1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    // A signed char is sign-extended to 32 bits, as in the C code.
    fn signed_byte(data: &[u8], at: usize) -> u32 {
        i32::from(data.get(at).copied().unwrap_or(0) as i8) as u32
    }

    let len = data.len();
    if len == 0 {
        return 0;
    }
    let mut hash = len as u32;
    let rem = len & 3;
    let blocks = len >> 2;

    // Main loop.
    for block in 0..blocks {
        let at = block * 4;
        hash = hash.wrapping_add(get16(data, at));
        let tmp = (get16(data, at + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }

    // Handle end cases.
    let at = blocks * 4;
    match rem {
        3 => {
            hash = hash.wrapping_add(get16(data, at));
            hash ^= hash << 16;
            hash ^= signed_byte(data, at + 2) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(data, at));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(signed_byte(data, at));
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }

    // Force "avalanching" of final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::hints::PageHint;
    use url_parse_s1::gurl;

    fn page_hint(pattern: &str) -> PageHint {
        PageHint {
            page_pattern: Some(pattern.to_owned()),
            ..PageHint::default()
        }
    }

    #[test]
    fn find_page_hint_for_substring_page_pattern() {
        // Page hint for "/one/", for "two", and for "three.jpg".
        let hint1 = Hint {
            page_hints: vec![
                page_hint("foo.org/*/one/"),
                page_hint("two"),
                page_hint("three.jpg"),
            ],
            ..Hint::default()
        };
        let page_hint1 = &hint1.page_hints[0];
        let page_hint2 = &hint1.page_hints[1];
        let page_hint3 = &hint1.page_hints[2];
        let find = |url: &str| find_page_hint_for_url(&gurl(url), Some(&hint1));
        let same = |a: Option<&PageHint>, b: &PageHint| a.is_some_and(|a| std::ptr::eq(a, b));

        assert!(find_page_hint_for_url(&gurl(""), Some(&hint1)).is_none());
        assert!(find("https://www.foo.org/").is_none());
        assert!(find("https://www.foo.org/one").is_none());
        assert!(find("https://www.foo.org/one/").is_none());
        assert!(same(find("https://www.foo.org/pages/one/"), page_hint1));
        assert!(same(
            find("https://www.foo.org/pages/subpages/one/"),
            page_hint1
        ));
        assert!(same(find("https://www.foo.org/pages/one/two"), page_hint1));
        assert!(same(
            find("https://www.foo.org/pages/one/two/three.jpg"),
            page_hint1
        ));
        assert!(same(
            find("https://www.foo.org/pages/onetwo/three.jpg"),
            page_hint2
        ));
        assert!(same(
            find("https://www.foo.org/one/two/three.jpg"),
            page_hint2
        ));
        assert!(same(find("https://one.two.org"), page_hint2));
        assert!(same(find("https://www.foo.org/bar/three.jpg"), page_hint3));
        assert!(find_page_hint_for_url(&gurl("https://a.com/"), None).is_none());
    }

    #[test]
    fn is_valid_url_for_url_keyed_hints() {
        assert!(is_valid_url_for_url_keyed_hint(&gurl("https://blerg.com")));
        assert!(is_valid_url_for_url_keyed_hint(&gurl("http://blerg.com")));
        assert!(!is_valid_url_for_url_keyed_hint(&gurl("file://blerg")));
        assert!(!is_valid_url_for_url_keyed_hint(&gurl("chrome://blerg")));
        assert!(!is_valid_url_for_url_keyed_hint(&gurl(
            "https://username:password@www.example.com/"
        )));
        assert!(!is_valid_url_for_url_keyed_hint(&gurl(
            "https://localhost:5000"
        )));
        assert!(!is_valid_url_for_url_keyed_hint(&gurl(
            "https://192.168.1.1"
        )));
    }

    #[test]
    fn hash_host_is_hex_of_super_fast_hash() {
        // Values from the C SuperFastHash of base/third_party/superfasthash.
        assert_eq!(hash_host_for_dictionary(""), "0");
        assert_eq!(persistent_hash(b"a"), 291_415_938);
        assert_eq!(hash_host_for_dictionary("a"), "115ea782");
        assert_eq!(hash_host_for_dictionary("foo.com"), "22450a40");
    }
}
