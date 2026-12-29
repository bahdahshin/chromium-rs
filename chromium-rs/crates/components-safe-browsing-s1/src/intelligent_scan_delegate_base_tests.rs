// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `intelligent_scan_delegate_base_unittest.cc`.
//!
//! The C++ fixture uses `base::test::ScopedFeatureList`, which replaces the
//! feature list for the test. Here each test builds the feature list that its
//! C++ scope sets, and passes it to the delegate when the delegate is created.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::features::scam_detection::{
    ScamDetectionRequest, ScamDetectionResponse,
};
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientPhishingRequest, ClientSideDetectionType, IntelligentScanInfo_NoInfoReason,
    IntelligentScanVerdict, LlamaForcedTriggerInfo,
};
use chromium_proto::wire::Message as _;
use components_optimization_guide_s1::feature_keys::ModelBasedCapabilityKey;
use components_optimization_guide_s3::optimization_guide_model_execution_error::{
    ModelExecutionError, OptimizationGuideModelExecutionError,
};
use components_optimization_guide_s3::remote_model_executor::{
    ModelExecutionOptions, OptimizationGuideModelExecutionResult,
    OptimizationGuideModelExecutionResultCallback,
    OptimizationGuideModelExecutionStreamingCallback, RemoteModelExecutionSession,
    RemoteModelExecutor, StreamingModelExecutionOptions,
};
use components_optimization_guide_s3::MessageLite;
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_safe_browsing_s2::features::{
    CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH, CLIENT_SIDE_DETECTION_KILLSWITCH,
    CLIENT_SIDE_DETECTION_SCAM_DETECTION_REQUEST_WITH_URL, CLIENT_SIDE_DETECTION_TRICK_TO_BILL,
};
use components_safe_browsing_s3::safe_browsing_prefs::{
    register_profile_prefs, set_enhanced_protection_pref_for_tests, set_safe_browsing_state,
    SafeBrowsingState,
};

use super::{IntelligentScanDelegateBase, IntelligentScanPlatform, SharedRemoteModelExecutor};
use crate::intelligent_scan_delegate::{IntelligentScanDelegate, IntelligentScanResult, ModelType};

/// `kDefaultServerModelVersion` of the C++ test platform.
const DEFAULT_MODEL_VERSION: i32 = IntelligentScanResult::DEFAULT_SERVER_MODEL_VERSION;

/// The rules of `TestIntelligentScanDelegate`. `platform_trigger_is_keyboard_lock`
/// selects `PlatformTriggerIntelligentScanDelegate`, which opts in to
/// `KEYBOARD_LOCK_REQUESTED`.
struct TestPlatform {
    model_version: i32,
    platform_trigger_is_keyboard_lock: bool,
}

impl IntelligentScanPlatform for TestPlatform {
    fn server_model_version(&self) -> i32 {
        self.model_version
    }

    fn should_request_intelligent_scan_for_platform_trigger(
        &self,
        verdict: &ClientPhishingRequest,
    ) -> bool {
        self.platform_trigger_is_keyboard_lock
            && verdict.client_side_detection_type()
                == ClientSideDetectionType::KEYBOARD_LOCK_REQUESTED
    }
}

/// `MockRemoteModelExecutor` with the expectations of the C++ tests. Every call
/// is recorded. A canned response is delivered synchronously, as `RunOnceCallback`
/// does. Without a canned response the callback is kept, and a test can run it.
#[derive(Default)]
struct FakeExecutor {
    calls: RefCell<Vec<Vec<u8>>>,
    responses: RefCell<VecDeque<OptimizationGuideModelExecutionResult>>,
    pending: RefCell<Vec<OptimizationGuideModelExecutionResultCallback<()>>>,
}

impl FakeExecutor {
    fn respond_with(&self, result: OptimizationGuideModelExecutionResult) {
        self.responses.borrow_mut().push_back(result);
    }

    fn call_count(&self) -> usize {
        self.calls.borrow().len()
    }

    fn call(&self, index: usize) -> Vec<u8> {
        self.calls.borrow()[index].clone()
    }

    /// Runs the oldest callback that was kept, as a late remote response does.
    fn run_pending(&self, result: OptimizationGuideModelExecutionResult) {
        let callback = self.pending.borrow_mut().remove(0);
        callback(result, None);
    }
}

impl RemoteModelExecutor for FakeExecutor {
    type QualityLogEntry = ();

    fn execute_model(
        &self,
        feature: ModelBasedCapabilityKey,
        request_metadata: &dyn MessageLite,
        options: &ModelExecutionOptions,
        callback: OptimizationGuideModelExecutionResultCallback<()>,
    ) {
        assert_eq!(feature, ModelBasedCapabilityKey::ScamDetection);
        assert_eq!(*options, ModelExecutionOptions::default());
        self.calls
            .borrow_mut()
            .push(request_metadata.serialize_to_bytes());
        let next = self.responses.borrow_mut().pop_front();
        match next {
            Some(result) => callback(result, None),
            None => self.pending.borrow_mut().push(callback),
        }
    }

    fn start_streaming_session(
        &self,
        _feature: ModelBasedCapabilityKey,
        _options: &StreamingModelExecutionOptions,
        _callback: OptimizationGuideModelExecutionStreamingCallback,
    ) -> Option<Box<dyn RemoteModelExecutionSession>> {
        None
    }

    fn prewarm_model_execution(&self, _feature: ModelBasedCapabilityKey) {}
}

const SCAM_DETECTION_RESPONSE_TYPE_NAME: &str = "optimization_guide.proto.ScamDetectionResponse";

/// `AnyWrapProto`: the type URL and the serialized message.
fn any_wrap(response: &ScamDetectionResponse) -> ProtoAny {
    ProtoAny {
        type_url: Some(format!(
            "type.googleapis.com/{}",
            SCAM_DETECTION_RESPONSE_TYPE_NAME
        )),
        value: Some(response.encode()),
        unknown_fields: Vec::new(),
    }
}

fn response(brand: &str, intent: &str, scam_score: Option<f32>) -> ScamDetectionResponse {
    ScamDetectionResponse {
        brand: Some(brand.to_string()),
        intent: Some(intent.to_string()),
        scam_score,
        ..Default::default()
    }
}

fn ok_response(response: &ScamDetectionResponse) -> OptimizationGuideModelExecutionResult {
    OptimizationGuideModelExecutionResult::new(Ok(any_wrap(response)), None)
}

fn generic_failure() -> OptimizationGuideModelExecutionResult {
    OptimizationGuideModelExecutionResult::new(
        Err(
            OptimizationGuideModelExecutionError::from_model_execution_error(
                ModelExecutionError::GenericFailure,
            ),
        ),
        None,
    )
}

fn request(
    rendered_text: &str,
    url: Option<&str>,
    screenshot: Option<&[u8]>,
) -> ScamDetectionRequest {
    ScamDetectionRequest {
        rendered_text: Some(rendered_text.to_string()),
        url: url.map(str::to_string),
        tab_screenshot: screenshot.map(<[u8]>::to_vec),
        ..Default::default()
    }
}

/// `TestFuture<IntelligentScanResult>`.
#[derive(Clone, Default)]
struct Future {
    slot: Rc<RefCell<Option<IntelligentScanResult>>>,
}

impl Future {
    fn callback(&self) -> Box<dyn FnOnce(IntelligentScanResult)> {
        let slot = self.slot.clone();
        Box::new(move |result| *slot.borrow_mut() = Some(result))
    }

    fn is_ready(&self) -> bool {
        self.slot.borrow().is_some()
    }

    fn get(&self) -> IntelligentScanResult {
        self.slot.borrow().clone().unwrap_or_default()
    }
}

fn do_nothing() -> Box<dyn FnOnce(IntelligentScanResult)> {
    Box::new(|_| {})
}

/// The feature list of `IntelligentScanDelegateBaseTest`.
fn base_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH, true);
    features.set_param(
        &CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH,
        "CsdImageEmbeddingMatchWithIntelligentScan",
        "true",
    );
    features.set_enabled(&CLIENT_SIDE_DETECTION_SCAM_DETECTION_REQUEST_WITH_URL, true);
    features.set_enabled(&CLIENT_SIDE_DETECTION_KILLSWITCH, false);
    features
}

/// The feature list of `IntelligentScanDelegateBaseKillSwitchTest`.
fn killswitch_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&CLIENT_SIDE_DETECTION_KILLSWITCH, true);
    features
}

/// A feature list with exactly one feature set, as `InitAndEnableFeature` or
/// `InitAndDisableFeature` makes it.
fn only(feature: &Feature, enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(feature, enabled);
    features
}

/// `IntelligentScanDelegateBaseTestBase`: the prefs, the clock, the histograms and
/// the fake executor.
struct Fixture {
    pref: Rc<PrefService>,
    clock: Rc<TestClock>,
    histograms: Histograms,
    executor: Rc<FakeExecutor>,
}

impl Fixture {
    fn new() -> Self {
        let registry = Rc::new(PrefRegistry::new());
        register_profile_prefs(&*registry, &FeatureList::default());
        let store: Rc<dyn PersistentPrefStore> = Rc::new(MemoryPrefStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store));
        let pref = factory.create(registry);
        Self {
            pref,
            clock: Rc::new(TestClock::default()),
            histograms: Histograms::default(),
            executor: Rc::new(FakeExecutor::default()),
        }
    }

    /// `CreateDelegate`. The state is Enhanced Protection or Standard Protection.
    /// Standard Protection is used so that the tests catch checks of the wrong
    /// pref (`IsSafeBrowsingEnabled` instead of `IsEnhancedProtectionEnabled`).
    fn create_delegate(
        &self,
        features: FeatureList,
        is_enhanced_protection_enabled: bool,
        model_version: i32,
    ) -> IntelligentScanDelegateBase {
        let state = if is_enhanced_protection_enabled {
            SafeBrowsingState::EnhancedProtection
        } else {
            SafeBrowsingState::StandardProtection
        };
        set_safe_browsing_state(&self.pref, &features, &*self.clock, state, false, false);
        self.delegate_with(features, model_version, false)
    }

    fn delegate_with(
        &self,
        features: FeatureList,
        model_version: i32,
        platform_trigger_is_keyboard_lock: bool,
    ) -> IntelligentScanDelegateBase {
        let executor: SharedRemoteModelExecutor = self.executor.clone();
        let clock: Rc<dyn Clock> = self.clock.clone();
        IntelligentScanDelegateBase::new(
            self.pref.clone(),
            clock,
            self.histograms.clone(),
            features,
            Some(executor),
            Box::new(TestPlatform {
                model_version,
                platform_trigger_is_keyboard_lock,
            }),
        )
    }

    /// `ExpectUniqueSample`.
    fn expect_unique_sample(&self, name: &str, sample: i64, count: usize) {
        assert_eq!(self.histograms.samples(name), vec![sample; count], "{name}");
    }

    /// `ExpectTotalCount`.
    fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(self.histograms.total(name), count, "{name}");
    }

    /// `ExpectBucketCount`.
    fn expect_bucket_count(&self, name: &str, sample: i64, count: usize) {
        assert_eq!(self.histograms.count(name, sample), count, "{name}");
    }
}

const SUCCESS: &str = "SBClientPhishing.ServerSideModelExecutionSuccess";
const DURATION: &str = "SBClientPhishing.ServerSideModelExecutionDuration";
const EXECUTION_ERROR: &str = "SBClientPhishing.ServerSideModelExecutionError";
const HIT_QUOTA_AFTER_EXTRACTION: &str = "SBClientPhishing.ServerSideModelHitQuotaAfterExtraction";
const COUNT_ON_LOOKUP: &str = "SBClientPhishing.ServerSideModelQuotaCountOnLookup";
const COUNT_ON_SCAM_WARNING: &str = "SBClientPhishing.ServerSideModelQuotaCountOnScamWarningShown";
const PREF_EMPTY: &str = "SBClientPhishing.ServerSideModelPrefEmptyWhenRemovingQuota";

fn forced_verdict(intelligent_scan: bool) -> ClientPhishingRequest {
    ClientPhishingRequest {
        client_side_detection_type: Some(ClientSideDetectionType::FORCE_REQUEST),
        llama_forced_trigger_info: Some(LlamaForcedTriggerInfo {
            intelligent_scan: Some(intelligent_scan),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn verdict_of_type(kind: ClientSideDetectionType) -> ClientPhishingRequest {
    ClientPhishingRequest {
        client_side_detection_type: Some(kind),
        ..Default::default()
    }
}

#[test]
fn should_request_intelligent_scan_force_request() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = forced_verdict(true);
    assert!(delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_request_intelligent_scan_image_embedding_match() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = verdict_of_type(ClientSideDetectionType::IMAGE_EMBEDDING_MATCH);
    verdict.is_phishing = Some(true);
    assert!(delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_image_embedding_match_not_phishing() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = verdict_of_type(ClientSideDetectionType::IMAGE_EMBEDDING_MATCH);
    verdict.is_phishing = Some(false);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_image_embedding_match_param_disabled() {
    let fx = Fixture::new();
    let mut features = FeatureList::default();
    features.set_enabled(&CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH, true);
    features.set_param(
        &CLIENT_SIDE_DETECTION_IMAGE_EMBEDDING_MATCH,
        "CsdImageEmbeddingMatchWithIntelligentScan",
        "false",
    );
    let mut delegate = fx.create_delegate(features, true, DEFAULT_MODEL_VERSION);
    let mut verdict = verdict_of_type(ClientSideDetectionType::IMAGE_EMBEDDING_MATCH);
    verdict.is_phishing = Some(true);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_null_verdict() {
    let fx = Fixture::new();
    let delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    assert!(!delegate.should_request_intelligent_scan_for_verdict(None));
}

#[test]
fn should_not_request_intelligent_scan_enhanced_protection_disabled() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), false, DEFAULT_MODEL_VERSION);
    let mut verdict = forced_verdict(true);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_wrong_trigger_type() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = verdict_of_type(ClientSideDetectionType::POINTER_LOCK_REQUESTED);
    verdict.llama_forced_trigger_info = Some(LlamaForcedTriggerInfo {
        intelligent_scan: Some(true),
        ..Default::default()
    });
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));

    verdict.client_side_detection_type = Some(ClientSideDetectionType::KEYBOARD_LOCK_REQUESTED);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));

    // TRIGGER_MODELS is rejected even when llama_forced_trigger_info opts in.
    verdict.client_side_detection_type = Some(ClientSideDetectionType::TRIGGER_MODELS);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_empty_llama_forced_trigger_info() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = verdict_of_type(ClientSideDetectionType::FORCE_REQUEST);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_intelligent_scan_disabled() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = forced_verdict(false);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_request_intelligent_scan_platform_trigger_override() {
    let fx = Fixture::new();
    set_enhanced_protection_pref_for_tests(&fx.pref, true);
    let mut delegate = fx.delegate_with(base_features(), DEFAULT_MODEL_VERSION, true);

    let mut verdict = verdict_of_type(ClientSideDetectionType::KEYBOARD_LOCK_REQUESTED);
    assert!(delegate.should_request_intelligent_scan(&mut verdict));

    verdict.client_side_detection_type = Some(ClientSideDetectionType::POINTER_LOCK_REQUESTED);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_not_request_intelligent_scan_platform_trigger_gated_by_invariants() {
    let fx = Fixture::new();
    set_enhanced_protection_pref_for_tests(&fx.pref, true);
    let mut delegate = fx.delegate_with(base_features(), DEFAULT_MODEL_VERSION, true);

    assert!(!delegate.should_request_intelligent_scan_for_verdict(None));

    // Downgrade to Standard Protection (keeping Safe Browsing enabled) to verify
    // that Enhanced Protection specifically gates platform triggers.
    set_safe_browsing_state(
        &fx.pref,
        &base_features(),
        &*fx.clock,
        SafeBrowsingState::StandardProtection,
        false,
        false,
    );
    let mut verdict = verdict_of_type(ClientSideDetectionType::KEYBOARD_LOCK_REQUESTED);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn should_show_scam_warning_billing_verdict_feature_disabled() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(
        only(&CLIENT_SIDE_DETECTION_TRICK_TO_BILL, false),
        true,
        DEFAULT_MODEL_VERSION,
    );
    assert!(!delegate.should_show_scam_warning(Some(
        IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_BILLING
    )));
}

#[test]
fn should_show_scam_warning_billing_verdict_feature_enabled() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(
        only(&CLIENT_SIDE_DETECTION_TRICK_TO_BILL, true),
        true,
        DEFAULT_MODEL_VERSION,
    );
    assert!(delegate.should_show_scam_warning(Some(
        IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_BILLING
    )));
}

#[test]
fn should_show_scam_warning() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    assert!(!delegate.should_show_scam_warning(None));
    assert!(!delegate
        .should_show_scam_warning(Some(IntelligentScanVerdict::INTELLIGENT_SCAN_VERDICT_SAFE)));
    assert!(!delegate.should_show_scam_warning(Some(
        IntelligentScanVerdict::INTELLIGENT_SCAN_VERDICT_UNSPECIFIED
    )));
    assert!(!delegate.should_show_scam_warning(Some(
        IntelligentScanVerdict::SCAM_EXPERIMENT_CATCH_ALL_TELEMETRY
    )));
    assert!(
        delegate.should_show_scam_warning(Some(IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_1))
    );
    assert!(
        delegate.should_show_scam_warning(Some(IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_2))
    );
    assert!(
        delegate.should_show_scam_warning(Some(IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_3))
    );
    assert!(
        delegate.should_show_scam_warning(Some(IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_4))
    );
    assert!(delegate.should_show_scam_warning(Some(
        IntelligentScanVerdict::SCAM_EXPERIMENT_CATCH_ALL_ENFORCEMENT
    )));
    // Undefined and unknown verdicts do not show a warning.
    assert!(!delegate.should_show_scam_warning(Some(IntelligentScanVerdict(99))));
    assert!(!delegate.should_show_scam_warning(Some(IntelligentScanVerdict(12345))));
}

#[test]
fn get_intelligent_scan_model_type() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    assert_eq!(
        delegate.get_intelligent_scan_model_type(false),
        ModelType::ServerSide
    );
    delegate.shutdown();
    assert_eq!(
        delegate.get_intelligent_scan_model_type(false),
        ModelType::NotSupportedServerSide
    );
}

#[test]
fn start_intelligent_scan_model_response_successful() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, 1234);

    let returned = response("test_brand", "test_intent", Some(0.75));
    fx.executor.respond_with(ok_response(&returned));

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    assert!(token.is_some());

    // The request has the text and the URL.
    assert_eq!(fx.executor.call_count(), 1);
    assert_eq!(
        fx.executor.call(0),
        request("test rendered text", Some("https://example.com"), None).serialize_to_bytes()
    );

    let result = future.get();
    assert!(result.execution_success);
    assert_eq!(result.model_version, 1234);
    assert_eq!(result.brand, "test_brand");
    assert_eq!(result.intent, "test_intent");
    assert_eq!(result.scam_score, Some(0.75));
    assert_eq!(result.model_type, ModelType::ServerSide);
    assert_eq!(
        result.no_info_reason,
        IntelligentScanInfo_NoInfoReason::NO_INFO_REASON_UNSPECIFIED
    );
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);

    fx.expect_unique_sample(SUCCESS, 1, 1);
    fx.expect_total_count(DURATION, 1);
}

#[test]
fn start_intelligent_scan_tab_screenshot_propagated_to_server_request() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);

    // The response omits `scam_score`, so the optional stays unset.
    let returned = response("test_brand", "test_intent", None);
    fx.executor.respond_with(ok_response(&returned));

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        Some("fake_screenshot_bytes".to_string()),
        future.callback(),
    );
    assert!(token.is_some());
    assert_eq!(
        fx.executor.call(0),
        request(
            "test rendered text",
            Some("https://example.com"),
            Some(b"fake_screenshot_bytes"),
        )
        .serialize_to_bytes()
    );
    let result = future.get();
    assert!(result.execution_success);
    assert!(result.scam_score.is_none());
}

#[test]
fn start_intelligent_scan_url_omitted_when_feature_disabled() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(
        only(
            &CLIENT_SIDE_DETECTION_SCAM_DETECTION_REQUEST_WITH_URL,
            false,
        ),
        true,
        DEFAULT_MODEL_VERSION,
    );

    let returned = response("test_brand", "test_intent", None);
    fx.executor.respond_with(ok_response(&returned));

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    assert!(token.is_some());
    assert_eq!(
        fx.executor.call(0),
        request("test rendered text", None, None).serialize_to_bytes()
    );
    assert!(future.get().execution_success);
}

#[test]
fn start_intelligent_scan_model_response_unsuccessful() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    fx.executor.respond_with(generic_failure());

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    assert!(token.is_some());
    assert_eq!(
        fx.executor.call(0),
        request("test rendered text", Some("https://example.com"), None).serialize_to_bytes()
    );

    let result = future.get();
    assert!(!result.execution_success);
    assert_eq!(result.brand, "");
    assert_eq!(result.intent, "");
    assert_eq!(result.model_type, ModelType::ServerSide);
    assert_eq!(
        result.no_info_reason,
        IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_OUTPUT_MISSING
    );
    assert!(result.scam_score.is_none());
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);
    fx.expect_unique_sample(SUCCESS, 0, 1);
    fx.expect_unique_sample(
        EXECUTION_ERROR,
        ModelExecutionError::GenericFailure as i64,
        1,
    );
    fx.expect_total_count(DURATION, 1);
}

#[test]
fn start_intelligent_scan_response_parse_failure() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    // A mismatched type URL, with non-empty invalid payload bytes.
    fx.executor
        .respond_with(OptimizationGuideModelExecutionResult::new(
            Ok(ProtoAny {
                type_url: Some("type.googleapis.com/invalid.Type".to_string()),
                value: Some(b"invalid_data".to_vec()),
                unknown_fields: Vec::new(),
            }),
            None,
        ));

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    assert!(token.is_some());

    let result = future.get();
    assert!(!result.execution_success);
    assert_eq!(result.model_type, ModelType::ServerSide);
    assert_eq!(
        result.no_info_reason,
        IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_OUTPUT_MISSING
    );
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);
}

#[test]
fn start_intelligent_scan_model_not_available() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    delegate.shutdown();

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    assert!(token.is_none());
    let result = future.get();
    assert!(!result.execution_success);
    assert_eq!(result.model_type, ModelType::NotSupportedServerSide);
    assert_eq!(
        result.no_info_reason,
        IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_UNAVAILABLE
    );
}

#[test]
fn start_intelligent_scan_multiple_inquiries() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);

    let future1 = Future::default();
    delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future1.callback(),
    );
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 1);

    let future2 = Future::default();
    delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future2.callback(),
    );
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 2);
}

fn start_default(
    delegate: &mut IntelligentScanDelegateBase,
    text: &str,
) -> Option<UnguessableToken> {
    delegate.start_intelligent_scan(
        text.to_string(),
        "https://example.com".to_string(),
        None,
        do_nothing(),
    )
}

#[test]
fn start_intelligent_scan_quota_checks() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    const MAX_SCANS_PER_DAY: usize = 5;

    for i in 0..MAX_SCANS_PER_DAY {
        start_default(&mut delegate, "test");
        fx.expect_bucket_count(COUNT_ON_LOOKUP, (i + 1) as i64, 1);
    }
    assert_eq!(fx.executor.call_count(), MAX_SCANS_PER_DAY);
    fx.expect_unique_sample(HIT_QUOTA_AFTER_EXTRACTION, 0, MAX_SCANS_PER_DAY);
    fx.expect_bucket_count(HIT_QUOTA_AFTER_EXTRACTION, 1, 0);

    // At quota, the scan fails.
    {
        let future = Future::default();
        let token = delegate.start_intelligent_scan(
            "test rendered text".to_string(),
            "https://example.com".to_string(),
            None,
            future.callback(),
        );
        assert!(token.is_none());
        assert!(future.is_ready());
        let result = future.get();
        assert!(!result.execution_success);
        assert_eq!(result.model_type, ModelType::ServerSide);
        assert_eq!(
            result.no_info_reason,
            IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_EXCEED_QUOTA
        );
    }
    fx.expect_bucket_count(HIT_QUOTA_AFTER_EXTRACTION, 1, 1);

    // Two days later the quota is cleared, so the scan succeeds.
    fx.clock.advance(TimeDelta::from_days(2));

    {
        let future = Future::default();
        let token = delegate.start_intelligent_scan(
            "test rendered text".to_string(),
            "https://example.com".to_string(),
            None,
            future.callback(),
        );
        assert!(token.is_some());
    }
    fx.expect_bucket_count(HIT_QUOTA_AFTER_EXTRACTION, 0, MAX_SCANS_PER_DAY + 1);
}

#[test]
fn is_at_intelligent_scan_quota() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    const MAX_SCANS_PER_DAY: usize = 5;

    // Before the daily cap, the quota check is false and records no quota
    // histograms of its own.
    assert!(!delegate.is_at_intelligent_scan_quota());
    fx.expect_total_count("SBClientPhishing.ServerSideModelHitQuotaAtInquiryTime", 0);
    fx.expect_total_count(HIT_QUOTA_AFTER_EXTRACTION, 0);
    fx.expect_total_count(COUNT_ON_LOOKUP, 0);

    for _ in 0..MAX_SCANS_PER_DAY - 1 {
        start_default(&mut delegate, "test");
        assert!(!delegate.is_at_intelligent_scan_quota());
    }

    // Consuming the last daily slot puts the delegate at quota.
    start_default(&mut delegate, "test");
    assert!(delegate.is_at_intelligent_scan_quota());
    // Polling the quota does not log inquiry-time samples, and adds no
    // HitQuotaAfterExtraction samples beyond the scans above.
    fx.expect_total_count("SBClientPhishing.ServerSideModelHitQuotaAtInquiryTime", 0);
    fx.expect_unique_sample(HIT_QUOTA_AFTER_EXTRACTION, 0, MAX_SCANS_PER_DAY);

    // A scam warning refunds one slot, so the delegate drops below quota.
    delegate.on_scam_warning_shown();
    assert!(!delegate.is_at_intelligent_scan_quota());
    // Refill the quota, then move 24 hours past the window: the quota check
    // prunes the expired timestamps and returns false.
    start_default(&mut delegate, "test");
    assert!(delegate.is_at_intelligent_scan_quota());
    fx.clock.advance(TimeDelta::from_days(2));
    assert!(!delegate.is_at_intelligent_scan_quota());
}

#[test]
fn start_intelligent_scan_quota_consumed_on_model_failure() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    const MAX_SCANS_PER_DAY: usize = 5;

    for _ in 0..MAX_SCANS_PER_DAY {
        fx.executor.respond_with(generic_failure());
        let future = Future::default();
        let token = delegate.start_intelligent_scan(
            "test".to_string(),
            "https://example.com".to_string(),
            None,
            future.callback(),
        );
        assert!(token.is_some());
        let result = future.get();
        assert!(!result.execution_success);
        assert_eq!(result.model_type, ModelType::ServerSide);
        assert_eq!(
            result.no_info_reason,
            IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_OUTPUT_MISSING
        );
        assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);
    }

    // The next scan fails because of the quota.
    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    assert!(token.is_none());
    assert!(future.is_ready());
    let result = future.get();
    assert!(!result.execution_success);
    assert_eq!(result.model_type, ModelType::ServerSide);
    assert_eq!(
        result.no_info_reason,
        IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_EXCEED_QUOTA
    );
}

#[test]
fn on_scam_warning_shown_refunds_quota() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    const MAX_SCANS_PER_DAY: usize = 5;

    // Fill the quota.
    for i in 0..MAX_SCANS_PER_DAY {
        start_default(&mut delegate, "test");
        fx.expect_bucket_count(COUNT_ON_LOOKUP, (i + 1) as i64, 1);
    }

    // The quota is exhausted before the refund. The rejected scan fails
    // synchronously, without calling the executor and without a quota lookup.
    let rejected = start_default(&mut delegate, "test rendered text");
    assert!(rejected.is_none());
    assert_eq!(fx.executor.call_count(), MAX_SCANS_PER_DAY);

    // The scam warning refunds one quota.
    delegate.on_scam_warning_shown();
    fx.expect_unique_sample(COUNT_ON_SCAM_WARNING, MAX_SCANS_PER_DAY as i64, 1);
    fx.expect_unique_sample(PREF_EMPTY, 0, 1);

    // Now a scan succeeds.
    let token = start_default(&mut delegate, "test rendered text");
    assert!(token.is_some());
    fx.expect_bucket_count(COUNT_ON_LOOKUP, MAX_SCANS_PER_DAY as i64, 2);
}

#[test]
fn on_scam_warning_shown_empty_quota_pref() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    delegate.on_scam_warning_shown();
    fx.expect_unique_sample(COUNT_ON_SCAM_WARNING, 0, 1);
    fx.expect_unique_sample(PREF_EMPTY, 1, 1);
}

#[test]
fn refund_intelligent_scan_quota_refunds_without_logging_warning_shown_metric() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    const MAX_SCANS_PER_DAY: usize = 5;

    for _ in 0..MAX_SCANS_PER_DAY {
        start_default(&mut delegate, "test");
    }

    // The quota is exhausted before the refund. The rejected scan fails
    // synchronously, without calling the executor.
    let rejected = start_default(&mut delegate, "test rendered text");
    assert!(rejected.is_none());
    assert_eq!(fx.executor.call_count(), MAX_SCANS_PER_DAY);

    // Refund directly, without the warning-shown metric.
    delegate.refund_intelligent_scan_quota();
    fx.expect_total_count(COUNT_ON_SCAM_WARNING, 0);
    fx.expect_unique_sample(PREF_EMPTY, 0, 1);

    // Now a scan succeeds, because one quota entry was refunded.
    let token = start_default(&mut delegate, "test rendered text");
    assert!(token.is_some());
}

#[test]
fn refund_intelligent_scan_quota_empty_quota_pref() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    delegate.refund_intelligent_scan_quota();
    fx.expect_total_count(COUNT_ON_SCAM_WARNING, 0);
    fx.expect_unique_sample(PREF_EMPTY, 1, 1);
}

#[test]
fn cancel_intelligent_scan_multiple_inquiries() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);

    let scan_id1 = start_default(&mut delegate, "test rendered text");
    let scan_id1 = scan_id1.expect("the first scan starts");
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 1);

    let scan_id2 = start_default(&mut delegate, "test rendered text");
    let scan_id2 = scan_id2.expect("the second scan starts");
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 2);

    // Cancel the first inquiry after it is created.
    assert!(delegate.cancel_intelligent_scan(&scan_id1));
    // Cancelling an already cancelled scan returns false.
    assert!(!delegate.cancel_intelligent_scan(&scan_id1));
    // Cancelling a token that was never created returns false, and leaves the
    // other inquiries alone.
    assert!(!delegate.cancel_intelligent_scan(&UnguessableToken::create(&SystemRandom)));
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 1);
    assert!(delegate.cancel_intelligent_scan(&scan_id2));
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);
}

#[test]
fn cancel_intelligent_scan_pending_remote_execution_does_not_invoke_callback() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);

    let future = Future::default();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        future.callback(),
    );
    let token = token.expect("the scan starts");
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 1);
    assert_eq!(fx.executor.call_count(), 1);

    assert!(delegate.cancel_intelligent_scan(&token));
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);

    // Cancelling destroys the inquiry, so a late remote response is dropped
    // without running the callback.
    let returned = response("test_brand", "test_intent", None);
    fx.executor.run_pending(ok_response(&returned));
    assert!(!future.is_ready());
    fx.expect_total_count(SUCCESS, 0);
}

#[test]
fn reset_inquiry_enhanced_protection_disabled() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    assert!(start_default(&mut delegate, "test rendered text").is_some());
    assert!(start_default(&mut delegate, "test rendered text").is_some());
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 2);

    // Downgrade to Standard Protection (keeping Safe Browsing enabled). The
    // inquiries are reset when Enhanced Protection is disabled.
    set_safe_browsing_state(
        &fx.pref,
        &base_features(),
        &*fx.clock,
        SafeBrowsingState::StandardProtection,
        false,
        false,
    );
    assert_eq!(delegate.get_alive_inquiry_count_for_testing(), 0);
}

#[test]
fn start_intelligent_scan_callback_destroys_delegate_safely() {
    // The C++ test destroys the delegate in the callback. Safe Rust cannot drop
    // a value during one of its own methods. The port checks that the callback
    // runs after the inquiry is removed, and that it can reach the delegate
    // through a weak handle without a use after free.
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(base_features(), true, DEFAULT_MODEL_VERSION);
    let returned = response("test_brand", "test_intent", None);
    fx.executor.respond_with(ok_response(&returned));

    let callback_invoked = Rc::new(RefCell::new(false));
    let shared = Rc::downgrade(&delegate.shared);
    let invoked = callback_invoked.clone();
    let token = delegate.start_intelligent_scan(
        "test rendered text".to_string(),
        "https://example.com".to_string(),
        None,
        Box::new(move |result| {
            *invoked.borrow_mut() = true;
            assert!(result.execution_success);
            let shared = shared
                .upgrade()
                .expect("the delegate is alive in its callback");
            assert!(shared.inquiries.borrow().is_empty());
        }),
    );
    assert!(token.is_some());
    assert!(*callback_invoked.borrow());
}

#[test]
fn killswitch_get_intelligent_scan_model_type() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(killswitch_features(), true, DEFAULT_MODEL_VERSION);
    assert_eq!(
        delegate.get_intelligent_scan_model_type(false),
        ModelType::NotSupportedServerSide
    );
}

#[test]
fn killswitch_should_not_request_intelligent_scan() {
    let fx = Fixture::new();
    let mut delegate = fx.create_delegate(killswitch_features(), true, DEFAULT_MODEL_VERSION);
    let mut verdict = forced_verdict(true);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

#[test]
fn killswitch_should_not_request_intelligent_scan_platform_trigger_override() {
    let fx = Fixture::new();
    set_enhanced_protection_pref_for_tests(&fx.pref, true);
    let mut delegate = fx.delegate_with(killswitch_features(), DEFAULT_MODEL_VERSION, true);
    let mut verdict = verdict_of_type(ClientSideDetectionType::KEYBOARD_LOCK_REQUESTED);
    assert!(!delegate.should_request_intelligent_scan(&mut verdict));
}

/// A user pref store that keeps its values in memory. It is always loaded.
/// The same store is in the test support of the other ports of this module.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}
