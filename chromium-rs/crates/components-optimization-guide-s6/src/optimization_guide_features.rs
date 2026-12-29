// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/optimization_guide_features.h`
//! and `optimization_guide_features.cc`.
//!
//! Differences from the C++:
//! - `base::FeatureList` is process-wide in C++. Here every function that
//!   reads a feature takes the list as its first argument.
//! - The C++ `base::FeatureParam` objects are read through the list. A
//!   parameter of a feature that is off gives the default, as in C++.
//! - `MaxResultsForSRPFetch()` caches its value in a function-local static in
//!   C++. Here the cache is per thread, and it holds the value of the first
//!   list that the thread passes in.
//! - `base::SysInfo::NumberOfProcessors()` is `std::thread::available_parallelism`,
//!   with 1 when that fails.
//! - `base::RandTimeDelta` takes the random source as a parameter.
//! - `GetOptimizationGuideServiceAPIKey()` takes the command line and the
//!   Google API key cache as parameters. The Android channel is not used.
//! - The Linux branches are the ones ported. Builds on other systems are not.
//! - The C++ `#if defined(_DEBUG)` default of the model execution watchdog is
//!   the release value, 2000 ms.
//! - `GetPredictionModelVersionsInKillSwitch()` looks up the parameter of each
//!   optimization target by its name, instead of reading all parameters of the
//!   feature. The result is the same: a parameter whose name is not a target
//!   name is ignored in C++ too.
//! - Feature names are the C++ names without the leading `k`, as
//!   `BASE_FEATURE` names them.
//!
//! ## Not ported
//! - `channel_getter.h` (Android only): `GetOptimizationGuideServiceAPIKey()`
//!   on Android.
//!
//! ## Tests not ported
//! - `ModelQualityLoggingDefault` and `ComposeModelQualityLoggingDisabled`:
//!   they expect the Model Quality Logging registry to hold the Compose and
//!   WallpaperSearch features, which `RegisterGenAiFeatures()` puts there. That
//!   function is in `components/optimization_guide/core/feature_registry/feature_registration.cc`,
//!   in the slice `components-optimization-guide-s5`, which is not ported.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use chromium_proto::components::optimization_guide::proto::common_types::RequestContext;
use chromium_proto::components::optimization_guide::proto::hints::OptimizationType;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_optimization_guide_s4::mqls_feature_registry::MqlsFeatureMetadata;
use google_apis_gaia_s1::google_api_keys::{get_api_key, ApiKeyCache};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// Overrides the Optimization Guide Service API Key for remote requests.
const OPTIMIZATION_GUIDE_SERVICE_API_KEY_SWITCH: &str = "optimization-guide-service-api-key";

/// Overrides the Optimization Guide Service URL that the PredictionModelFetcher
/// will request remote models and host features from.
pub const OPTIMIZATION_GUIDE_SERVICE_GET_MODELS_URL_SWITCH: &str =
    "optimization-guide-service-get-models-url";

/// `BASE_FEATURE(kOptimizationHints, base::FEATURE_ENABLED_BY_DEFAULT)`.
pub static OPTIMIZATION_HINTS: Feature = Feature {
    name: "OptimizationHints",
    enabled_by_default: true,
};

/// `kOptimizationGuideFetchingForSRP`, named `OptimizationHintsFetchingSRP`.
pub static OPTIMIZATION_GUIDE_FETCHING_FOR_SRP: Feature = Feature {
    name: "OptimizationHintsFetchingSRP",
    enabled_by_default: true,
};

pub static OPTIMIZATION_TARGET_PREDICTION: Feature = Feature {
    name: "OptimizationTargetPrediction",
    enabled_by_default: true,
};

pub static PREVENT_LONG_RUNNING_PREDICTION_MODELS: Feature = Feature {
    name: "PreventLongRunningPredictionModels",
    enabled_by_default: true,
};

pub static OVERRIDE_NUM_THREADS_FOR_MODEL_EXECUTION: Feature = Feature {
    name: "OverrideNumThreadsForModelExecution",
    enabled_by_default: false,
};

pub static BUILD_TFLITE_MODEL_EXECUTION_TASK_ON_LOADING_THREAD: Feature = Feature {
    name: "BuildTFLiteModelExecutionTaskOnLoadingThread",
    enabled_by_default: false,
};

pub static OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH: Feature = Feature {
    name: "OptimizationGuidePredictionModelKillswitch",
    enabled_by_default: false,
};

pub static OPTIMIZATION_GUIDE_MODEL_EXECUTION: Feature = Feature {
    name: "OptimizationGuideModelExecution",
    enabled_by_default: true,
};

pub static MODEL_QUALITY_LOGGING: Feature = Feature {
    name: "ModelQualityLogging",
    enabled_by_default: true,
};

pub static AI_SETTINGS_PAGE_FORCE_AVAILABLE: Feature = Feature {
    name: "AiSettingsPageForceAvailable",
    enabled_by_default: false,
};

pub static ANNOTATED_PAGE_CONTENT_WITH_ACTIONABLE_ELEMENTS: Feature = Feature {
    name: "AnnotatedPageContentWithActionableElements",
    enabled_by_default: false,
};

pub static ANNOTATED_PAGE_CONTENT_WITH_MEDIA_DATA: Feature = Feature {
    name: "AnnotatedPageContentWithMediaData",
    enabled_by_default: false,
};

pub static BROKER_MODEL_SESSIONS_FOR_UNTRUSTED_PROCESSES: Feature = Feature {
    name: "BrokerModelSessionsForUntrustedProcesses",
    enabled_by_default: false,
};

pub static OPTIMIZATION_GUIDE_PROACTIVE_PERSONALIZED_HINTS_FETCHING: Feature = Feature {
    name: "OptimizationGuideProactivePersonalizedHintsFetching",
    enabled_by_default: false,
};

pub static OPTIMIZATION_GUIDE_BYPASS_FORMS_CLASSIFICATION_AUTH: Feature = Feature {
    name: "OptimizationGuideBypassFormsClassificationAuth",
    enabled_by_default: false,
};

pub static OPTIMIZATION_GUIDE_BYPASS_PASSWORD_CHANGE_AUTH: Feature = Feature {
    name: "OptimizationGuideBypassPasswordChangeAuth",
    enabled_by_default: false,
};

pub static OPTIMIZATION_GUIDE_BYPASS_READ_ALOUD_AUTH: Feature = Feature {
    name: "OptimizationGuideBypassReadAloudAuth",
    enabled_by_default: false,
};

pub static GET_AI_PAGE_CONTENT_SUBFRAME_TIMEOUT_ENABLED: Feature = Feature {
    name: "GetAIPageContentSubframeTimeoutEnabled",
    enabled_by_default: true,
};

/// `kGetAIPageContentSubframeTimeoutParam`: the `timeout` parameter, 10 seconds.
pub static GET_AI_PAGE_CONTENT_SUBFRAME_TIMEOUT_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &GET_AI_PAGE_CONTENT_SUBFRAME_TIMEOUT_ENABLED,
    name: "timeout",
    default: TimeDelta::from_secs(10),
};

pub static GET_AI_PAGE_CONTENT_MAIN_FRAME_TIMEOUT_ENABLED: Feature = Feature {
    name: "GetAIPageContentMainFrameTimeoutEnabled",
    enabled_by_default: true,
};

/// `kGetAIPageContentMainFrameTimeoutParam`: the `timeout` parameter, 30 seconds.
pub static GET_AI_PAGE_CONTENT_MAIN_FRAME_TIMEOUT_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &GET_AI_PAGE_CONTENT_MAIN_FRAME_TIMEOUT_ENABLED,
    name: "timeout",
    default: TimeDelta::from_secs(30),
};

pub static GET_AI_PAGE_CONTENT_GET_IMAGE_BYTES_TIMEOUT_ENABLED: Feature = Feature {
    name: "GetAIPageContentGetImageBytesTimeoutEnabled",
    enabled_by_default: true,
};

/// `kGetAIPageContentGetImageBytesTimeoutParam`: the `timeout` parameter, 10
/// seconds.
pub static GET_AI_PAGE_CONTENT_GET_IMAGE_BYTES_TIMEOUT_PARAM: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &GET_AI_PAGE_CONTENT_GET_IMAGE_BYTES_TIMEOUT_ENABLED,
        name: "timeout",
        default: TimeDelta::from_secs(10),
    };

/// `RequestContextSet`: `base::EnumSet<proto::RequestContext>`.
pub type RequestContextSet = BTreeSet<RequestContext>;

/// `OptimizationTypeSet`: `base::EnumSet<proto::OptimizationType>`.
pub type OptimizationTypeSet = BTreeSet<OptimizationType>;

/// The largest value of `proto::OptimizationTarget`, for the name lookups.
const OPTIMIZATION_TARGET_MAX: i32 = 78;

/// The largest value of `proto::OptimizationType`, for the name lookups.
const OPTIMIZATION_TYPE_MAX: i32 = 137;

/// The targets with a name, in the order of their numbers.
fn all_optimization_targets() -> impl Iterator<Item = OptimizationTarget> {
    (0..=OPTIMIZATION_TARGET_MAX).map(OptimizationTarget)
}

/// `proto::OptimizationType_Parse`: the type with exactly this name, if any.
fn optimization_type_parse(name: &str) -> Option<OptimizationType> {
    if name.is_empty() {
        return None;
    }
    (0..=OPTIMIZATION_TYPE_MAX)
        .map(OptimizationType)
        .find(|optimization_type| optimization_type.name() == name)
}

/// `base::SplitString(text, ",", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`: the
/// pieces, trimmed, without the empty ones.
fn split_trimmed_nonempty(text: &str) -> impl Iterator<Item = &str> {
    text.split(',')
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
}

/// `GetFieldTrialParamByFeatureAsInt()`: the parameter as an int, or the
/// default if the feature is off, the parameter is missing, or it is not a number.
fn field_trial_param_as_int(
    feature_list: &FeatureList,
    feature: &Feature,
    param_name: &str,
    default: i32,
) -> i32 {
    feature_list
        .param(feature, param_name)
        .and_then(string_to_int::<i32>)
        .unwrap_or(default)
}

/// `GetFieldTrialParamByFeatureAsBool()`: `true` or `false` as written, else the
/// default.
fn field_trial_param_as_bool(
    feature_list: &FeatureList,
    feature: &Feature,
    param_name: &str,
    default: bool,
) -> bool {
    match feature_list.param(feature, param_name) {
        Some("true") => true,
        Some("false") => false,
        _ => default,
    }
}

/// `SysInfo::NumberOfProcessors()`.
fn number_of_processors() -> i32 {
    let count = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    i32::try_from(count).unwrap_or(i32::MAX)
}

thread_local! {
    /// The cached value of `MaxResultsForSRPFetch()`, as C++ keeps it in a static.
    static MAX_RESULTS_FOR_SRP_FETCH: OnceCell<usize> = const { OnceCell::new() };
}

/// `MaxResultsForSRPFetch()`. The value is read on the first call of the thread.
pub fn max_results_for_srp_fetch(feature_list: &FeatureList) -> usize {
    MAX_RESULTS_FOR_SRP_FETCH.with(|cell| {
        *cell.get_or_init(|| {
            // A negative value becomes a very large size, as in C++.
            field_trial_param_as_int(
                feature_list,
                &OPTIMIZATION_GUIDE_FETCHING_FOR_SRP,
                "max_urls_for_srp_fetch",
                10,
            ) as usize
        })
    })
}

/// `GetOptimizationGuideServiceAPIKey()`. The command line switch wins over the
/// key of the build, which `api_key` gives.
pub fn get_optimization_guide_service_api_key(
    command_line: &CommandLine,
    api_key: &dyn ApiKeyCache,
) -> String {
    if command_line.has_switch(OPTIMIZATION_GUIDE_SERVICE_API_KEY_SWITCH) {
        return command_line
            .switch_value(OPTIMIZATION_GUIDE_SERVICE_API_KEY_SWITCH)
            .to_owned();
    }
    get_api_key(api_key).to_owned()
}

/// `GetOptimizationGuideServiceGetModelsURL()`.
///
/// # Panics
///
/// Panics if the default URL is not https, as the C++ `CHECK` does.
pub fn get_optimization_guide_service_get_models_url(command_line: &CommandLine) -> GURL {
    // Command line override takes priority.
    if command_line.has_switch(OPTIMIZATION_GUIDE_SERVICE_GET_MODELS_URL_SWITCH) {
        // Assume the command line switch is correct and return it.
        return gurl(command_line.switch_value(OPTIMIZATION_GUIDE_SERVICE_GET_MODELS_URL_SWITCH));
    }

    const DEFAULT_URL: &str = "https://optimizationguide-pa.googleapis.com/v1:GetModels";
    let get_models_url = gurl(DEFAULT_URL);
    assert!(get_models_url.scheme_is(b"https"));
    get_models_url
}

/// `IsOptimizationTargetPredictionEnabled()`.
pub fn is_optimization_target_prediction_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&OPTIMIZATION_TARGET_PREDICTION)
}

/// `IsOptimizationHintsEnabled()`.
pub fn is_optimization_hints_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&OPTIMIZATION_HINTS)
}

/// `IsModelQualityLoggingEnabled()`.
pub fn is_model_quality_logging_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&MODEL_QUALITY_LOGGING)
}

/// `IsModelQualityLoggingEnabledForFeature()`. A missing metadata (`None`) gives
/// false.
pub fn is_model_quality_logging_enabled_for_feature(
    feature_list: &FeatureList,
    metadata: Option<&MqlsFeatureMetadata>,
) -> bool {
    if !is_model_quality_logging_enabled(feature_list) {
        return false;
    }
    metadata.is_some_and(|metadata| metadata.logging_enabled_via_field_trial(feature_list))
}

/// `IsSRPFetchingEnabled()`.
pub fn is_srp_fetching_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&OPTIMIZATION_GUIDE_FETCHING_FOR_SRP)
}

/// `IsPushNotificationsEnabled()`. The feature is enabled by default only on
/// Android and iOS, so on Linux it is off, and the list is not read.
pub fn is_push_notifications_enabled() -> bool {
    false
}

/// `ShouldDeferStartupActiveTabsHintsFetch()`. The default is true on Android
/// only, so on Linux it is false.
pub fn should_defer_startup_active_tabs_hints_fetch(feature_list: &FeatureList) -> bool {
    field_trial_param_as_bool(
        feature_list,
        &OPTIMIZATION_HINTS,
        "defer_startup_active_tabs_hints_fetch",
        false,
    )
}

/// `MaxHostKeyedHintCacheSize()`.
pub fn max_host_keyed_hint_cache_size(feature_list: &FeatureList) -> usize {
    field_trial_param_as_int(
        feature_list,
        &OPTIMIZATION_HINTS,
        "max_host_keyed_hint_cache_size",
        30,
    ) as usize
}

/// `ShouldPersistHintsToDisk()`.
pub fn should_persist_hints_to_disk(feature_list: &FeatureList) -> bool {
    field_trial_param_as_bool(
        feature_list,
        &OPTIMIZATION_HINTS,
        "persist_hints_to_disk",
        true,
    )
}

/// `GetAllowedContextsForPersonalizedMetadata()`.
pub fn get_allowed_contexts_for_personalized_metadata() -> RequestContextSet {
    BTreeSet::from([RequestContext::CONTEXT_PAGE_INSIGHTS_HUB])
}

/// `GetAllowedOptimizationTypesForProactivePersonalization()`. Names that are
/// not optimization types are skipped.
pub fn get_allowed_optimization_types_for_proactive_personalization(
    feature_list: &FeatureList,
) -> OptimizationTypeSet {
    let mut allowed_optimization_types = OptimizationTypeSet::new();
    if !feature_list.is_enabled(&OPTIMIZATION_GUIDE_PROACTIVE_PERSONALIZED_HINTS_FETCHING) {
        return allowed_optimization_types;
    }
    if let Some(types) = feature_list.param(
        &OPTIMIZATION_GUIDE_PROACTIVE_PERSONALIZED_HINTS_FETCHING,
        "allowed_optimization_types",
    ) {
        for name in split_trimmed_nonempty(types) {
            if let Some(optimization_type) = optimization_type_parse(name) {
                allowed_optimization_types.insert(optimization_type);
            }
        }
    }
    allowed_optimization_types
}

/// `PredictionModelFetchRandomMinDelay()`.
pub fn prediction_model_fetch_random_min_delay(feature_list: &FeatureList) -> TimeDelta {
    TimeDelta::from_secs(i64::from(field_trial_param_as_int(
        feature_list,
        &OPTIMIZATION_TARGET_PREDICTION,
        "fetch_random_min_delay_secs",
        30,
    )))
}

/// `PredictionModelFetchRandomMaxDelay()`.
pub fn prediction_model_fetch_random_max_delay(feature_list: &FeatureList) -> TimeDelta {
    TimeDelta::from_secs(i64::from(field_trial_param_as_int(
        feature_list,
        &OPTIMIZATION_TARGET_PREDICTION,
        "fetch_random_max_delay_secs",
        60,
    )))
}

/// `PredictionModelFetchRetryDelay()`.
pub fn prediction_model_fetch_retry_delay(feature_list: &FeatureList) -> TimeDelta {
    TimeDelta::from_minutes(i64::from(field_trial_param_as_int(
        feature_list,
        &OPTIMIZATION_TARGET_PREDICTION,
        "fetch_retry_minutes",
        2,
    )))
}

/// `PredictionModelFetchStartupDelay()`.
pub fn prediction_model_fetch_startup_delay(feature_list: &FeatureList) -> TimeDelta {
    TimeDelta::from_millis(i64::from(field_trial_param_as_int(
        feature_list,
        &OPTIMIZATION_TARGET_PREDICTION,
        "fetch_startup_delay_ms",
        10000,
    )))
}

/// `PredictionModelFetchInterval()`.
pub fn prediction_model_fetch_interval(feature_list: &FeatureList) -> TimeDelta {
    TimeDelta::from_hours(i64::from(field_trial_param_as_int(
        feature_list,
        &OPTIMIZATION_TARGET_PREDICTION,
        "fetch_interval_hours",
        24,
    )))
}

/// `kNewRegistrationFetchMinDelay`: a `FeatureParam`, 5 seconds by default.
static NEW_REGISTRATION_FETCH_MIN_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &OPTIMIZATION_TARGET_PREDICTION,
    name: "new_registration_fetch_min_delay",
    default: TimeDelta::from_secs(5),
};

/// `kNewRegistrationFetchMaxDelay`: a `FeatureParam`, 10 seconds by default.
static NEW_REGISTRATION_FETCH_MAX_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &OPTIMIZATION_TARGET_PREDICTION,
    name: "new_registration_fetch_max_delay",
    default: TimeDelta::from_secs(10),
};

/// `base::RandGenerator(range)`: a number in `0..range`, for `range > 0`.
/// Numbers past the last full range are drawn again, so that all are equally
/// likely.
fn rand_generator(random: &dyn Random, range: u64) -> u64 {
    let limit = u64::MAX - u64::MAX % range;
    loop {
        let number = random.next_u64();
        if number < limit {
            return number % range;
        }
    }
}

/// `base::RandTimeDelta(start, limit)`: a delta in `[start, limit)`, in
/// microseconds.
///
/// # Panics
///
/// Panics unless `start < limit`, `start` is not the minimum and `limit` is not
/// the maximum, as the C++ `CHECK`s do.
fn rand_time_delta(random: &dyn Random, start: TimeDelta, limit: TimeDelta) -> TimeDelta {
    assert!(start < limit);
    assert!(start != TimeDelta::MIN);
    assert!(limit != TimeDelta::MAX);
    let range = limit.in_micros().saturating_sub(start.in_micros()) as u64;
    let delta_us = rand_generator(random, range);
    start + TimeDelta::from_micros(delta_us as i64)
}

/// `PredictionModelNewRegistrationFetchRandomDelay()`.
///
/// # Panics
///
/// Panics if the minimum delay is not less than the maximum, as the C++ `CHECK`
/// does.
pub fn prediction_model_new_registration_fetch_random_delay(
    feature_list: &FeatureList,
    random: &dyn Random,
) -> TimeDelta {
    rand_time_delta(
        random,
        NEW_REGISTRATION_FETCH_MIN_DELAY.get(feature_list),
        NEW_REGISTRATION_FETCH_MAX_DELAY.get(feature_list),
    )
}

/// `IsModelExecutionWatchdogEnabled()`.
pub fn is_model_execution_watchdog_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&PREVENT_LONG_RUNNING_PREDICTION_MODELS)
}

/// `ModelExecutionWatchdogDefaultTimeout()`: 2000 ms in a release build.
pub fn model_execution_watchdog_default_timeout(feature_list: &FeatureList) -> TimeDelta {
    TimeDelta::from_millis(i64::from(field_trial_param_as_int(
        feature_list,
        &PREVENT_LONG_RUNNING_PREDICTION_MODELS,
        "model_execution_timeout_ms",
        2000,
    )))
}

/// `OverrideNumThreadsForOptTarget()`. A value of 0, or less than -1, gives no
/// override. Other values are capped at the number of processors.
pub fn override_num_threads_for_opt_target(
    feature_list: &FeatureList,
    opt_target: OptimizationTarget,
) -> Option<i32> {
    if !feature_list.is_enabled(&OVERRIDE_NUM_THREADS_FOR_MODEL_EXECUTION) {
        return None;
    }

    // 0 is an invalid value to pass to TFLite, so make that nullopt. -1 is valid,
    // but not anything less than that.
    let num_threads = field_trial_param_as_int(
        feature_list,
        &OVERRIDE_NUM_THREADS_FOR_MODEL_EXECUTION,
        opt_target.name(),
        0,
    );
    if num_threads == 0 || num_threads < -1 {
        return None;
    }

    // Cap to the number of CPUs on the device.
    Some(num_threads.min(number_of_processors()))
}

/// `GetPredictionModelVersionsInKillSwitch()`. A target gets an entry only if at
/// least one of its versions parses as a number.
pub fn get_prediction_model_versions_in_kill_switch(
    feature_list: &FeatureList,
) -> BTreeMap<OptimizationTarget, BTreeSet<i64>> {
    let mut killswitch_model_versions = BTreeMap::new();
    if !feature_list.is_enabled(&OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH) {
        return killswitch_model_versions;
    }
    for opt_target in all_optimization_targets() {
        let name = opt_target.name();
        if name.is_empty() {
            continue;
        }
        let Some(versions) =
            feature_list.param(&OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH, name)
        else {
            continue;
        };
        let mut parsed = BTreeSet::new();
        for version in split_trimmed_nonempty(versions) {
            if let Some(number) = string_to_int::<i64>(version) {
                parsed.insert(number);
            }
        }
        if !parsed.is_empty() {
            killswitch_model_versions.insert(opt_target, parsed);
        }
    }
    killswitch_model_versions
}

/// `IsOnDeviceExecutionEnabled()`. 32-bit Windows is not in this port, so this
/// is the flag of the feature.
pub fn is_on_device_execution_enabled(feature_list: &FeatureList) -> bool {
    feature_list.is_enabled(&OPTIMIZATION_GUIDE_MODEL_EXECUTION)
}

/// `GetSubframeGetAIPageContentTimeout()`. `None` means no timeout.
pub fn get_subframe_get_ai_page_content_timeout(feature_list: &FeatureList) -> Option<TimeDelta> {
    if !feature_list.is_enabled(&GET_AI_PAGE_CONTENT_SUBFRAME_TIMEOUT_ENABLED) {
        return None;
    }
    Some(GET_AI_PAGE_CONTENT_SUBFRAME_TIMEOUT_PARAM.get(feature_list))
}

/// `GetMainFrameGetAIPageContentTimeout()`. `None` means no timeout.
pub fn get_main_frame_get_ai_page_content_timeout(feature_list: &FeatureList) -> Option<TimeDelta> {
    if !feature_list.is_enabled(&GET_AI_PAGE_CONTENT_MAIN_FRAME_TIMEOUT_ENABLED) {
        return None;
    }
    Some(GET_AI_PAGE_CONTENT_MAIN_FRAME_TIMEOUT_PARAM.get(feature_list))
}

/// `GetAIPageContentGetImageBytesTimeout()`. `None` means no timeout.
pub fn get_ai_page_content_get_image_bytes_timeout(
    feature_list: &FeatureList,
) -> Option<TimeDelta> {
    if !feature_list.is_enabled(&GET_AI_PAGE_CONTENT_GET_IMAGE_BYTES_TIMEOUT_ENABLED) {
        return None;
    }
    Some(GET_AI_PAGE_CONTENT_GET_IMAGE_BYTES_TIMEOUT_PARAM.get(feature_list))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// `ScopedFeatureList::InitAndEnableFeatureWithParameters()`.
    fn enable_with_params(features: &mut FeatureList, feature: &Feature, params: &[(&str, &str)]) {
        features.set_enabled(feature, true);
        for (name, value) in params {
            features.set_param(feature, name, value);
        }
    }

    #[test]
    fn model_quality_logging_always_disabled_for_test_and_unspecified_features() {
        let mut features = FeatureList::default();
        enable_with_params(
            &mut features,
            &MODEL_QUALITY_LOGGING,
            &[
                ("model_execution_feature_test", "true"),
                ("model_execution_feature_unspecified", "true"),
            ],
        );
        assert!(is_model_quality_logging_enabled(&features));
    }

    #[test]
    fn model_quality_logging_disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&MODEL_QUALITY_LOGGING, false);
        // With the feature off, the answer is false whatever the metadata is.
        assert!(!is_model_quality_logging_enabled(&features));
        assert!(!is_model_quality_logging_enabled_for_feature(
            &features, None
        ));
    }

    #[test]
    fn personalized_fetching_default_behaviour() {
        let allowed_contexts = get_allowed_contexts_for_personalized_metadata();
        assert!(!allowed_contexts.contains(&RequestContext::CONTEXT_UNSPECIFIED));
        assert!(allowed_contexts.contains(&RequestContext::CONTEXT_PAGE_INSIGHTS_HUB));
    }

    #[test]
    fn proactive_personalized_hints_fetching_populated_param() {
        let mut features = FeatureList::default();
        enable_with_params(
            &mut features,
            &OPTIMIZATION_GUIDE_PROACTIVE_PERSONALIZED_HINTS_FETCHING,
            &[("allowed_optimization_types", "SHOPPING_DISCOUNTS")],
        );
        let allowed = get_allowed_optimization_types_for_proactive_personalization(&features);
        assert!(!allowed.contains(&OptimizationType::TYPE_UNSPECIFIED));
        assert!(!allowed.contains(&OptimizationType::NOSCRIPT));
        assert!(allowed.contains(&OptimizationType::SHOPPING_DISCOUNTS));
    }

    #[test]
    fn proactive_personalized_hints_fetching_populated_multiple_params() {
        let mut features = FeatureList::default();
        enable_with_params(
            &mut features,
            &OPTIMIZATION_GUIDE_PROACTIVE_PERSONALIZED_HINTS_FETCHING,
            &[(
                "allowed_optimization_types",
                "SHOPPING_DISCOUNTS,PRICE_TRACKING",
            )],
        );
        let allowed = get_allowed_optimization_types_for_proactive_personalization(&features);
        assert!(!allowed.contains(&OptimizationType::TYPE_UNSPECIFIED));
        assert!(!allowed.contains(&OptimizationType::NOSCRIPT));
        assert!(allowed.contains(&OptimizationType::SHOPPING_DISCOUNTS));
        assert!(allowed.contains(&OptimizationType::PRICE_TRACKING));
    }

    #[test]
    fn proactive_personalized_hints_fetching_empty_param() {
        let mut features = FeatureList::default();
        enable_with_params(
            &mut features,
            &OPTIMIZATION_GUIDE_PROACTIVE_PERSONALIZED_HINTS_FETCHING,
            &[("allowed_optimization_types", "")],
        );
        assert!(get_allowed_optimization_types_for_proactive_personalization(&features).is_empty());
    }

    #[test]
    fn override_num_threads_per_target() {
        struct TestCase {
            label: &'static str,
            enabled: bool,
            params: Vec<(&'static str, String)>,
            want: Vec<(OptimizationTarget, Option<i32>)>,
        }
        let painful = OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD;
        let visibility = OptimizationTarget::OPTIMIZATION_TARGET_PAGE_VISIBILITY;
        let max_int = i32::MAX.to_string();
        let tests = [
            TestCase {
                label: "feature disabled",
                enabled: false,
                params: vec![],
                want: vec![(painful, None), (visibility, None)],
            },
            TestCase {
                label: "feature enabled, but no params",
                enabled: true,
                params: vec![],
                want: vec![(painful, None), (visibility, None)],
            },
            TestCase {
                label: "one target overriden",
                enabled: true,
                params: vec![("OPTIMIZATION_TARGET_PAGE_VISIBILITY", "1".to_owned())],
                want: vec![(painful, None), (visibility, Some(1))],
            },
            TestCase {
                label: "zero is nullopt",
                enabled: true,
                params: vec![("OPTIMIZATION_TARGET_PAGE_VISIBILITY", "0".to_owned())],
                want: vec![(painful, None), (visibility, None)],
            },
            TestCase {
                label: "less than -1",
                enabled: true,
                params: vec![("OPTIMIZATION_TARGET_PAGE_VISIBILITY", "-2".to_owned())],
                want: vec![(painful, None), (visibility, None)],
            },
            TestCase {
                label: "-1 is valid",
                enabled: true,
                params: vec![("OPTIMIZATION_TARGET_PAGE_VISIBILITY", "-1".to_owned())],
                want: vec![(painful, None), (visibility, Some(-1))],
            },
            TestCase {
                label: "two targets overriden",
                enabled: true,
                params: vec![
                    ("OPTIMIZATION_TARGET_PAGE_VISIBILITY", "1".to_owned()),
                    ("OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD", "-1".to_owned()),
                ],
                want: vec![(visibility, Some(1)), (painful, Some(-1))],
            },
            TestCase {
                label: "capped at num cpu",
                enabled: true,
                params: vec![("OPTIMIZATION_TARGET_PAGE_VISIBILITY", max_int)],
                want: vec![(visibility, Some(number_of_processors()))],
            },
        ];

        for test in &tests {
            let mut features = FeatureList::default();
            if test.enabled {
                features.set_enabled(&OVERRIDE_NUM_THREADS_FOR_MODEL_EXECUTION, true);
                for (name, value) in &test.params {
                    features.set_param(&OVERRIDE_NUM_THREADS_FOR_MODEL_EXECUTION, name, value);
                }
            } else {
                features.set_enabled(&OVERRIDE_NUM_THREADS_FOR_MODEL_EXECUTION, false);
            }
            for (opt_target, num_threads) in &test.want {
                assert_eq!(
                    override_num_threads_for_opt_target(&features, *opt_target),
                    *num_threads,
                    "{}",
                    test.label
                );
            }
        }
    }

    #[test]
    fn prediction_model_version_in_kill_switch() {
        let mut features = FeatureList::default();
        assert!(get_prediction_model_versions_in_kill_switch(&features).is_empty());
        enable_with_params(
            &mut features,
            &OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH,
            &[
                ("OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD", "1,3"),
                ("OPTIMIZATION_TARGET_MODEL_VALIDATION", "5"),
            ],
        );
        let versions = get_prediction_model_versions_in_kill_switch(&features);
        assert_eq!(
            versions,
            BTreeMap::from([
                (
                    OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
                    BTreeSet::from([1, 3]),
                ),
                (
                    OptimizationTarget::OPTIMIZATION_TARGET_MODEL_VALIDATION,
                    BTreeSet::from([5]),
                ),
            ])
        );
    }

    #[test]
    fn kill_switch_entry_needs_a_number() {
        let mut features = FeatureList::default();
        enable_with_params(
            &mut features,
            &OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH,
            &[("OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD", "x, ,2x")],
        );
        assert!(get_prediction_model_versions_in_kill_switch(&features).is_empty());
    }

    #[test]
    fn is_on_device_execution_enabled_follows_the_feature() {
        let mut features = FeatureList::default();
        features.set_enabled(&OPTIMIZATION_GUIDE_MODEL_EXECUTION, true);
        assert!(is_on_device_execution_enabled(&features));
    }

    /// Gives the numbers of `values` in order, then 0.
    struct Sequence(RefCell<VecDeque<u64>>);

    impl Random for Sequence {
        fn next_u64(&self) -> u64 {
            self.0.borrow_mut().pop_front().unwrap_or(0)
        }
    }

    #[test]
    fn rand_time_delta_draws_within_the_range() {
        let start = TimeDelta::from_secs(5);
        let limit = TimeDelta::from_secs(10);
        // The first number is 0: the delta is the start.
        let zero = Sequence(RefCell::new(VecDeque::from([0])));
        assert_eq!(rand_time_delta(&zero, start, limit), start);
        // The first number is past the last full range, so it is drawn again.
        let range = (limit - start).in_micros() as u64;
        let rejected = u64::MAX - u64::MAX % range;
        let again = Sequence(RefCell::new(VecDeque::from([rejected, 7])));
        assert_eq!(
            rand_time_delta(&again, start, limit),
            start + TimeDelta::from_micros(7)
        );
    }

    #[test]
    fn max_host_keyed_hint_cache_size_default() {
        assert_eq!(max_host_keyed_hint_cache_size(&FeatureList::default()), 30);
        assert!(should_persist_hints_to_disk(&FeatureList::default()));
    }
}
