// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_payments_features.h` and
//! `.cc`: the feature flags of Autofill payments.
//!
//! Only the features that are defined on Linux and ChromeOS are here. The
//! features that the C++ defines only for iOS or Android are left out, see
//! the crate documentation.

use chromium_base::feature::Feature;

/// `kAllowReentryFromRespondToDelegate`.
pub static ALLOW_REENTRY_FROM_RESPOND_TO_DELEGATE: Feature = Feature {
    name: "AllowReentryFromRespondToDelegate",
    enabled_by_default: true,
};

/// `kAutofillAiBasedAmountExtractionIgnoreSeenTermsForTesting`.
pub static AUTOFILL_AI_BASED_AMOUNT_EXTRACTION_IGNORE_SEEN_TERMS_FOR_TESTING: Feature = Feature {
    name: "AutofillAiBasedAmountExtractionIgnoreSeenTermsForTesting",
    enabled_by_default: false,
};

/// `kAutofillCardScanningBugfixes`.
pub static AUTOFILL_CARD_SCANNING_BUGFIXES: Feature = Feature {
    name: "AutofillCardScanningBugfixes",
    enabled_by_default: true,
};

/// `kAutofillDisableBnplCountryCheckForTesting`.
pub static AUTOFILL_DISABLE_BNPL_COUNTRY_CHECK_FOR_TESTING: Feature = Feature {
    name: "AutofillDisableBnplCountryCheckForTesting",
    enabled_by_default: false,
};

/// `kAutofillDisableWalletDirectOffersLocaleCountryCheckForTesting`.
pub static AUTOFILL_DISABLE_WALLET_DIRECT_OFFERS_LOCALE_COUNTRY_CHECK_FOR_TESTING: Feature =
    Feature {
        name: "AutofillDisableWalletDirectOffersLocaleCountryCheckForTesting",
        enabled_by_default: false,
    };

/// `kAutofillEnableAiBasedAmountExtraction`.
pub static AUTOFILL_ENABLE_AI_BASED_AMOUNT_EXTRACTION: Feature = Feature {
    name: "AutofillEnableAiBasedAmountExtraction",
    enabled_by_default: true,
};

/// `kAutofillEnableAiCardRecommendation`.
pub static AUTOFILL_ENABLE_AI_CARD_RECOMMENDATION: Feature = Feature {
    name: "AutofillEnableAiCardRecommendation",
    enabled_by_default: false,
};

/// `kAutofillEnableAmountExtraction`.
pub static AUTOFILL_ENABLE_AMOUNT_EXTRACTION: Feature = Feature {
    name: "AutofillEnableAmountExtraction",
    enabled_by_default: true,
};

/// `kAutofillEnableAmountExtractionTesting`.
pub static AUTOFILL_ENABLE_AMOUNT_EXTRACTION_TESTING: Feature = Feature {
    name: "AutofillEnableAmountExtractionTesting",
    enabled_by_default: false,
};

/// `kAutofillEnableBnplAffirmInternationalization`.
pub static AUTOFILL_ENABLE_BNPL_AFFIRM_INTERNATIONALIZATION: Feature = Feature {
    name: "AutofillEnableBnplAffirmInternationalization",
    enabled_by_default: false,
};

/// `kAutofillEnableBnplKlarnaInternationalization`.
pub static AUTOFILL_ENABLE_BNPL_KLARNA_INTERNATIONALIZATION: Feature = Feature {
    name: "AutofillEnableBnplKlarnaInternationalization",
    enabled_by_default: false,
};

/// `kAutofillEnableBuyNowPayLater`.
pub static AUTOFILL_ENABLE_BUY_NOW_PAY_LATER: Feature = Feature {
    name: "AutofillEnableBuyNowPayLater",
    enabled_by_default: true,
};

/// `kAutofillEnableBuyNowPayLaterForExternallyLinked`.
pub static AUTOFILL_ENABLE_BUY_NOW_PAY_LATER_FOR_EXTERNALLY_LINKED: Feature = Feature {
    name: "AutofillEnableBuyNowPayLaterForExternallyLinked",
    enabled_by_default: true,
};

/// `kAutofillEnableBuyNowPayLaterForKlarna`.
pub static AUTOFILL_ENABLE_BUY_NOW_PAY_LATER_FOR_KLARNA: Feature = Feature {
    name: "AutofillEnableBuyNowPayLaterForKlarna",
    enabled_by_default: true,
};

/// `kAutofillEnableBuyNowPayLaterSyncing`.
pub static AUTOFILL_ENABLE_BUY_NOW_PAY_LATER_SYNCING: Feature = Feature {
    name: "AutofillEnableBuyNowPayLaterSyncing",
    enabled_by_default: true,
};

/// `kAutofillEnableBuyNowPayLaterUpdatedSuggestionSecondLineString`.
pub static AUTOFILL_ENABLE_BUY_NOW_PAY_LATER_UPDATED_SUGGESTION_SECOND_LINE_STRING: Feature =
    Feature {
        name: "AutofillEnableBuyNowPayLaterUpdatedSuggestionSecondLineString",
        enabled_by_default: true,
    };

/// `kAutofillEnableCardBenefitsSync`.
pub static AUTOFILL_ENABLE_CARD_BENEFITS_SYNC: Feature = Feature {
    name: "AutofillEnableCardBenefitsSync",
    enabled_by_default: true,
};

/// `kAutofillEnableCardOnDeviceVerificationEnforcement`.
pub static AUTOFILL_ENABLE_CARD_ON_DEVICE_VERIFICATION_ENFORCEMENT: Feature = Feature {
    name: "AutofillEnableCardOnDeviceVerificationEnforcement",
    enabled_by_default: false,
};

/// `kAutofillEnableCardholderNameFixFlow`.
pub static AUTOFILL_ENABLE_CARDHOLDER_NAME_FIX_FLOW: Feature = Feature {
    name: "AutofillEnableCardholderNameFixFlow",
    enabled_by_default: false,
};

/// `kAutofillEnableCvcStorageAndFillingStandaloneFormEnhancement`.
pub static AUTOFILL_ENABLE_CVC_STORAGE_AND_FILLING_STANDALONE_FORM_ENHANCEMENT: Feature = Feature {
    name: "AutofillEnableCvcStorageAndFillingStandaloneFormEnhancement",
    enabled_by_default: false,
};

/// `kAutofillEnableFlatRateCardBenefitsBlocklist`.
pub static AUTOFILL_ENABLE_FLAT_RATE_CARD_BENEFITS_BLOCKLIST: Feature = Feature {
    name: "AutofillEnableFlatRateCardBenefitsBlocklist",
    enabled_by_default: true,
};

/// `kAutofillEnableFpanRiskBasedAuthentication`.
pub static AUTOFILL_ENABLE_FPAN_RISK_BASED_AUTHENTICATION: Feature = Feature {
    name: "AutofillEnableFpanRiskBasedAuthentication",
    enabled_by_default: false,
};

/// `kAutofillEnableGradientGoogleLogos`.
pub static AUTOFILL_ENABLE_GRADIENT_GOOGLE_LOGOS: Feature = Feature {
    name: "AutofillEnableGradientGoogleLogos",
    enabled_by_default: false,
};

/// `kAutofillEnableNewCardBenefitsToggleText`.
pub static AUTOFILL_ENABLE_NEW_CARD_BENEFITS_TOGGLE_TEXT: Feature = Feature {
    name: "AutofillEnableNewCardBenefitsToggleText",
    enabled_by_default: true,
};

/// `kAutofillEnableOAuth2TokenFix`.
pub static AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX: Feature = Feature {
    name: "AutofillEnableOAuth2TokenFix",
    enabled_by_default: false,
};

/// `kAutofillEnableOffersAndLoyaltyCardsSettings`.
pub static AUTOFILL_ENABLE_OFFERS_AND_LOYALTY_CARDS_SETTINGS: Feature = Feature {
    name: "AutofillEnableOffersAndLoyaltyCardsSettings",
    enabled_by_default: false,
};

/// `kAutofillEnableOmniboxAutofill`.
pub static AUTOFILL_ENABLE_OMNIBOX_AUTOFILL: Feature = Feature {
    name: "AutofillEnableOmniboxAutofill",
    enabled_by_default: false,
};

/// `kAutofillEnablePayNowPayLaterTabs`.
pub static AUTOFILL_ENABLE_PAY_NOW_PAY_LATER_TABS: Feature = Feature {
    name: "AutofillEnablePayNowPayLaterTabs",
    enabled_by_default: false,
};

/// `kAutofillEnablePrioritizeCvcSaveOverVcn`.
pub static AUTOFILL_ENABLE_PRIORITIZE_CVC_SAVE_OVER_VCN: Feature = Feature {
    name: "AutofillEnablePrioritizeCvcSaveOverVcn",
    enabled_by_default: false,
};

/// `kAutofillEnableResurrectingPaymentsUsers`.
pub static AUTOFILL_ENABLE_RESURRECTING_PAYMENTS_USERS: Feature = Feature {
    name: "AutofillEnableResurrectingPaymentsUsers",
    enabled_by_default: true,
};

/// `kAutofillEnableScanCardOptionWhenNoCardsSaved`.
pub static AUTOFILL_ENABLE_SCAN_CARD_OPTION_WHEN_NO_CARDS_SAVED: Feature = Feature {
    name: "AutofillEnableScanCardOptionWhenNoCardsSaved",
    enabled_by_default: false,
};

/// `kAutofillEnableServerControlledMandatoryReauth`.
pub static AUTOFILL_ENABLE_SERVER_CONTROLLED_MANDATORY_REAUTH: Feature = Feature {
    name: "AutofillEnableServerControlledMandatoryReauth",
    enabled_by_default: false,
};

/// `kAutofillEnableTravelCategoryAndMerchantBenefitsFromCurinos`.
pub static AUTOFILL_ENABLE_TRAVEL_CATEGORY_AND_MERCHANT_BENEFITS_FROM_CURINOS: Feature = Feature {
    name: "AutofillEnableTravelCategoryAndMerchantBenefitsFromCurinos",
    enabled_by_default: false,
};

/// `kAutofillEnableVcn3dsAuthentication`.
pub static AUTOFILL_ENABLE_VCN3DS_AUTHENTICATION: Feature = Feature {
    name: "AutofillEnableVcn3dsAuthentication",
    enabled_by_default: true,
};

/// `kAutofillEnableWalletBrandingV2`.
pub static AUTOFILL_ENABLE_WALLET_BRANDING_V2: Feature = Feature {
    name: "AutofillEnableWalletBrandingV2",
    enabled_by_default: false,
};

/// `kAutofillEnableWalletDirectOffers`.
pub static AUTOFILL_ENABLE_WALLET_DIRECT_OFFERS: Feature = Feature {
    name: "AutofillEnableWalletDirectOffers",
    enabled_by_default: true,
};

/// `kAutofillEnableWalletDirectOffersNotificationBubble`.
pub static AUTOFILL_ENABLE_WALLET_DIRECT_OFFERS_NOTIFICATION_BUBBLE: Feature = Feature {
    name: "AutofillEnableWalletDirectOffersNotificationBubble",
    enabled_by_default: true,
};

/// `kAutofillEnableWalletGmailOffers`.
pub static AUTOFILL_ENABLE_WALLET_GMAIL_OFFERS: Feature = Feature {
    name: "AutofillEnableWalletGmailOffers",
    enabled_by_default: false,
};

/// `kAutofillEnableWalletReminderNotice`.
pub static AUTOFILL_ENABLE_WALLET_REMINDER_NOTICE: Feature = Feature {
    name: "AutofillEnableWalletReminderNotice",
    enabled_by_default: true,
};

/// `kAutofillFixVcnStrikeDatabaseFallback`.
pub static AUTOFILL_FIX_VCN_STRIKE_DATABASE_FALLBACK: Feature = Feature {
    name: "AutofillFixVcnStrikeDatabaseFallback",
    enabled_by_default: false,
};

/// `kAutofillIgnorePaymentsChurnedUsersStrikesForTesting`.
pub static AUTOFILL_IGNORE_PAYMENTS_CHURNED_USERS_STRIKES_FOR_TESTING: Feature = Feature {
    name: "AutofillIgnorePaymentsChurnedUsersStrikesForTesting",
    enabled_by_default: false,
};

/// `kAutofillPreferBuyNowPayLaterBlocklists`.
pub static AUTOFILL_PREFER_BUY_NOW_PAY_LATER_BLOCKLISTS: Feature = Feature {
    name: "AutofillPreferBuyNowPayLaterBlocklists",
    enabled_by_default: true,
};

/// `kAutofillRequireSecureContextForIbanManualFilling`.
pub static AUTOFILL_REQUIRE_SECURE_CONTEXT_FOR_IBAN_MANUAL_FILLING: Feature = Feature {
    name: "AutofillRequireSecureContextForIbanManualFilling",
    enabled_by_default: true,
};

/// `kAutofillSkipSaveCardForTabModalPopup`.
pub static AUTOFILL_SKIP_SAVE_CARD_FOR_TAB_MODAL_POPUP: Feature = Feature {
    name: "AutofillSkipSaveCardForTabModalPopup",
    enabled_by_default: true,
};

/// `kAutofillUpstream`.
pub static AUTOFILL_UPSTREAM: Feature = Feature {
    name: "AutofillUpstream",
    enabled_by_default: false,
};

/// `kAutofillUsePrimaryMainFrameOriginForUnmask`.
pub static AUTOFILL_USE_PRIMARY_MAIN_FRAME_ORIGIN_FOR_UNMASK: Feature = Feature {
    name: "AutofillUsePrimaryMainFrameOriginForUnmask",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_states_match_the_cpp() {
        assert!(!AUTOFILL_UPSTREAM.enabled_by_default);
        assert!(AUTOFILL_CARD_SCANNING_BUGFIXES.enabled_by_default);
        assert!(AUTOFILL_ENABLE_VCN3DS_AUTHENTICATION.enabled_by_default);
        assert!(!AUTOFILL_ENABLE_FPAN_RISK_BASED_AUTHENTICATION.enabled_by_default);
        assert!(AUTOFILL_ENABLE_AI_BASED_AMOUNT_EXTRACTION.enabled_by_default);
    }

    #[test]
    fn names_have_no_k_prefix() {
        assert_eq!(AUTOFILL_UPSTREAM.name, "AutofillUpstream");
        assert_eq!(
            ALLOW_REENTRY_FROM_RESPOND_TO_DELEGATE.name,
            "AllowReentryFromRespondToDelegate"
        );
    }
}
