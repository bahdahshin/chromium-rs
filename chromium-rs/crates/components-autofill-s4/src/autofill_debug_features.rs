// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_debug_features.h` and
//! `.cc`: the feature flags for manual debugging and testing. They are not
//! meant to be rolled out.
//!
//! The C++ `BASE_FEATURE_PARAM` for a string is a [`FeatureParam<&str>`] read
//! with [`FeatureParam::get_string`]. The `kAutofillForceActorMode` default is
//! the same on iOS and on other systems, so there is one value.

use chromium_base::feature::{Feature, FeatureParam};

/// `kAutofillAiAlwaysShowPrivateAiNotice`.
pub static AUTOFILL_AI_ALWAYS_SHOW_PRIVATE_AI_NOTICE: Feature = Feature {
    name: "AutofillAiAlwaysShowPrivateAiNotice",
    enabled_by_default: false,
};

/// `kAutofillAiDisableReauthRequirement`.
pub static AUTOFILL_AI_DISABLE_REAUTH_REQUIREMENT: Feature = Feature {
    name: "AutofillAiDisableReauthRequirement",
    enabled_by_default: false,
};

/// `kAutofillAiForceOptIn`.
pub static AUTOFILL_AI_FORCE_OPT_IN: Feature = Feature {
    name: "AutofillAiForceOptIn",
    enabled_by_default: false,
};

/// `kAutofillCapturedSiteTestsMetricsScraper`.
pub static AUTOFILL_CAPTURED_SITE_TESTS_METRICS_SCRAPER: Feature = Feature {
    name: "AutofillCapturedSiteTestsMetricsScraper",
    enabled_by_default: false,
};

/// `kAutofillCapturedSiteTestsMetricsScraperOutputDir`: the directory to write
/// the results into.
pub static AUTOFILL_CAPTURED_SITE_TESTS_METRICS_SCRAPER_OUTPUT_DIR: FeatureParam<&'static str> =
    FeatureParam {
        feature: &AUTOFILL_CAPTURED_SITE_TESTS_METRICS_SCRAPER,
        name: "output_dir",
        default: "/tmp/",
    };

/// `kAutofillCapturedSiteTestsMetricsScraperHistogramRegex`: a regex matching
/// the histogram names to dump. Empty means all histograms.
pub static AUTOFILL_CAPTURED_SITE_TESTS_METRICS_SCRAPER_HISTOGRAM_REGEX: FeatureParam<
    &'static str,
> = FeatureParam {
    feature: &AUTOFILL_CAPTURED_SITE_TESTS_METRICS_SCRAPER,
    name: "histogram_regex",
    default: "",
};

/// `kAutofillCapturedSiteTestsUseAutofillFlow`.
pub static AUTOFILL_CAPTURED_SITE_TESTS_USE_AUTOFILL_FLOW: Feature = Feature {
    name: "AutofillCapturedSiteTestsUseAutofillFlow",
    enabled_by_default: false,
};

/// `kAutofillDisableProfileUpdates`.
pub static AUTOFILL_DISABLE_PROFILE_UPDATES: Feature = Feature {
    name: "AutofillDisableProfileUpdates",
    enabled_by_default: false,
};

/// `kAutofillDisableSilentProfileUpdates`.
pub static AUTOFILL_DISABLE_SILENT_PROFILE_UPDATES: Feature = Feature {
    name: "AutofillDisableSilentProfileUpdates",
    enabled_by_default: false,
};

/// `kAutofillDisableSuggestionStrikeDatabase`: the kill switch for suppressing
/// suggestions based on the strike database.
pub static AUTOFILL_DISABLE_SUGGESTION_STRIKE_DATABASE: Feature = Feature {
    name: "AutofillDisableSuggestionStrikeDatabase",
    enabled_by_default: false,
};

/// `kAutofillForceActorMode`: `ChromeAutofillClient` always behaves as if
/// there is an active `ActorTask`.
pub static AUTOFILL_FORCE_ACTOR_MODE: Feature = Feature {
    name: "AutofillForceActorMode",
    enabled_by_default: false,
};

/// `kAutofillLogToTerminal`: logs the content of chrome://autofill-internals to
/// the terminal.
pub static AUTOFILL_LOG_TO_TERMINAL: Feature = Feature {
    name: "AutofillLogToTerminal",
    enabled_by_default: false,
};

/// `kAutofillOverridePredictions`: overrides for the Autofill server
/// predictions.
pub static AUTOFILL_OVERRIDE_PREDICTIONS: Feature = Feature {
    name: "AutofillOverridePredictions",
    enabled_by_default: false,
};

/// `kAutofillOverridePredictionsSpecification`: the override specification in
/// string form.
pub static AUTOFILL_OVERRIDE_PREDICTIONS_SPECIFICATION: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_OVERRIDE_PREDICTIONS,
    name: "spec",
    default: "",
};

/// `kAutofillOverridePredictionsJson`: the override specification in
/// Base64-encoded JSON.
pub static AUTOFILL_OVERRIDE_PREDICTIONS_JSON: FeatureParam<&'static str> = FeatureParam {
    feature: &AUTOFILL_OVERRIDE_PREDICTIONS,
    name: "json",
    default: "",
};

/// `kAutofillPdfAllowDriverCreation`: allows creating `ContentAutofillDriver`
/// in PDF renderer processes, for local development and testing only.
pub static AUTOFILL_PDF_ALLOW_DRIVER_CREATION: Feature = Feature {
    name: "AutofillPdfAllowDriverCreation",
    enabled_by_default: false,
};

/// `kAutofillServerCommunication`: enables or disables the communication with
/// the Autofill server, mostly for hermetic testing.
pub static AUTOFILL_SERVER_COMMUNICATION: Feature = Feature {
    name: "AutofillServerCommunication",
    enabled_by_default: true,
};

/// `kAutofillServerCommunicationExperimentId`: when non-zero, the value is
/// attached as an experiment ID to all predictions requests.
pub static AUTOFILL_SERVER_COMMUNICATION_EXPERIMENT_ID: FeatureParam<i32> = FeatureParam {
    feature: &AUTOFILL_SERVER_COMMUNICATION,
    name: "experiment_id",
    default: 0,
};

/// `kAutofillShowTypePredictions`: attaches the autofill type predictions to
/// their respective element in the DOM.
pub static AUTOFILL_SHOW_TYPE_PREDICTIONS: Feature = Feature {
    name: "AutofillShowTypePredictions",
    enabled_by_default: false,
};

/// `kAutofillShowTypePredictionsVerboseParam`: whether the verbose version of
/// the feature is used. It adds aria labels and descriptions, and the values
/// and texts of select options.
pub static AUTOFILL_SHOW_TYPE_PREDICTIONS_VERBOSE_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_SHOW_TYPE_PREDICTIONS,
    name: "verbose",
    default: false,
};

/// `kAutofillShowTypePredictionsAsTitleParam`: whether the autofill information
/// is shown as the `title` of the form field elements.
pub static AUTOFILL_SHOW_TYPE_PREDICTIONS_AS_TITLE_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &AUTOFILL_SHOW_TYPE_PREDICTIONS,
    name: "as-title",
    default: false,
};

/// `kAutofillSkipDeduplicationRequirements`: forces the deduplication pipeline
/// to run on every startup.
pub static AUTOFILL_SKIP_DEDUPLICATION_REQUIREMENTS: Feature = Feature {
    name: "AutofillSkipDeduplicationRequirements",
    enabled_by_default: false,
};

/// `kAutofillUnionTypesSingleTypeInAutofillInformation`: keeps a single
/// `FieldType` in the "autofill-information" attribute.
pub static AUTOFILL_UNION_TYPES_SINGLE_TYPE_IN_AUTOFILL_INFORMATION: Feature = Feature {
    name: "AutofillUnionTypesSingleTypeInAutofillInformation",
    enabled_by_default: false,
};

/// `kAutofillUploadThrottling`: limits uploading a form to the Autofill server
/// more than once over a `kAutofillUploadThrottlingPeriodInDays` period.
pub static AUTOFILL_UPLOAD_THROTTLING: Feature = Feature {
    name: "AutofillUploadThrottling",
    enabled_by_default: true,
};

/// `kFakeWalletApiResponses`: enables the fake Wallet HTTP client for testing.
pub static FAKE_WALLET_API_RESPONSES: Feature = Feature {
    name: "FakeWalletApiResponses",
    enabled_by_default: false,
};

/// `kFakeWalletApiResponsesDelayMs`: the simulated network delay in
/// milliseconds. The default is one second.
pub static FAKE_WALLET_API_RESPONSES_DELAY_MS: FeatureParam<i32> = FeatureParam {
    feature: &FAKE_WALLET_API_RESPONSES,
    name: "delay_ms",
    default: 1000,
};

/// `kFakeWalletApiResponsesSimulateFailure`: forces the fake requests to fail.
pub static FAKE_WALLET_API_RESPONSES_SIMULATE_FAILURE: FeatureParam<bool> = FeatureParam {
    feature: &FAKE_WALLET_API_RESPONSES,
    name: "simulate_failure",
    default: false,
};

/// `kShowDomNodeIDs`: shows the DOM node ID of elements.
pub static SHOW_DOM_NODE_IDS: Feature = Feature {
    name: "ShowDomNodeIDs",
    enabled_by_default: false,
};
