// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/optimization_guide_util.h` and
//! `optimization_guide_util.cc`.
//!
//! Differences from the C++:
//! - The platform functions take `is_chromeos`, which selects the ChromeOS
//!   value or the Linux value, as the `BUILDFLAG(IS_CHROMEOS)` and
//!   `BUILDFLAG(IS_LINUX)` branches of the C++ do.
//! - `base::Time::Now()` is the [`Clock`] that the caller passes in.
//! - `DVLOG` is not ported. The `OPTIMIZATION_GUIDE_LOG` macro sends the message
//!   to the logger, as C++ does. The source file and line are those of this
//!   Rust file.
//! - `IsUserPermittedToFetchFromRemoteOptimizationGuide()` is in
//!   `optimization_guide_permissions_util.h`, which no crate has. It is taken as
//!   the trait [`RemoteFetchPermissions`].
//! - `google_apis::AddAPIKeyToRequest()` is in `google_apis/common/api_key_request_util.h`,
//!   which no crate has. It is taken as the trait [`AddApiKeyToRequest`].
//! - `IsHostValidToFetchFromRemoteOptimizationGuide()` takes the IDNA
//!   converter, which the C++ gets from ICU, as a parameter.
//! - `ParsedAnyMetadata<T>` gets the message type name from the trait
//!   [`MessageTypeName`], which takes the place of `GetTypeName()`.
//! - The "already set" `DLOG_ASSERT`s of the request headers are not checked.
//! - `CHECK` is an `assert!`, with a `# Panics` note.
//!
//! ## Not ported
//! - `optimization_guide_permissions_util.h` and `.cc`: the trait
//!   [`RemoteFetchPermissions`] is the one function that is used here.
//! - `google_apis/common/api_key_request_util.h`: the trait
//!   [`AddApiKeyToRequest`] is the one function that is used here.
//! - `DVLOG(0)` in `OPTIMIZATION_GUIDE_LOG`.
//!
//! ## Tests not ported
//! - None.

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TimeDelta};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_proto::components::optimization_guide::proto::common_types::{
    Any, OriginInfo, Platform,
};
use chromium_proto::components::optimization_guide::proto::features::common_quality_data::ChromePlatform;
use chromium_proto::components::optimization_guide::proto::model_execution::ModelExecutionFeature;
use chromium_proto::wire::Message;
use components_optimization_guide_s1::feature_keys::{
    user_visible_to_model_execution_feature_proto, ModelBasedCapabilityKey, UserVisibleFeatureKey,
};
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_prefs_s2::pref_service::PrefService;
use net_base_s1::url_util::{
    canonicalize_host, host_string_is_localhost, is_canonicalized_host_compliant,
};
use net_http_s1::http_request_headers::AUTHORIZATION;
use services_network_s6::resource_request::ResourceRequest;
use third_party_api::icu::Idna;
use url_s1::url_canon::CanonHostInfo;

use crate::optimization_guide_features::{
    is_optimization_hints_enabled, is_push_notifications_enabled,
};

/// `OPTIMIZATION_GUIDE_LOG(log_source, optimization_guide_logger, message)`.
/// The message is sent to the logger when it wants debug logs. `$now` is the
/// `base::Time::Now()` of the caller, and it is read only when the message is
/// sent.
#[macro_export]
macro_rules! optimization_guide_log {
    ($log_source:expr, $logger:expr, $now:expr, $message:expr) => {
        if let Some(logger) = $logger {
            if logger.should_enable_debug_logs() {
                logger.on_log_message_added(
                    $now,
                    $log_source,
                    file!(),
                    line!() as i32,
                    $message.as_bytes(),
                );
            }
        }
    };
}

/// `IsUserPermittedToFetchFromRemoteOptimizationGuide(is_off_the_record,
/// pref_service)`, from `optimization_guide_permissions_util.h`.
pub trait RemoteFetchPermissions {
    fn is_user_permitted_to_fetch_from_remote_optimization_guide(
        &self,
        is_off_the_record: bool,
        pref_service: &PrefService,
    ) -> bool;
}

/// `google_apis::AddAPIKeyToRequest(network::ResourceRequest&, std::string_view)`,
/// from `google_apis/common/api_key_request_util.h`. It sets the API key header.
pub trait AddApiKeyToRequest {
    fn add_api_key_to_request(&self, request: &mut ResourceRequest, api_key: &str);
}

/// `GetTypeName()` of a protocol buffer message: its full name, as in
/// `optimization_guide.proto.LoadingPredictorMetadata`. Only the last part of
/// the name is compared.
pub trait MessageTypeName {
    fn type_name() -> &'static str;
}

/// Splits on any of `separators`, trims the pieces, and drops the empty ones.
/// This is `base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`.
fn split_parts<'a>(text: &'a str, separators: &'static [char]) -> Vec<&'a str> {
    text.split(|c| separators.contains(&c))
        .map(chromium_base::strings::trim_ascii_whitespace)
        .filter(|part| !part.is_empty())
        .collect()
}

/// `GetStringNameForModelExecutionFeature(std::optional<UserVisibleFeatureKey>)`:
/// `MODEL_EXECUTION_FEATURE_UNSPECIFIED` for no feature. The string can index
/// persistent data, such as prefs and histograms.
pub fn get_string_name_for_user_visible_model_execution_feature(
    feature: Option<UserVisibleFeatureKey>,
) -> &'static str {
    match feature {
        None => get_string_name_for_model_execution_feature(
            ModelExecutionFeature::MODEL_EXECUTION_FEATURE_UNSPECIFIED,
        ),
        Some(feature) => get_string_name_for_model_execution_feature(
            user_visible_to_model_execution_feature_proto(feature),
        ),
    }
}

/// `GetStringNameForModelExecutionFeature(ModelBasedCapabilityKey)`.
pub fn get_string_name_for_model_capability_execution_feature(
    feature: ModelBasedCapabilityKey,
) -> &'static str {
    get_string_name_for_model_execution_feature(feature.to_model_execution_feature_proto())
}

/// `GetStringNameForModelExecutionFeature(proto::ModelExecutionFeature)`. A
/// number that the enum does not list gives "Unknown".
pub fn get_string_name_for_model_execution_feature(feature: ModelExecutionFeature) -> &'static str {
    model_execution_feature_string_name(feature)
}

/// The string name of each model execution feature, as the C++ switch gives.
fn model_execution_feature_string_name(feature: ModelExecutionFeature) -> &'static str {
    match feature {
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_WALLPAPER_SEARCH => "WallpaperSearch",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_COMPOSE => "Compose",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_TEST => "Test",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PROMPT_API => "PromptApi",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SUMMARIZE => "Summarize",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_HISTORY_SEARCH => "HistorySearch",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_HISTORY_QUERY_INTENT => "HistoryQueryIntent",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_FORMS_CLASSIFICATIONS => {
            "FormsClassifications"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_BLING_PROTOTYPING => "BlingPrototyping",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PASSWORD_CHANGE_SUBMISSION => {
            "PasswordChangeSubmission"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SCAM_DETECTION => "ScamDetection",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PERMISSIONS_AI => "PermissionsAi",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_WRITING_ASSISTANCE_API => {
            "WritingAssistanceApi"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ENHANCED_CALENDAR => "EnhancedCalendar",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ZERO_STATE_SUGGESTIONS => {
            "ZeroStateSuggestions"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_PROOFREADER_API => "ProofreaderApi",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_WALLETABLE_PASS_EXTRACTION => {
            "WalletablePassExtraction"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_AMOUNT_EXTRACTION => "AmountExtraction",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ON_DEVICE_SPEECH_RECOGNITION => {
            "OnDeviceSpeechRecognition"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ON_DEVICE_SPEECH_RECOGNITION_TINY_GEMMA => {
            "SpeechRecognitionSmallExpertModel"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_IOS_SMART_TAB_GROUPING => {
            "IosSmartTabGrouping"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SKILLS => "Skills",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_GEMINI_ANTISCAM_PROTECTION => {
            "GeminiAntiscamProtection"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CLASSIFIER => "Classifier",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CONTENT_ANNOTATION => "ContentAnnotation",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_FINDS => "Finds",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ANNOTATION_REDUCER_ONE_P_RESOLVER => {
            "AnnotationReducerOnePResolver"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_ANNOTATION_REDUCER_QUERY_CLASSIFIER => {
            "AnnotationReducerQueryClassifier"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CONTEXTUAL_CUEING => "ContextualCueing",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_UPDATER_CHAT => "UpdaterChat",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CARD_RECOMMENDATIONS => {
            "CardRecommendations"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_CONTEXT_HUB => "ContextHub",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_READ_ALOUD_GENERATE_TEXT => {
            "ReadAloudGenerateText"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_READ_ALOUD_SYNTHESIZE => {
            "ReadAloudSynthesize"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_SMART_SELECTION_SUGGESTIONS => {
            "SmartSelectionSuggestions"
        }
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_TTC => "Ttc",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_QUICK_ANSWERS => "QuickAnswers",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_RECORD_REPLAY => "RecordReplay",
        ModelExecutionFeature::MODEL_EXECUTION_FEATURE_UNSPECIFIED => "Unknown",
        // The C++ switch has no other case. Unlisted numbers are named Unknown here.
        _ => "Unknown",
    }
}

/// `IsHostValidToFetchFromRemoteOptimizationGuide()`: false for localhost, for
/// IP addresses, and for hosts that do not follow the host rules.
pub fn is_host_valid_to_fetch_from_remote_optimization_guide(idna: &dyn Idna, host: &str) -> bool {
    if host_string_is_localhost(host) {
        return false;
    }
    let mut host_info = CanonHostInfo::default();
    let canonicalized_host = canonicalize_host(idna, host, &mut host_info);
    if host_info.is_ip_address() || !is_canonicalized_host_compliant(&canonicalized_host) {
        return false;
    }
    true
}

/// `GetPlatform()`: the ChromeOS value when `is_chromeos`, else the Linux value.
fn get_platform(is_chromeos: bool) -> Platform {
    if is_chromeos {
        Platform::PLATFORM_CHROMEOS
    } else {
        Platform::PLATFORM_LINUX
    }
}

/// `GetClientOriginInfo()`: the origin info with the platform set. `is_chromeos`
/// is true for a ChromeOS build.
pub fn get_client_origin_info(is_chromeos: bool) -> OriginInfo {
    OriginInfo {
        platform: Some(get_platform(is_chromeos)),
        ..OriginInfo::default()
    }
}

/// `GetChromePlatform()`: the ChromeOS value when `is_chromeos`, else the Linux
/// value.
pub fn get_chrome_platform(is_chromeos: bool) -> ChromePlatform {
    if is_chromeos {
        ChromePlatform::CHROME_PLATFORM_CHROMEOS
    } else {
        ChromePlatform::CHROME_PLATFORM_LINUX
    }
}

/// `LogFeatureFlagsInfo()`: logs the feature flags and permissions that stop
/// remote fetching, when the logger wants debug logs.
pub fn log_feature_flags_info(
    optimization_guide_logger: &OptimizationGuideLogger,
    clock: &dyn Clock,
    feature_list: &FeatureList,
    permissions: &dyn RemoteFetchPermissions,
    is_off_the_record: bool,
    pref_service: &PrefService,
) {
    if !optimization_guide_logger.should_enable_debug_logs() {
        return;
    }
    let logger = Some(optimization_guide_logger);
    if !is_optimization_hints_enabled(feature_list) {
        optimization_guide_log!(
            LogSource::SERVICE_AND_SETTINGS,
            logger,
            clock.now(),
            "FEATURE_FLAG Hints component disabled"
        );
    }
    if !permissions
        .is_user_permitted_to_fetch_from_remote_optimization_guide(is_off_the_record, pref_service)
    {
        optimization_guide_log!(
            LogSource::SERVICE_AND_SETTINGS,
            logger,
            clock.now(),
            "FEATURE_FLAG remote fetching user permission disabled"
        );
    }
    if !is_push_notifications_enabled() {
        optimization_guide_log!(
            LogSource::SERVICE_AND_SETTINGS,
            logger,
            clock.now(),
            "FEATURE_FLAG remote push notification feature disabled"
        );
    }
}

/// `PopulateAuthorizationRequestHeader()`: sets `Authorization: Bearer <token>`.
///
/// # Panics
///
/// Panics if the token is empty, as the C++ `CHECK` does.
pub fn populate_authorization_request_header(
    resource_request: &mut ResourceRequest,
    access_token: &str,
) {
    assert!(!access_token.is_empty());
    let value = format!("Bearer {access_token}");
    resource_request
        .headers
        .set_header(AUTHORIZATION, value.as_bytes());
}

/// `PopulateApiKeyRequestHeader()`: adds the API key, with `add_api_key`.
///
/// # Panics
///
/// Panics if the key is empty, as the C++ `CHECK` does.
pub fn populate_api_key_request_header(
    resource_request: &mut ResourceRequest,
    api_key: &str,
    add_api_key: &dyn AddApiKeyToRequest,
) {
    assert!(!api_key.is_empty());
    add_api_key.add_api_key_to_request(resource_request, api_key);
}

/// `kServerTimeoutHeader`.
const SERVER_TIMEOUT_HEADER: &[u8] = b"X-Server-Timeout";

/// `PopulateServerTimeoutRequestHeader()`: sets `X-Server-Timeout` to the whole
/// seconds of `timeout`.
///
/// # Panics
///
/// Panics unless the timeout is positive, as the C++ `CHECK` does.
pub fn populate_server_timeout_request_header(
    resource_request: &mut ResourceRequest,
    timeout: TimeDelta,
) {
    assert!(timeout.in_micros() > 0);
    let value = timeout.in_secs().to_string();
    resource_request
        .headers
        .set_header(SERVER_TIMEOUT_HEADER, value.as_bytes());
}

/// `ParsedAnyMetadata<T>()`: the message of `any_metadata` if its type is `T` and
/// its value parses as `T`. The type is compared by the last part of the names.
pub fn parsed_any_metadata<T: Message + MessageTypeName>(any_metadata: &Any) -> Option<T> {
    // Verify type is the same. The Any type URL should be wrapped as
    // "type.googleapis.com/com.foo.Name".
    let type_url = any_metadata.type_url.as_deref().unwrap_or("");
    let any_type_parts = split_parts(type_url, &['.', '/']);
    let any_type_name = any_type_parts.last()?;
    let type_parts = split_parts(T::type_name(), &['.', '/']);
    let type_name = type_parts.last()?;
    if type_name != any_type_name {
        return None;
    }

    // Return metadata if parseable.
    T::decode(any_metadata.value.as_deref().unwrap_or(&[])).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::loading_predictor_metadata::{
        LoadingPredictorMetadata, Resource, ResourceType,
    };

    impl MessageTypeName for LoadingPredictorMetadata {
        fn type_name() -> &'static str {
            "optimization_guide.proto.LoadingPredictorMetadata"
        }
    }

    /// A `LoadingPredictorMetadata` with one preconnect-only CSS subresource.
    fn metadata() -> LoadingPredictorMetadata {
        LoadingPredictorMetadata {
            subresources: vec![Resource {
                url: Some("https://example.com/".to_owned()),
                resource_type: Some(ResourceType::RESOURCE_TYPE_CSS),
                preconnect_only: Some(true),
                unknown_fields: Vec::new(),
            }],
            unknown_fields: Vec::new(),
        }
    }

    #[test]
    fn parsed_any_metadata_mismatched_type_test() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/com.foo.Whatever".to_owned()),
            value: Some(metadata().encode()),
            unknown_fields: Vec::new(),
        };
        let parsed = parsed_any_metadata::<LoadingPredictorMetadata>(&any_metadata);
        assert!(parsed.is_none());
    }

    #[test]
    fn parsed_any_metadata_not_serializable_test() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/com.foo.LoadingPredictorMetadata".to_owned()),
            value: Some(b"12345678garbage".to_vec()),
            unknown_fields: Vec::new(),
        };
        let parsed = parsed_any_metadata::<LoadingPredictorMetadata>(&any_metadata);
        assert!(parsed.is_none());
    }

    #[test]
    fn parsed_any_metadata_test() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/com.foo.LoadingPredictorMetadata".to_owned()),
            value: Some(metadata().encode()),
            unknown_fields: Vec::new(),
        };
        let parsed = parsed_any_metadata::<LoadingPredictorMetadata>(&any_metadata);
        let Some(parsed) = parsed else {
            panic!("the metadata should parse");
        };
        assert_eq!(parsed.subresources.len(), 1);
        let Some(subresource) = parsed.subresources.first() else {
            panic!("one subresource");
        };
        assert_eq!(subresource.url(), "https://example.com/");
        assert_eq!(subresource.resource_type(), ResourceType::RESOURCE_TYPE_CSS);
        assert!(subresource.preconnect_only());
    }

    #[test]
    fn platform_follows_the_build() {
        assert_eq!(
            get_chrome_platform(false),
            ChromePlatform::CHROME_PLATFORM_LINUX
        );
        assert_eq!(
            get_chrome_platform(true),
            ChromePlatform::CHROME_PLATFORM_CHROMEOS
        );
        assert_eq!(
            get_client_origin_info(false).platform,
            Some(Platform::PLATFORM_LINUX)
        );
        assert_eq!(
            get_client_origin_info(true).platform,
            Some(Platform::PLATFORM_CHROMEOS)
        );
    }

    #[test]
    fn parsed_any_metadata_test_with_no_package_name() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/LoadingPredictorMetadata".to_owned()),
            value: Some(metadata().encode()),
            unknown_fields: Vec::new(),
        };
        let parsed = parsed_any_metadata::<LoadingPredictorMetadata>(&any_metadata);
        let Some(parsed) = parsed else {
            panic!("the metadata should parse");
        };
        assert_eq!(parsed.subresources.len(), 1);
        let Some(subresource) = parsed.subresources.first() else {
            panic!("one subresource");
        };
        assert_eq!(subresource.url(), "https://example.com/");
        assert_eq!(subresource.resource_type(), ResourceType::RESOURCE_TYPE_CSS);
        assert!(subresource.preconnect_only());
    }
}
