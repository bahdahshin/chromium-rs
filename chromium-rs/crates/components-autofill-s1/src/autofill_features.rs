// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_features.{h,cc}`, for
//! Linux.
//!
//! Each `BASE_FEATURE` is a [`Feature`] static with the C++ name (without the
//! leading `k`) and default state. Each `BASE_FEATURE_PARAM` is a
//! [`FeatureParam`] with the C++ parameter name and default. Features that
//! the C++ defines only for Android or iOS are left out, as the C++ build for
//! Linux does not define them.
//!
//! Country-restricted features (`BASE_FEATURE_WITH_COUNTRY_RESTRICTIONS`) are
//! plain features here, with the default state that applies when the country is
//! not in the list: `FEATURE_DISABLED_FOR_COUNTRIES` is enabled by default and
//! `FEATURE_ENABLED_FOR_COUNTRIES` is disabled by default. The variations
//! country is not part of [`FeatureList`], so the list is not checked. The
//! list itself is [`WALLET_UNSUPPORTED_COUNTRIES`].

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `WALLET_UNSUPPORTED_COUNTRIES`: the country codes that the country-restricted
/// Wallet features are not enabled for. The C++ macro lists the same codes in
/// the same order.
pub const WALLET_UNSUPPORTED_COUNTRIES: &[&str] = &[
    "ao", "at", "au", "be", "bg", "br", "ca", "ch", "cy", "cz", "de", "dk", "dz", "ee", "es", "fi",
    "fr", "gb", "gr", "hr", "hu", "id", "ie", "in", "is", "it", "jp", "kr", "li", "lt", "lu", "lv",
    "md", "mk", "ml", "mt", "nl", "no", "om", "pl", "pt", "ro", "se", "si", "sk", "th",
];

/// `kActorFormFillingServiceEnableAddress`.
pub static ACTOR_FORM_FILLING_SERVICE_ENABLE_ADDRESS: Feature = Feature {
    name: "ActorFormFillingServiceEnableAddress",
    enabled_by_default: true,
};

/// `kActorFormFillingServiceEnableCreditCard`.
pub static ACTOR_FORM_FILLING_SERVICE_ENABLE_CREDIT_CARD: Feature = Feature {
    name: "ActorFormFillingServiceEnableCreditCard",
    enabled_by_default: true,
};

/// `kAutofillAcceptDomMutationAfterAutofillSubmission`.
pub static AUTOFILL_ACCEPT_DOM_MUTATION_AFTER_AUTOFILL_SUBMISSION: Feature = Feature {
    name: "AutofillAcceptDomMutationAfterAutofillSubmission",
    enabled_by_default: false,
};

/// `kAutofillAccountNameEmailSignatureV2`.
pub static AUTOFILL_ACCOUNT_NAME_EMAIL_SIGNATURE_V2: Feature = Feature {
    name: "AutofillAccountNameEmailSignatureV2",
    enabled_by_default: false,
};

/// `kAutofillActionableAIPageContent`.
pub static AUTOFILL_ACTIONABLE_AI_PAGE_CONTENT: Feature = Feature {
    name: "AutofillActionableAIPageContent",
    enabled_by_default: false,
};

/// `kAutofillActorFormFillingSplitOutContactInfo`.
pub static AUTOFILL_ACTOR_FORM_FILLING_SPLIT_OUT_CONTACT_INFO: Feature = Feature {
    name: "AutofillActorFormFillingSplitOutContactInfo",
    enabled_by_default: false,
};

/// `kAutofillActorMode`.
pub static AUTOFILL_ACTOR_MODE: Feature = Feature {
    name: "AutofillActorMode",
    enabled_by_default: true,
};

/// `kAutofillActorRewriteCreditCardTriggerField`.
pub static AUTOFILL_ACTOR_REWRITE_CREDIT_CARD_TRIGGER_FIELD: Feature = Feature {
    name: "AutofillActorRewriteCreditCardTriggerField",
    enabled_by_default: true,
};

/// `kAutofillActorSuppressImport`.
pub static AUTOFILL_ACTOR_SUPPRESS_IMPORT: Feature = Feature {
    name: "AutofillActorSuppressImport",
    enabled_by_default: false,
};

/// `kAutofillAddressSuggestionsOnTyping`.
pub static AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING: Feature = Feature {
    name: "AutofillAddressSuggestionsOnTyping",
    enabled_by_default: true,
};

/// `kAutofillAddressSuggestionsOnTypingHasStrikeDatabase`.
pub static AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING_HAS_STRIKE_DATABASE: Feature = Feature {
    name: "AutofillAddressSuggestionsOnTypingHasStrikeDatabase",
    enabled_by_default: true,
};

/// `kAutofillAddressSuggestionsOnTypingLimitPerFieldType`.
pub static AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING_LIMIT_PER_FIELD_TYPE: Feature = Feature {
    name: "AutofillAddressSuggestionsOnTypingLimitPerFieldType",
    enabled_by_default: false,
};

/// `kAutofillAddressUserDeclinedSaveSurvey`.
pub static AUTOFILL_ADDRESS_USER_DECLINED_SAVE_SURVEY: Feature = Feature {
    name: "AutofillAddressUserDeclinedSaveSurvey",
    enabled_by_default: false,
};

/// `kAutofillAddressUserDeclinedSuggestionSurvey`.
pub static AUTOFILL_ADDRESS_USER_DECLINED_SUGGESTION_SURVEY: Feature = Feature {
    name: "AutofillAddressUserDeclinedSuggestionSurvey",
    enabled_by_default: false,
};

/// `kAutofillAiAlwaysTriggerServerModel`.
pub static AUTOFILL_AI_ALWAYS_TRIGGER_SERVER_MODEL: Feature = Feature {
    name: "AutofillAiAlwaysTriggerServerModel",
    enabled_by_default: false,
};

/// `kAutofillAiIgnoreGeoIp`.
pub static AUTOFILL_AI_IGNORE_GEO_IP: Feature = Feature {
    name: "AutofillAiIgnoreGeoIp",
    enabled_by_default: true,
};

/// `kAutofillAiLimitSuggestionWidth`.
pub static AUTOFILL_AI_LIMIT_SUGGESTION_WIDTH: Feature = Feature {
    name: "AutofillAiLimitSuggestionWidth",
    enabled_by_default: false,
};

/// `kAutofillAiNewUpdatePrompt`.
pub static AUTOFILL_AI_NEW_UPDATE_PROMPT: Feature = Feature {
    name: "AutofillAiNewUpdatePrompt",
    enabled_by_default: true,
};

/// `kAutofillAiNoFillingIconsExperiment`.
pub static AUTOFILL_AI_NO_FILLING_ICONS_EXPERIMENT: Feature = Feature {
    name: "AutofillAiNoFillingIconsExperiment",
    enabled_by_default: false,
};

/// `kAutofillAiOnlineModelToggleNewTitle`.
pub static AUTOFILL_AI_ONLINE_MODEL_TOGGLE_NEW_TITLE: Feature = Feature {
    name: "AutofillAiOnlineModelToggleNewTitle",
    enabled_by_default: true,
};

/// `kAutofillAiOrder`.
pub static AUTOFILL_AI_ORDER: Feature = Feature {
    name: "AutofillAiOrder",
    enabled_by_default: true,
};

/// `kAutofillAiOrderDateDropdownsByLocale`.
pub static AUTOFILL_AI_ORDER_DATE_DROPDOWNS_BY_LOCALE: Feature = Feature {
    name: "AutofillAiOrderDateDropdownsByLocale",
    enabled_by_default: true,
};

/// `kAutofillAiPrivateAiShadowMetric`.
pub static AUTOFILL_AI_PRIVATE_AI_SHADOW_METRIC: Feature = Feature {
    name: "AutofillAiPrivateAiShadowMetric",
    enabled_by_default: false,
};

/// `kAutofillAiSaveConfirmedPersonalContextEntities`.
pub static AUTOFILL_AI_SAVE_CONFIRMED_PERSONAL_CONTEXT_ENTITIES: Feature = Feature {
    name: "AutofillAiSaveConfirmedPersonalContextEntities",
    enabled_by_default: false,
};

/// `kAutofillAiSavePromptSurvey`.
pub static AUTOFILL_AI_SAVE_PROMPT_SURVEY: Feature = Feature {
    name: "AutofillAiSavePromptSurvey",
    enabled_by_default: false,
};

/// `kAutofillAiShipment`.
pub static AUTOFILL_AI_SHIPMENT: Feature = Feature {
    name: "AutofillAiShipment",
    enabled_by_default: true,
};

/// `kAutofillAiShowWalletDisabledBanner`.
pub static AUTOFILL_AI_SHOW_WALLET_DISABLED_BANNER: Feature = Feature {
    name: "AutofillAiShowWalletDisabledBanner",
    enabled_by_default: false,
};

/// `kAutofillAiSpiiVerification`.
pub static AUTOFILL_AI_SPII_VERIFICATION: Feature = Feature {
    name: "AutofillAiSpiiVerification",
    enabled_by_default: false,
};

/// `kAutofillAiUsePrivateAi`.
pub static AUTOFILL_AI_USE_PRIVATE_AI: Feature = Feature {
    name: "AutofillAiUsePrivateAi",
    enabled_by_default: true,
};

/// `kAutofillAiWalletPassBranding2026`.
pub static AUTOFILL_AI_WALLET_PASS_BRANDING2026: Feature = Feature {
    name: "AutofillAiWalletPassBranding2026",
    enabled_by_default: false,
};

/// `kAutofillAiWalletPrivatePassesCapability`.
pub static AUTOFILL_AI_WALLET_PRIVATE_PASSES_CAPABILITY: Feature = Feature {
    name: "AutofillAiWalletPrivatePassesCapability",
    enabled_by_default: true,
};

/// `kAutofillAiWalletPrivatePassesDeepLink`.
pub static AUTOFILL_AI_WALLET_PRIVATE_PASSES_DEEP_LINK: Feature = Feature {
    name: "AutofillAiWalletPrivatePassesDeepLink",
    enabled_by_default: true,
};

/// `kAutofillAiWalletServerProvidedDeepLink`.
pub static AUTOFILL_AI_WALLET_SERVER_PROVIDED_DEEP_LINK: Feature = Feature {
    name: "AutofillAiWalletServerProvidedDeepLink",
    enabled_by_default: false,
};

/// `kAutofillAiWalletShopping`.
pub static AUTOFILL_AI_WALLET_SHOPPING: Feature = Feature {
    name: "AutofillAiWalletShopping",
    enabled_by_default: false,
};

/// `kAutofillAllowFillingModifiedInitialValues`.
pub static AUTOFILL_ALLOW_FILLING_MODIFIED_INITIAL_VALUES: Feature = Feature {
    name: "AutofillAllowFillingModifiedInitialValues",
    enabled_by_default: true,
};

/// `kAutofillAndroidDesktopKeyboardAccessoryRevamp`.
pub static AUTOFILL_ANDROID_DESKTOP_KEYBOARD_ACCESSORY_REVAMP: Feature = Feature {
    name: "AutofillAndroidDesktopKeyboardAccessoryRevamp",
    enabled_by_default: true,
};

/// `kAutofillAndroidDesktopSuppressAccessoryOnEmpty`.
pub static AUTOFILL_ANDROID_DESKTOP_SUPPRESS_ACCESSORY_ON_EMPTY: Feature = Feature {
    name: "AutofillAndroidDesktopSuppressAccessoryOnEmpty",
    enabled_by_default: true,
};

/// `kAutofillAndroidDisableSuggestionsOnJSFocus`.
pub static AUTOFILL_ANDROID_DISABLE_SUGGESTIONS_ON_JS_FOCUS: Feature = Feature {
    name: "AutofillAndroidDisableSuggestionsOnJSFocus",
    enabled_by_default: false,
};

/// `kAutofillAndroidKeyboardAccessoryDynamicPositioning`.
pub static AUTOFILL_ANDROID_KEYBOARD_ACCESSORY_DYNAMIC_POSITIONING: Feature = Feature {
    name: "AutofillAndroidKeyboardAccessoryDynamicPositioning",
    enabled_by_default: true,
};

/// `kAutofillAndroidUseGlobalIdForFormComparison`.
pub static AUTOFILL_ANDROID_USE_GLOBAL_ID_FOR_FORM_COMPARISON: Feature = Feature {
    name: "AutofillAndroidUseGlobalIdForFormComparison",
    enabled_by_default: false,
};

/// `kAutofillBetterLocalHeuristicPlaceholderSupport`.
pub static AUTOFILL_BETTER_LOCAL_HEURISTIC_PLACEHOLDER_SUPPORT: Feature = Feature {
    name: "AutofillBetterLocalHeuristicPlaceholderSupport",
    enabled_by_default: false,
};

/// `kAutofillBetterMetadataRandomizationAndThrottling`.
pub static AUTOFILL_BETTER_METADATA_RANDOMIZATION_AND_THROTTLING: Feature = Feature {
    name: "AutofillBetterMetadataRandomizationAndThrottling",
    enabled_by_default: true,
};

/// `kAutofillBlockCertErrorExceptions`.
pub static AUTOFILL_BLOCK_CERT_ERROR_EXCEPTIONS: Feature = Feature {
    name: "AutofillBlockCertErrorExceptions",
    enabled_by_default: true,
};

/// `kAutofillBrowserSidePreviewActor`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_ACTOR: Feature = Feature {
    name: "AutofillBrowserSidePreviewActor",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewAutocomplete`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_AUTOCOMPLETE: Feature = Feature {
    name: "AutofillBrowserSidePreviewAutocomplete",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewGeometry`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_GEOMETRY: Feature = Feature {
    name: "AutofillBrowserSidePreviewGeometry",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewPasswordFillOnLoad`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_PASSWORD_FILL_ON_LOAD: Feature = Feature {
    name: "AutofillBrowserSidePreviewPasswordFillOnLoad",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewPasswordGeneration`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_PASSWORD_GENERATION: Feature = Feature {
    name: "AutofillBrowserSidePreviewPasswordGeneration",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewPasswordSuggestions`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_PASSWORD_SUGGESTIONS: Feature = Feature {
    name: "AutofillBrowserSidePreviewPasswordSuggestions",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewPersonalData`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_PERSONAL_DATA: Feature = Feature {
    name: "AutofillBrowserSidePreviewPersonalData",
    enabled_by_default: false,
};

/// `kAutofillBrowserSidePreviewUndo`.
pub static AUTOFILL_BROWSER_SIDE_PREVIEW_UNDO: Feature = Feature {
    name: "AutofillBrowserSidePreviewUndo",
    enabled_by_default: true,
};

/// `kAutofillComplementCountryUsingPhoneNumber`.
pub static AUTOFILL_COMPLEMENT_COUNTRY_USING_PHONE_NUMBER: Feature = Feature {
    name: "AutofillComplementCountryUsingPhoneNumber",
    enabled_by_default: false,
};

/// `kAutofillCustomFormControlExtraction`.
pub static AUTOFILL_CUSTOM_FORM_CONTROL_EXTRACTION: Feature = Feature {
    name: "AutofillCustomFormControlExtraction",
    enabled_by_default: false,
};

/// `kAutofillCustomFormControlScripts`.
pub static AUTOFILL_CUSTOM_FORM_CONTROL_SCRIPTS: Feature = Feature {
    name: "AutofillCustomFormControlScripts",
    enabled_by_default: false,
};

/// `kAutofillDeferSameDocumentSubmissionInference`.
pub static AUTOFILL_DEFER_SAME_DOCUMENT_SUBMISSION_INFERENCE: Feature = Feature {
    name: "AutofillDeferSameDocumentSubmissionInference",
    enabled_by_default: false,
};

/// `kAutofillDisableAddressImport`.
pub static AUTOFILL_DISABLE_ADDRESS_IMPORT: Feature = Feature {
    name: "AutofillDisableAddressImport",
    enabled_by_default: false,
};

/// `kAutofillDisableFilling`.
pub static AUTOFILL_DISABLE_FILLING: Feature = Feature {
    name: "AutofillDisableFilling",
    enabled_by_default: false,
};

/// `kAutofillDisallowCountryCodeFilling`.
pub static AUTOFILL_DISALLOW_COUNTRY_CODE_FILLING: Feature = Feature {
    name: "AutofillDisallowCountryCodeFilling",
    enabled_by_default: false,
};

/// `kAutofillDisallowMoreHyphenLikeLabels`.
pub static AUTOFILL_DISALLOW_MORE_HYPHEN_LIKE_LABELS: Feature = Feature {
    name: "AutofillDisallowMoreHyphenLikeLabels",
    enabled_by_default: false,
};

/// `kAutofillEnableAblationStudy`.
pub static AUTOFILL_ENABLE_ABLATION_STUDY: Feature = Feature {
    name: "AutofillEnableAblationStudy",
    enabled_by_default: false,
};

/// `kAutofillEnableAddressFieldParserNG`.
pub static AUTOFILL_ENABLE_ADDRESS_FIELD_PARSER_NG: Feature = Feature {
    name: "AutofillEnableAddressFieldParserNG",
    enabled_by_default: false,
};

/// `kAutofillEnableAutofillSettingsEnterprisePolicy`.
pub static AUTOFILL_ENABLE_AUTOFILL_SETTINGS_ENTERPRISE_POLICY: Feature = Feature {
    name: "AutofillEnableAutofillSettingsEnterprisePolicy",
    enabled_by_default: false,
};

/// `kAutofillEnableEntryLimitInPopup`.
pub static AUTOFILL_ENABLE_ENTRY_LIMIT_IN_POPUP: Feature = Feature {
    name: "AutofillEnableEntryLimitInPopup",
    enabled_by_default: true,
};

/// `kAutofillEnableExpandIbanRegexPattern`.
pub static AUTOFILL_ENABLE_EXPAND_IBAN_REGEX_PATTERN: Feature = Feature {
    name: "AutofillEnableExpandIbanRegexPattern",
    enabled_by_default: false,
};

/// `kAutofillEnableExpirationDateImprovements`.
pub static AUTOFILL_ENABLE_EXPIRATION_DATE_IMPROVEMENTS: Feature = Feature {
    name: "AutofillEnableExpirationDateImprovements",
    enabled_by_default: false,
};

/// `kAutofillEnableGermanTransliteration`.
pub static AUTOFILL_ENABLE_GERMAN_TRANSLITERATION: Feature = Feature {
    name: "AutofillEnableGermanTransliteration",
    enabled_by_default: false,
};

/// `kAutofillEnableImportOfUnchangedValuesForCountryAndState`.
pub static AUTOFILL_ENABLE_IMPORT_OF_UNCHANGED_VALUES_FOR_COUNTRY_AND_STATE: Feature = Feature {
    name: "AutofillEnableImportOfUnchangedValuesForCountryAndState",
    enabled_by_default: false,
};

/// `kAutofillEnableImportWhenMultiplePhoneNumbers`.
pub static AUTOFILL_ENABLE_IMPORT_WHEN_MULTIPLE_PHONE_NUMBERS: Feature = Feature {
    name: "AutofillEnableImportWhenMultiplePhoneNumbers",
    enabled_by_default: false,
};

/// `kAutofillEnableKeyboardAccessoryOnSearchFields`.
pub static AUTOFILL_ENABLE_KEYBOARD_ACCESSORY_ON_SEARCH_FIELDS: Feature = Feature {
    name: "AutofillEnableKeyboardAccessoryOnSearchFields",
    enabled_by_default: false,
};

/// `kAutofillEnableOneTimeCodeHeuristics`.
pub static AUTOFILL_ENABLE_ONE_TIME_CODE_HEURISTICS: Feature = Feature {
    name: "AutofillEnableOneTimeCodeHeuristics",
    enabled_by_default: false,
};

/// `kAutofillEnableSingleFieldExtractionOnInadmissibleUrls`.
pub static AUTOFILL_ENABLE_SINGLE_FIELD_EXTRACTION_ON_INADMISSIBLE_URLS: Feature = Feature {
    name: "AutofillEnableSingleFieldExtractionOnInadmissibleUrls",
    enabled_by_default: true,
};

/// `kAutofillEnableWalletDisclosureNoticePublicPass`.
pub static AUTOFILL_ENABLE_WALLET_DISCLOSURE_NOTICE_PUBLIC_PASS: Feature = Feature {
    name: "AutofillEnableWalletDisclosureNoticePublicPass",
    enabled_by_default: true,
};

/// `kAutofillEnableWalletReminderNoticePublicPass`.
pub static AUTOFILL_ENABLE_WALLET_REMINDER_NOTICE_PUBLIC_PASS: Feature = Feature {
    name: "AutofillEnableWalletReminderNoticePublicPass",
    enabled_by_default: false,
};

/// `kAutofillExtendZipCodeValidation`.
pub static AUTOFILL_EXTEND_ZIP_CODE_VALIDATION: Feature = Feature {
    name: "AutofillExtendZipCodeValidation",
    enabled_by_default: false,
};

/// `kAutofillExtractOnlyNonAdFrames`.
pub static AUTOFILL_EXTRACT_ONLY_NON_AD_FRAMES: Feature = Feature {
    name: "AutofillExtractOnlyNonAdFrames",
    enabled_by_default: false,
};

/// `kAutofillExtractShadowDomIframes`.
pub static AUTOFILL_EXTRACT_SHADOW_DOM_IFRAMES: Feature = Feature {
    name: "AutofillExtractShadowDomIframes",
    enabled_by_default: false,
};

/// `kAutofillFixLabelGenerationForStreetAddress`.
pub static AUTOFILL_FIX_LABEL_GENERATION_FOR_STREET_ADDRESS: Feature = Feature {
    name: "AutofillFixLabelGenerationForStreetAddress",
    enabled_by_default: true,
};

/// `kAutofillFixParseMonthFromString`.
pub static AUTOFILL_FIX_PARSE_MONTH_FROM_STRING: Feature = Feature {
    name: "AutofillFixParseMonthFromString",
    enabled_by_default: false,
};

/// `kAutofillFixRewriterRules`.
pub static AUTOFILL_FIX_REWRITER_RULES: Feature = Feature {
    name: "AutofillFixRewriterRules",
    enabled_by_default: true,
};

/// `kAutofillFixStateCountryMisclassification`.
pub static AUTOFILL_FIX_STATE_COUNTRY_MISCLASSIFICATION: Feature = Feature {
    name: "AutofillFixStateCountryMisclassification",
    enabled_by_default: true,
};

/// `kAutofillGmailOtpPreLaunchMetrics`.
pub static AUTOFILL_GMAIL_OTP_PRE_LAUNCH_METRICS: Feature = Feature {
    name: "AutofillGmailOtpPreLaunchMetrics",
    enabled_by_default: true,
};

/// `kAutofillGreekRegexes`.
pub static AUTOFILL_GREEK_REGEXES: Feature = Feature {
    name: "AutofillGreekRegexes",
    enabled_by_default: true,
};

/// `kAutofillGuardEmptyUpdatePrompts`.
pub static AUTOFILL_GUARD_EMPTY_UPDATE_PROMPTS: Feature = Feature {
    name: "AutofillGuardEmptyUpdatePrompts",
    enabled_by_default: true,
};

/// `kAutofillHideSuggestionsOnFocusChange`.
pub static AUTOFILL_HIDE_SUGGESTIONS_ON_FOCUS_CHANGE: Feature = Feature {
    name: "AutofillHideSuggestionsOnFocusChange",
    enabled_by_default: false,
};

/// `kAutofillIgnoreLayoutInducedScrollEvents`.
pub static AUTOFILL_IGNORE_LAYOUT_INDUCED_SCROLL_EVENTS: Feature = Feature {
    name: "AutofillIgnoreLayoutInducedScrollEvents",
    enabled_by_default: false,
};

/// `kAutofillImproveClassificationForTwoWordLastNames`.
pub static AUTOFILL_IMPROVE_CLASSIFICATION_FOR_TWO_WORD_LAST_NAMES: Feature = Feature {
    name: "AutofillImproveClassificationForTwoWordLastNames",
    enabled_by_default: false,
};

/// `kAutofillImproveZipCodeRegexPrecision`.
pub static AUTOFILL_IMPROVE_ZIP_CODE_REGEX_PRECISION: Feature = Feature {
    name: "AutofillImproveZipCodeRegexPrecision",
    enabled_by_default: false,
};

/// `kAutofillIntroduceGlobalEmptyValueRewriterRules`.
pub static AUTOFILL_INTRODUCE_GLOBAL_EMPTY_VALUE_REWRITER_RULES: Feature = Feature {
    name: "AutofillIntroduceGlobalEmptyValueRewriterRules",
    enabled_by_default: false,
};

/// `kAutofillLabelSensitiveAutocomplete`.
pub static AUTOFILL_LABEL_SENSITIVE_AUTOCOMPLETE: Feature = Feature {
    name: "AutofillLabelSensitiveAutocomplete",
    enabled_by_default: false,
};

/// `kAutofillLogStoredProfileScriptMetrics`.
pub static AUTOFILL_LOG_STORED_PROFILE_SCRIPT_METRICS: Feature = Feature {
    name: "AutofillLogStoredProfileScriptMetrics",
    enabled_by_default: true,
};

/// `kAutofillMergeAddressAndAutocompleteEmailSuggestions`.
pub static AUTOFILL_MERGE_ADDRESS_AND_AUTOCOMPLETE_EMAIL_SUGGESTIONS: Feature = Feature {
    name: "AutofillMergeAddressAndAutocompleteEmailSuggestions",
    enabled_by_default: false,
};

/// `kAutofillModelPredictions`.
pub static AUTOFILL_MODEL_PREDICTIONS: Feature = Feature {
    name: "AutofillModelPredictions",
    enabled_by_default: false,
};

/// `kAutofillMoveSmallFormLogicToClient`.
pub static AUTOFILL_MOVE_SMALL_FORM_LOGIC_TO_CLIENT: Feature = Feature {
    name: "AutofillMoveSmallFormLogicToClient",
    enabled_by_default: false,
};

/// `kAutofillNewSuggestionGeneration`.
pub static AUTOFILL_NEW_SUGGESTION_GENERATION: Feature = Feature {
    name: "AutofillNewSuggestionGeneration",
    enabled_by_default: true,
};

/// `kAutofillOmitOptionalTrunkPrefix`.
pub static AUTOFILL_OMIT_OPTIONAL_TRUNK_PREFIX: Feature = Feature {
    name: "AutofillOmitOptionalTrunkPrefix",
    enabled_by_default: false,
};

/// `kAutofillOnlyConsiderSingleFieldFormsAsSearchForms`.
pub static AUTOFILL_ONLY_CONSIDER_SINGLE_FIELD_FORMS_AS_SEARCH_FORMS: Feature = Feature {
    name: "AutofillOnlyConsiderSingleFieldFormsAsSearchForms",
    enabled_by_default: false,
};

/// `kAutofillOptimizeSuggestionGeneration`.
pub static AUTOFILL_OPTIMIZE_SUGGESTION_GENERATION: Feature = Feature {
    name: "AutofillOptimizeSuggestionGeneration",
    enabled_by_default: false,
};

/// `kAutofillOtpCoordinator`.
pub static AUTOFILL_OTP_COORDINATOR: Feature = Feature {
    name: "AutofillOtpCoordinator",
    enabled_by_default: false,
};

/// `kAutofillPageLanguageDetection`.
pub static AUTOFILL_PAGE_LANGUAGE_DETECTION: Feature = Feature {
    name: "AutofillPageLanguageDetection",
    enabled_by_default: false,
};

/// `kAutofillParseMonthFromStringByWordBoundary`.
pub static AUTOFILL_PARSE_MONTH_FROM_STRING_BY_WORD_BOUNDARY: Feature = Feature {
    name: "AutofillParseMonthFromStringByWordBoundary",
    enabled_by_default: true,
};

/// `kAutofillPaymentsFieldSwapping`.
pub static AUTOFILL_PAYMENTS_FIELD_SWAPPING: Feature = Feature {
    name: "AutofillPaymentsFieldSwapping",
    enabled_by_default: false,
};

/// `kAutofillPdf`.
pub static AUTOFILL_PDF: Feature = Feature {
    name: "AutofillPdf",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustAddressSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_ADDRESS_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustAddressSurvey",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustAutofillAiSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_AUTOFILL_AI_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustAutofillAiSurvey",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustCreditCardSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_CREDIT_CARD_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustCreditCardSurvey",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustFedCmAcceptedSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_FED_CM_ACCEPTED_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustFedCmAcceptedSurvey",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustFedCmAutoReauthnSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_FED_CM_AUTO_REAUTHN_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustFedCmAutoReauthnSurvey",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustFedCmDismissedSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_FED_CM_DISMISSED_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustFedCmDismissedSurvey",
    enabled_by_default: false,
};

/// `kAutofillPersonalizationAndTrustOneTimePasswordDismissedSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_ONE_TIME_PASSWORD_DISMISSED_SURVEY: Feature =
    Feature {
        name: "AutofillPersonalizationAndTrustOneTimePasswordDismissedSurvey",
        enabled_by_default: false,
    };

/// `kAutofillPersonalizationAndTrustOneTimePasswordFilledSurvey`.
pub static AUTOFILL_PERSONALIZATION_AND_TRUST_ONE_TIME_PASSWORD_FILLED_SURVEY: Feature = Feature {
    name: "AutofillPersonalizationAndTrustOneTimePasswordFilledSurvey",
    enabled_by_default: false,
};

/// `kAutofillPolicyControlledFeatureAutofill`.
pub static AUTOFILL_POLICY_CONTROLLED_FEATURE_AUTOFILL: Feature = Feature {
    name: "AutofillPolicyControlledFeatureAutofill",
    enabled_by_default: false,
};

/// `kAutofillPolicyControlledFeatureManualText`.
pub static AUTOFILL_POLICY_CONTROLLED_FEATURE_MANUAL_TEXT: Feature = Feature {
    name: "AutofillPolicyControlledFeatureManualText",
    enabled_by_default: false,
};

/// `kAutofillPopupDisallowSimultaneousHtmlFormPopup`.
pub static AUTOFILL_POPUP_DISALLOW_SIMULTANEOUS_HTML_FORM_POPUP: Feature = Feature {
    name: "AutofillPopupDisallowSimultaneousHtmlFormPopup",
    enabled_by_default: false,
};

/// `kAutofillPopupDontAcceptNonVisibleEnoughSuggestion`.
pub static AUTOFILL_POPUP_DONT_ACCEPT_NON_VISIBLE_ENOUGH_SUGGESTION: Feature = Feature {
    name: "AutofillPopupDontAcceptNonVisibleEnoughSuggestion",
    enabled_by_default: false,
};

/// `kAutofillPopupPauseOcclusionOnHide`.
pub static AUTOFILL_POPUP_PAUSE_OCCLUSION_ON_HIDE: Feature = Feature {
    name: "AutofillPopupPauseOcclusionOnHide",
    enabled_by_default: true,
};

/// `kAutofillPopupUseDeleteSoon`.
pub static AUTOFILL_POPUP_USE_DELETE_SOON: Feature = Feature {
    name: "AutofillPopupUseDeleteSoon",
    enabled_by_default: false,
};

/// `kAutofillPostTaskAfterFillOrPreviewForm`.
pub static AUTOFILL_POST_TASK_AFTER_FILL_OR_PREVIEW_FORM: Feature = Feature {
    name: "AutofillPostTaskAfterFillOrPreviewForm",
    enabled_by_default: false,
};

/// `kAutofillPrioritizePaymentsSaveOverAutofillAi`.
pub static AUTOFILL_PRIORITIZE_PAYMENTS_SAVE_OVER_AUTOFILL_AI: Feature = Feature {
    name: "AutofillPrioritizePaymentsSaveOverAutofillAi",
    enabled_by_default: false,
};

/// `kAutofillQueryPerIframeStructuralSignatures`.
pub static AUTOFILL_QUERY_PER_IFRAME_STRUCTURAL_SIGNATURES: Feature = Feature {
    name: "AutofillQueryPerIframeStructuralSignatures",
    enabled_by_default: false,
};

/// `kAutofillRecordAutocompleteTableStats`.
pub static AUTOFILL_RECORD_AUTOCOMPLETE_TABLE_STATS: Feature = Feature {
    name: "AutofillRecordAutocompleteTableStats",
    enabled_by_default: false,
};

/// `kAutofillRegionalizedPrivatePassesUxRefine`.
pub static AUTOFILL_REGIONALIZED_PRIVATE_PASSES_UX_REFINE: Feature = Feature {
    name: "AutofillRegionalizedPrivatePassesUxRefine",
    enabled_by_default: false,
};

/// `kAutofillReplaceFormElementObserver`.
pub static AUTOFILL_REPLACE_FORM_ELEMENT_OBSERVER: Feature = Feature {
    name: "AutofillReplaceFormElementObserver",
    enabled_by_default: false,
};

/// `kAutofillRequireFocusInFrameForSuggestions`.
pub static AUTOFILL_REQUIRE_FOCUS_IN_FRAME_FOR_SUGGESTIONS: Feature = Feature {
    name: "AutofillRequireFocusInFrameForSuggestions",
    enabled_by_default: false,
};

/// `kAutofillRequireSameDocument`.
pub static AUTOFILL_REQUIRE_SAME_DOCUMENT: Feature = Feature {
    name: "AutofillRequireSameDocument",
    enabled_by_default: true,
};

/// `kAutofillRestrictRefillFieldTypes`.
pub static AUTOFILL_RESTRICT_REFILL_FIELD_TYPES: Feature = Feature {
    name: "AutofillRestrictRefillFieldTypes",
    enabled_by_default: true,
};

/// `kAutofillServerExperimentalSignatures`.
pub static AUTOFILL_SERVER_EXPERIMENTAL_SIGNATURES: Feature = Feature {
    name: "AutofillServerExperimentalSignatures",
    enabled_by_default: true,
};

/// `kAutofillServerUploadMoreData`.
pub static AUTOFILL_SERVER_UPLOAD_MORE_DATA: Feature = Feature {
    name: "AutofillServerUploadMoreData",
    enabled_by_default: true,
};

/// `kAutofillShowGmailOtpSuggestions`.
pub static AUTOFILL_SHOW_GMAIL_OTP_SUGGESTIONS: Feature = Feature {
    name: "AutofillShowGmailOtpSuggestions",
    enabled_by_default: false,
};

/// `kAutofillSkipOtpFieldValueMatching`.
pub static AUTOFILL_SKIP_OTP_FIELD_VALUE_MATCHING: Feature = Feature {
    name: "AutofillSkipOtpFieldValueMatching",
    enabled_by_default: true,
};

/// `kAutofillStricterPhoneExtensionRegex`.
pub static AUTOFILL_STRICTER_PHONE_EXTENSION_REGEX: Feature = Feature {
    name: "AutofillStricterPhoneExtensionRegex",
    enabled_by_default: false,
};

/// `kAutofillSupportCombinedZipAndCityFR`.
pub static AUTOFILL_SUPPORT_COMBINED_ZIP_AND_CITY_FR: Feature = Feature {
    name: "AutofillSupportCombinedZipAndCityFR",
    enabled_by_default: false,
};

/// `kAutofillSupportSplitZipCode`.
pub static AUTOFILL_SUPPORT_SPLIT_ZIP_CODE: Feature = Feature {
    name: "AutofillSupportSplitZipCode",
    enabled_by_default: false,
};

/// `kAutofillSupportStandaloneZipCodeGlobally`.
pub static AUTOFILL_SUPPORT_STANDALONE_ZIP_CODE_GLOBALLY: Feature = Feature {
    name: "AutofillSupportStandaloneZipCodeGlobally",
    enabled_by_default: false,
};

/// `kAutofillThrottleAskForValuesToFillByTriggerSource`.
pub static AUTOFILL_THROTTLE_ASK_FOR_VALUES_TO_FILL_BY_TRIGGER_SOURCE: Feature = Feature {
    name: "AutofillThrottleAskForValuesToFillByTriggerSource",
    enabled_by_default: true,
};

/// `kAutofillThrottleBruteForceProbing`.
pub static AUTOFILL_THROTTLE_BRUTE_FORCE_PROBING: Feature = Feature {
    name: "AutofillThrottleBruteForceProbing",
    enabled_by_default: true,
};

/// `kAutofillTrackSelectFieldEdits`.
pub static AUTOFILL_TRACK_SELECT_FIELD_EDITS: Feature = Feature {
    name: "AutofillTrackSelectFieldEdits",
    enabled_by_default: false,
};

/// `kAutofillUKMExperimentalFields`.
pub static AUTOFILL_UKM_EXPERIMENTAL_FIELDS: Feature = Feature {
    name: "AutofillUKMExperimentalFields",
    enabled_by_default: false,
};

/// `kAutofillUploadPerIframeStructuralSignatures`.
pub static AUTOFILL_UPLOAD_PER_IFRAME_STRUCTURAL_SIGNATURES: Feature = Feature {
    name: "AutofillUploadPerIframeStructuralSignatures",
    enabled_by_default: false,
};

/// `kAutofillUseCOAddressModel`.
pub static AUTOFILL_USE_CO_ADDRESS_MODEL: Feature = Feature {
    name: "AutofillUseCOAddressModel",
    enabled_by_default: false,
};

/// `kAutofillUseFieldRendererIdsInPasswordGeneration`.
pub static AUTOFILL_USE_FIELD_RENDERER_IDS_IN_PASSWORD_GENERATION: Feature = Feature {
    name: "AutofillUseFieldRendererIdsInPasswordGeneration",
    enabled_by_default: true,
};

/// `kAutofillUseINAddressModel`.
pub static AUTOFILL_USE_IN_ADDRESS_MODEL: Feature = Feature {
    name: "AutofillUseINAddressModel",
    enabled_by_default: false,
};

/// `kAutofillUseNegativePatternForAllAttributes`.
pub static AUTOFILL_USE_NEGATIVE_PATTERN_FOR_ALL_ATTRIBUTES: Feature = Feature {
    name: "AutofillUseNegativePatternForAllAttributes",
    enabled_by_default: false,
};

/// `kAutofillUseOriginalPayloadIos`.
pub static AUTOFILL_USE_ORIGINAL_PAYLOAD_IOS: Feature = Feature {
    name: "AutofillUseOriginalPayloadIos",
    enabled_by_default: true,
};

/// `kAutofillUseStructuralSignatureInsteadOfSecondary`.
pub static AUTOFILL_USE_STRUCTURAL_SIGNATURE_INSTEAD_OF_SECONDARY: Feature = Feature {
    name: "AutofillUseStructuralSignatureInsteadOfSecondary",
    enabled_by_default: true,
};

/// `kAutofillWipeInvalidNameStructure`.
pub static AUTOFILL_WIPE_INVALID_NAME_STRUCTURE: Feature = Feature {
    name: "AutofillWipeInvalidNameStructure",
    enabled_by_default: false,
};

/// `kBetterValidationForStringsFromRenderer`.
pub static BETTER_VALIDATION_FOR_STRINGS_FROM_RENDERER: Feature = Feature {
    name: "BetterValidationForStringsFromRenderer",
    enabled_by_default: false,
};

/// `kFieldClassificationModelCaching`.
pub static FIELD_CLASSIFICATION_MODEL_CACHING: Feature = Feature {
    name: "FieldClassificationModelCaching",
    enabled_by_default: false,
};

/// `kGlicActorAutofill`.
pub static GLIC_ACTOR_AUTOFILL: Feature = Feature {
    name: "GlicActorAutofill",
    enabled_by_default: false,
};

/// `kManageContactInfoPerceptionSurvey`.
pub static MANAGE_CONTACT_INFO_PERCEPTION_SURVEY: Feature = Feature {
    name: "ManageContactInfoPerceptionSurvey",
    enabled_by_default: false,
};

/// `kManageIdentityDocsPerceptionSurvey`.
pub static MANAGE_IDENTITY_DOCS_PERCEPTION_SURVEY: Feature = Feature {
    name: "ManageIdentityDocsPerceptionSurvey",
    enabled_by_default: false,
};

/// `kManagePasswordsPerceptionSurvey`.
pub static MANAGE_PASSWORDS_PERCEPTION_SURVEY: Feature = Feature {
    name: "ManagePasswordsPerceptionSurvey",
    enabled_by_default: false,
};

/// `kManagePaymentsPerceptionSurvey`.
pub static MANAGE_PAYMENTS_PERCEPTION_SURVEY: Feature = Feature {
    name: "ManagePaymentsPerceptionSurvey",
    enabled_by_default: false,
};

/// `kManageTravelPerceptionSurvey`.
pub static MANAGE_TRAVEL_PERCEPTION_SURVEY: Feature = Feature {
    name: "ManageTravelPerceptionSurvey",
    enabled_by_default: false,
};

/// `kManageYourSavedInfoPerceptionSurvey`.
pub static MANAGE_YOUR_SAVED_INFO_PERCEPTION_SURVEY: Feature = Feature {
    name: "ManageYourSavedInfoPerceptionSurvey",
    enabled_by_default: false,
};

/// `kResetNativePointerInCreditCardAuthDialog`.
pub static RESET_NATIVE_POINTER_IN_CREDIT_CARD_AUTH_DIALOG: Feature = Feature {
    name: "ResetNativePointerInCreditCardAuthDialog",
    enabled_by_default: true,
};

/// `kSuggestionManageButtonSplitForEnhancedAutofill`.
pub static SUGGESTION_MANAGE_BUTTON_SPLIT_FOR_ENHANCED_AUTOFILL: Feature = Feature {
    name: "SuggestionManageButtonSplitForEnhancedAutofill",
    enabled_by_default: true,
};

/// `kUseSettingsAddressEditorInPaymentsRequest`.
pub static USE_SETTINGS_ADDRESS_EDITOR_IN_PAYMENTS_REQUEST: Feature = Feature {
    name: "UseSettingsAddressEditorInPaymentsRequest",
    enabled_by_default: false,
};

/// `kAutofillAiWalletPrivatePasses`.
/// Country-restricted in C++; see the module documentation.
pub static AUTOFILL_AI_WALLET_PRIVATE_PASSES: Feature = Feature {
    name: "AutofillAiWalletPrivatePasses",
    enabled_by_default: true,
};

/// `kAutofillAmbientAutofill`.
/// Country-restricted in C++; see the module documentation.
pub static AUTOFILL_AMBIENT_AUTOFILL: Feature = Feature {
    name: "AutofillAmbientAutofill",
    enabled_by_default: false,
};

/// `kAutofillAmbientAutofillFilterEntitiesWithoutSource`.
/// Country-restricted in C++; see the module documentation.
pub static AUTOFILL_AMBIENT_AUTOFILL_FILTER_ENTITIES_WITHOUT_SOURCE: Feature = Feature {
    name: "AutofillAmbientAutofillFilterEntitiesWithoutSource",
    enabled_by_default: false,
};

/// `kAutofillAmbientAutofillSpiiCache`.
/// Country-restricted in C++; see the module documentation.
pub static AUTOFILL_AMBIENT_AUTOFILL_SPII_CACHE: Feature = Feature {
    name: "AutofillAmbientAutofillSpiiCache",
    enabled_by_default: false,
};

/// `kAutofillAmbientAutofillSuppression`.
/// Country-restricted in C++; see the module documentation.
pub static AUTOFILL_AMBIENT_AUTOFILL_SUPPRESSION: Feature = Feature {
    name: "AutofillAmbientAutofillSuppression",
    enabled_by_default: false,
};

/// `kAutofillAiDedupeEntities`.
pub static AUTOFILL_AI_DEDUPE_ENTITIES: Feature = Feature {
    name: "AutofillAiDedupeEntities",
    enabled_by_default: true,
};

/// `kAutofillAiReauthRequired`.
pub static AUTOFILL_AI_REAUTH_REQUIRED: Feature = Feature {
    name: "AutofillAiReauthRequired",
    enabled_by_default: true,
};

/// `kAutofillAiServerModel`.
pub static AUTOFILL_AI_SERVER_MODEL: Feature = Feature {
    name: "AutofillAiServerModel",
    enabled_by_default: true,
};

/// `kAutofillAiVoteForFormatStringsForFlightNumbers`.
pub static AUTOFILL_AI_VOTE_FOR_FORMAT_STRINGS_FOR_FLIGHT_NUMBERS: Feature = Feature {
    name: "AutofillAiVoteForFormatStringsForFlightNumbers",
    enabled_by_default: true,
};

/// `kAutofillAiWalletFlightReservation`.
pub static AUTOFILL_AI_WALLET_FLIGHT_RESERVATION: Feature = Feature {
    name: "AutofillAiWalletFlightReservation",
    enabled_by_default: true,
};

/// `kAutofillAiWalletVehicleRegistration`.
pub static AUTOFILL_AI_WALLET_VEHICLE_REGISTRATION: Feature = Feature {
    name: "AutofillAiWalletVehicleRegistration",
    enabled_by_default: true,
};

/// `kAutofillAiWithDataSchema`.
pub static AUTOFILL_AI_WITH_DATA_SCHEMA: Feature = Feature {
    name: "AutofillAiWithDataSchema",
    enabled_by_default: true,
};

/// `kAutofillActorModeExtraInformationPreamble`.
pub static AUTOFILL_ACTOR_MODE_EXTRA_INFORMATION_PREAMBLE: FeatureParam<&'static str> =
    FeatureParam {
        feature: &AUTOFILL_ACTOR_MODE,
        name: "AutofillActorModeExtraInformationPreamble",
        default: "The user chose to fill the following information into the form:",
    };

/// `kAutofillOnTypingMinNumberCharactersToMatch`.
pub static AUTOFILL_ON_TYPING_MIN_NUMBER_CHARACTERS_TO_MATCH: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING,
    name: "min_number_characters_to_match",
    default: 3,
};

/// `kAutofillOnTypingMaxNumberCharactersToMatch`.
pub static AUTOFILL_ON_TYPING_MAX_NUMBER_CHARACTERS_TO_MATCH: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING,
    name: "max_number_characters_to_match",
    default: 10,
};

/// `kAutofillOnTypingMinMissingCharactersNumber`.
pub static AUTOFILL_ON_TYPING_MIN_MISSING_CHARACTERS_NUMBER: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING,
    name: "min_missing_characters_number",
    default: 5,
};

/// `kAutofillOnTypingFieldTypes`.
pub static AUTOFILL_ON_TYPING_FIELD_TYPES: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING,
    name: "field_types",
    default: "9-83-30-60-36-13-33-7",
};

/// `kAutofillOnTypingAllowOnlyOnUnclassifiedFields`.
pub static AUTOFILL_ON_TYPING_ALLOW_ONLY_ON_UNCLASSIFIED_FIELDS: FeatureParam<bool> =
    FeatureParam {
        feature: &AUTOFILL_ADDRESS_SUGGESTIONS_ON_TYPING,
        name: "allow_only_on_unclassified_fields",
        default: false,
    };

/// `kAutofillAiIgnoreGeoIpAllowlist`.
pub static AUTOFILL_AI_IGNORE_GEO_IP_ALLOWLIST: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_AI_IGNORE_GEO_IP,
    name: "autofill_ai_geo_ip_allowlist",
    default: "",
};

/// `kAutofillAiIgnoreGeoIpBlocklist`.
pub static AUTOFILL_AI_IGNORE_GEO_IP_BLOCKLIST: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_AI_IGNORE_GEO_IP,
    name: "autofill_ai_geo_ip_blocklist",
    default: "",
};

/// `kAutofillAiSavePromptSurveyAcceptedTriggerId`.
pub static AUTOFILL_AI_SAVE_PROMPT_SURVEY_ACCEPTED_TRIGGER_ID: FeatureParam<&'static str> =
    FeatureParam {
        feature: &AUTOFILL_AI_SAVE_PROMPT_SURVEY,
        name: "autofill_ai_walletable_entity_save_prompt_survey_accepted_trigger_id",
        default: "",
    };

/// `kAutofillAiSavePromptSurveyDeclinedTriggerId`.
pub static AUTOFILL_AI_SAVE_PROMPT_SURVEY_DECLINED_TRIGGER_ID: FeatureParam<&'static str> =
    FeatureParam {
        feature: &AUTOFILL_AI_SAVE_PROMPT_SURVEY,
        name: "autofill_ai_walletable_entity_save_prompt_survey_declined_trigger_id",
        default: "",
    };

/// `kAutofillAiServerModelCacheAge`.
pub static AUTOFILL_AI_SERVER_MODEL_CACHE_AGE: FeatureParam<TimeDelta> = FeatureParam {
    feature: &AUTOFILL_AI_SERVER_MODEL,
    name: "autofill_ai_model_cache_age",
    default: TimeDelta::from_days(7),
};

/// `kAutofillAiServerModelCacheSize`.
pub static AUTOFILL_AI_SERVER_MODEL_CACHE_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_AI_SERVER_MODEL,
    name: "autofill_ai_model_cache_size",
    default: 100,
};

/// `kAutofillAiServerModelExecutionTimeout`.
pub static AUTOFILL_AI_SERVER_MODEL_EXECUTION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &AUTOFILL_AI_SERVER_MODEL,
    name: "autofill_ai_model_execution_timeout",
    default: TimeDelta::from_secs(60),
};

/// `kAutofillAiServerModelSendPageContent`.
pub static AUTOFILL_AI_SERVER_MODEL_SEND_PAGE_CONTENT: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_AI_SERVER_MODEL,
    name: "autofill_ai_model_send_apc",
    default: true,
};

/// `kAutofillAiServerModelSendPageUrl`.
pub static AUTOFILL_AI_SERVER_MODEL_SEND_PAGE_URL: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_AI_SERVER_MODEL,
    name: "autofill_ai_model_send_page_url",
    default: false,
};

/// `kAutofillAiServerModelUseCacheResults`.
pub static AUTOFILL_AI_SERVER_MODEL_USE_CACHE_RESULTS: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_AI_SERVER_MODEL,
    name: "autofill_ai_model_use_cache_results",
    default: true,
};

/// `kAutofillAiWalletPassBranding2026StringVariant`.
pub static AUTOFILL_AI_WALLET_PASS_BRANDING2026_STRING_VARIANT: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_AI_WALLET_PASS_BRANDING2026,
    name: "string_variant",
    default: 0,
};

/// `kAutofillAmbientAutofillSupportedEntityTypes`.
pub static AUTOFILL_AMBIENT_AUTOFILL_SUPPORTED_ENTITY_TYPES: FeatureParam<&'static str> =
    FeatureParam {
        feature: &AUTOFILL_AMBIENT_AUTOFILL,
        name: "ambient_autofill_supported_entity_types",
        default: "Vehicle,Flight Reservation,Order,Shipment",
    };

/// `kAutofillAmbientAutofillPrefetchedEntitiesAndSignalsCacheTTL`.
pub static AUTOFILL_AMBIENT_AUTOFILL_PREFETCHED_ENTITIES_AND_SIGNALS_CACHE_TTL: FeatureParam<
    TimeDelta,
> = FeatureParam {
    feature: &AUTOFILL_AMBIENT_AUTOFILL,
    name: "ambient_autofill_prefetched_entities_cache_ttl",
    default: TimeDelta::from_minutes(30),
};

/// `kAutofillAmbientAutofillUnmaskedSpiiCacheTTL`.
pub static AUTOFILL_AMBIENT_AUTOFILL_UNMASKED_SPII_CACHE_TTL: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &AUTOFILL_AMBIENT_AUTOFILL,
        name: "ambient_autofill_unmasked_spii_cache_ttl",
        default: TimeDelta::from_minutes(1),
    };

/// `kAutofillAblationStudyEnabledForAddressesParam`.
pub static AUTOFILL_ABLATION_STUDY_ENABLED_FOR_ADDRESSES_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
    name: "enabled_for_addresses",
    default: false,
};

/// `kAutofillAblationStudyEnabledForPaymentsParam`.
pub static AUTOFILL_ABLATION_STUDY_ENABLED_FOR_PAYMENTS_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
    name: "enabled_for_payments",
    default: false,
};

/// `kAutofillAblationStudyAblationWeightPerMilleParam`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille",
        default: 0,
    };

/// `kAutofillAblationStudyAblationWeightPerMilleList1Param`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_LIST1_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille_param1",
        default: 0,
    };

/// `kAutofillAblationStudyAblationWeightPerMilleList2Param`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_LIST2_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille_param2",
        default: 0,
    };

/// `kAutofillAblationStudyAblationWeightPerMilleList3Param`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_LIST3_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille_param3",
        default: 0,
    };

/// `kAutofillAblationStudyAblationWeightPerMilleList4Param`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_LIST4_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille_param4",
        default: 0,
    };

/// `kAutofillAblationStudyAblationWeightPerMilleList5Param`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_LIST5_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille_param5",
        default: 0,
    };

/// `kAutofillAblationStudyAblationWeightPerMilleList6Param`.
pub static AUTOFILL_ABLATION_STUDY_ABLATION_WEIGHT_PER_MILLE_LIST6_PARAM: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
        name: "ablation_weight_per_mille_param6",
        default: 0,
    };

/// `kAutofillAblationStudyIsDryRun`.
pub static AUTOFILL_ABLATION_STUDY_IS_DRY_RUN: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_ENABLE_ABLATION_STUDY,
    name: "ablation_study_is_dry_run",
    default: false,
};

/// `kAutofillLabelSensitiveAutocompleteMigrationGeneration`.
pub static AUTOFILL_LABEL_SENSITIVE_AUTOCOMPLETE_MIGRATION_GENERATION: FeatureParam<i32> =
    FeatureParam {
        feature: &AUTOFILL_LABEL_SENSITIVE_AUTOCOMPLETE,
        name: "autocomplete_label_sensitive_migration_generation",
        default: 0,
    };

/// `kAutofillModelPredictionsAreActive`.
pub static AUTOFILL_MODEL_PREDICTIONS_ARE_ACTIVE: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_MODEL_PREDICTIONS,
    name: "model_active",
    default: false,
};

/// `kAutofillModelPredictionsSmallFormRules`.
pub static AUTOFILL_MODEL_PREDICTIONS_SMALL_FORM_RULES: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_MODEL_PREDICTIONS,
    name: "small_form_rules",
    default: false,
};

/// `kAutofillThrottleBruteForceProbingMaxTokens`.
pub static AUTOFILL_THROTTLE_BRUTE_FORCE_PROBING_MAX_TOKENS: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_THROTTLE_BRUTE_FORCE_PROBING,
    name: "AutofillThrottleBruteForceProbingMaxTokens",
    default: 15,
};

/// `kAutofillThrottleBruteForceProbingReplenishRate`.
pub static AUTOFILL_THROTTLE_BRUTE_FORCE_PROBING_REPLENISH_RATE: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &AUTOFILL_THROTTLE_BRUTE_FORCE_PROBING,
        name: "AutofillThrottleBruteForceProbingReplenishRate",
        default: TimeDelta::from_millis(750),
    };

/// `kAutofillUKMExperimentalFieldsBucket0`.
pub static AUTOFILL_UKM_EXPERIMENTAL_FIELDS_BUCKET0: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_UKM_EXPERIMENTAL_FIELDS,
    name: "autofill_experimental_regex_bucket0",
    default: "",
};

/// `kAutofillUKMExperimentalFieldsBucket1`.
pub static AUTOFILL_UKM_EXPERIMENTAL_FIELDS_BUCKET1: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_UKM_EXPERIMENTAL_FIELDS,
    name: "autofill_experimental_regex_bucket1",
    default: "",
};

/// `kAutofillUKMExperimentalFieldsBucket2`.
pub static AUTOFILL_UKM_EXPERIMENTAL_FIELDS_BUCKET2: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_UKM_EXPERIMENTAL_FIELDS,
    name: "autofill_experimental_regex_bucket2",
    default: "",
};

/// `kAutofillUKMExperimentalFieldsBucket3`.
pub static AUTOFILL_UKM_EXPERIMENTAL_FIELDS_BUCKET3: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_UKM_EXPERIMENTAL_FIELDS,
    name: "autofill_experimental_regex_bucket3",
    default: "",
};

/// `kAutofillUKMExperimentalFieldsBucket4`.
pub static AUTOFILL_UKM_EXPERIMENTAL_FIELDS_BUCKET4: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_UKM_EXPERIMENTAL_FIELDS,
    name: "autofill_experimental_regex_bucket4",
    default: "",
};

/// `kGlicActorAutofillFillingTimeout`.
pub static GLIC_ACTOR_AUTOFILL_FILLING_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &GLIC_ACTOR_AUTOFILL,
    name: "glic-actor-autofill-filling-timeout",
    default: TimeDelta::from_secs(2),
};

/// `kGlicActorAutofillMaximumTimeout`.
pub static GLIC_ACTOR_AUTOFILL_MAXIMUM_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &GLIC_ACTOR_AUTOFILL,
    name: "glic-actor-autofill-maximum-timeout",
    default: TimeDelta::from_minutes(1),
};
