// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/client_side_detection/intelligent_scan_delegate/intelligent_scan_delegate_base.h`
//! and `.cc`.
//!
//! The shared server-side implementation of [`IntelligentScanDelegate`]. It
//! manages the inquiries, the daily scan quota, the Enhanced Safe Browsing
//! preference and the model execution through a [`RemoteModelExecutor`].
//!
//! The C++ virtual functions that the platforms override are the trait
//! [`IntelligentScanPlatform`]. The C++ `UMA` histograms go to a
//! [`Histograms`] handle, and the C++ `base::Time::Now()` to a [`Clock`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_base::value::Value;
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::features::scam_detection::{
    ScamDetectionRequest, ScamDetectionResponse,
};
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientPhishingRequest, ClientSideDetectionType, IntelligentScanInfo_NoInfoReason,
    IntelligentScanVerdict,
};
use chromium_proto::wire::Message as _;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_optimization_guide_s1::feature_keys::ModelBasedCapabilityKey;
use components_optimization_guide_s3::remote_model_executor::{
    ModelExecutionOptions, OptimizationGuideModelExecutionResult, RemoteModelExecutor,
};
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_safe_browsing_s2::features::{
    CLIENT_SIDE_DETECTION_KILLSWITCH, CLIENT_SIDE_DETECTION_SCAM_DETECTION_REQUEST_WITH_URL,
    CLIENT_SIDE_DETECTION_TRICK_TO_BILL, CSD_IMAGE_EMBEDDING_MATCH_WITH_INTELLIGENT_SCAN,
};
use components_safe_browsing_s3::safe_browsing_prefs::is_enhanced_protection_enabled;
use components_safe_browsing_s3::safe_browsing_prefs::prefs::{
    SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS, SAFE_BROWSING_ENHANCED,
};

use crate::intelligent_scan_delegate::{
    is_intelligent_scan_available, IntelligentScanDelegate, IntelligentScanDoneCallback,
    IntelligentScanResult, ModelType,
};

/// `kMaxIntelligentScansPerDay`: the number of intelligent scans per day.
pub const MAX_INTELLIGENT_SCANS_PER_DAY: usize = 5;

/// `ScamDetectionResponse::GetTypeName()`: the full name of the proto message.
const SCAM_DETECTION_RESPONSE_TYPE_NAME: &str = "optimization_guide.proto.ScamDetectionResponse";

/// The interval of the quota: a timestamp expires after one day.
const INTELLIGENT_SCAN_QUOTA_INTERVAL: TimeDelta = TimeDelta::from_days(1);

/// The histograms that the C++ code records through `base::UmaHistogram*`.
mod histogram {
    pub const SERVER_SIDE_MODEL_EXECUTION_SUCCESS: &str =
        "SBClientPhishing.ServerSideModelExecutionSuccess";
    pub const SERVER_SIDE_MODEL_EXECUTION_DURATION: &str =
        "SBClientPhishing.ServerSideModelExecutionDuration";
    pub const SERVER_SIDE_MODEL_EXECUTION_ERROR: &str =
        "SBClientPhishing.ServerSideModelExecutionError";
    pub const SERVER_SIDE_MODEL_HIT_QUOTA_AFTER_EXTRACTION: &str =
        "SBClientPhishing.ServerSideModelHitQuotaAfterExtraction";
    pub const SERVER_SIDE_MODEL_QUOTA_COUNT_ON_LOOKUP: &str =
        "SBClientPhishing.ServerSideModelQuotaCountOnLookup";
    pub const SERVER_SIDE_MODEL_QUOTA_COUNT_ON_SCAM_WARNING_SHOWN: &str =
        "SBClientPhishing.ServerSideModelQuotaCountOnScamWarningShown";
    pub const SERVER_SIDE_MODEL_PREF_EMPTY_WHEN_REMOVING_QUOTA: &str =
        "SBClientPhishing.ServerSideModelPrefEmptyWhenRemovingQuota";
}

/// The remote model executor that the delegate calls. `QualityLogEntry` is
/// `()`: the class does not read the model quality log entry, and the callback
/// ignores it.
pub type SharedRemoteModelExecutor = Rc<dyn RemoteModelExecutor<QualityLogEntry = ()>>;

/// The virtual functions that the platforms override in C++:
/// `GetServerModelVersion()` and `ShouldRequestIntelligentScanForPlatformTrigger()`.
pub trait IntelligentScanPlatform {
    /// Returns the server model version to report in [`IntelligentScanResult`].
    fn server_model_version(&self) -> i32;

    /// Called after the killswitch, Enhanced Safe Browsing and shared trigger
    /// checks fail, so that a platform can opt in more trigger types.
    fn should_request_intelligent_scan_for_platform_trigger(
        &self,
        verdict: &ClientPhishingRequest,
    ) -> bool;
}

/// `IntelligentScanDelegateBase::Shared` state. The C++ members of the class
/// that the inquiries use through their parent pointer.
struct Shared {
    pref: Rc<PrefService>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    features: FeatureList,
    platform: Box<dyn IntelligentScanPlatform>,
    // Used for server-side model execution. Empty after shutdown.
    remote_model_executor: RefCell<Option<SharedRemoteModelExecutor>>,
    inquiries: RefCell<BTreeMap<UnguessableToken, Rc<Inquiry>>>,
    pref_change_registrar: PrefChangeRegistrar,
    is_feature_enabled: bool,
}

/// `IntelligentScanDelegateBase::Inquiry`: one intelligent scan request.
struct Inquiry {
    scan_id: UnguessableToken,
    callback: RefCell<Option<IntelligentScanDoneCallback>>,
    was_start_called: Cell<bool>,
}

/// The shared server-side implementation of [`IntelligentScanDelegate`].
pub struct IntelligentScanDelegateBase {
    shared: Rc<Shared>,
}

impl IntelligentScanDelegateBase {
    /// Creates the delegate. `features` is the feature list that the C++ code
    /// reads through `base::FeatureList`: it is taken once, when the delegate
    /// is created. `remote_model_executor` is `None` if there is no executor.
    pub fn new(
        pref: Rc<PrefService>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        features: FeatureList,
        remote_model_executor: Option<SharedRemoteModelExecutor>,
        platform: Box<dyn IntelligentScanPlatform>,
    ) -> Self {
        let is_feature_enabled = !features.is_enabled(&CLIENT_SIDE_DETECTION_KILLSWITCH);
        let shared = Rc::new(Shared {
            pref,
            clock,
            histograms,
            features,
            platform,
            remote_model_executor: RefCell::new(remote_model_executor),
            inquiries: RefCell::new(BTreeMap::new()),
            pref_change_registrar: PrefChangeRegistrar::default(),
            is_feature_enabled,
        });
        if is_feature_enabled {
            shared.pref_change_registrar.init(&shared.pref);
            let weak: Weak<Shared> = Rc::downgrade(&shared);
            shared.pref_change_registrar.add_closure(
                SAFE_BROWSING_ENHANCED,
                Rc::new(move || {
                    if let Some(shared) = weak.upgrade() {
                        shared.on_prefs_updated();
                    }
                }),
            );
        }
        Self { shared }
    }

    /// `ShouldRequestIntelligentScan(ClientPhishingRequest*)`. `None` is the
    /// null verdict of the C++ code.
    pub fn should_request_intelligent_scan_for_verdict(
        &self,
        verdict: Option<&ClientPhishingRequest>,
    ) -> bool {
        let shared = &self.shared;
        let Some(verdict) = verdict else {
            return false;
        };
        if !shared.is_feature_enabled || !is_enhanced_protection_enabled(&shared.pref) {
            return false;
        }

        if verdict.client_side_detection_type() == ClientSideDetectionType::IMAGE_EMBEDDING_MATCH
            && verdict.is_phishing()
            && CSD_IMAGE_EMBEDDING_MATCH_WITH_INTELLIGENT_SCAN.get(&shared.features)
        {
            return true;
        }

        if verdict.client_side_detection_type() == ClientSideDetectionType::FORCE_REQUEST
            && verdict.has_llama_forced_trigger_info()
            && verdict.llama_forced_trigger_info().intelligent_scan()
        {
            return true;
        }

        shared
            .platform
            .should_request_intelligent_scan_for_platform_trigger(verdict)
    }

    /// `GetIntelligentScanModelType`.
    pub fn model_type_for_scan(&self) -> ModelType {
        let executor_present = self.shared.remote_model_executor.borrow().is_some();
        if !self.shared.is_feature_enabled || !executor_present {
            return ModelType::NotSupportedServerSide;
        }
        ModelType::ServerSide
    }

    /// `IsAtIntelligentScanQuota`. It prunes the expired timestamps first.
    pub fn is_at_quota(&self) -> bool {
        self.shared.is_at_quota()
    }

    /// `StartIntelligentScan`.
    pub fn start_scan(
        &self,
        rendered_texts: String,
        url: String,
        tab_screenshot: Option<String>,
        callback: IntelligentScanDoneCallback,
    ) -> Option<UnguessableToken> {
        let shared = &self.shared;
        let executor = shared.remote_model_executor.borrow().clone();
        let model_type = self.model_type_for_scan();
        let executor = match executor {
            Some(executor) if is_intelligent_scan_available(model_type) => executor,
            _ => {
                callback(IntelligentScanResult::failure(
                    IntelligentScanResult::MODEL_VERSION_UNAVAILABLE,
                    model_type,
                    IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_UNAVAILABLE,
                ));
                return None;
            }
        };

        // Check the quota again after page extraction, so that concurrent
        // inquiries cannot pass the daily limit. Logged separately from the
        // quota check before extraction, to keep the histograms symmetric.
        let is_at_quota = shared.is_at_quota();
        shared.histograms.record(
            histogram::SERVER_SIDE_MODEL_HIT_QUOTA_AFTER_EXTRACTION,
            is_at_quota as i64,
        );
        if is_at_quota {
            callback(IntelligentScanResult::failure(
                IntelligentScanResult::MODEL_VERSION_UNAVAILABLE,
                ModelType::ServerSide,
                IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_EXCEED_QUOTA,
            ));
            return None;
        }

        let scan_id = UnguessableToken::create(&SystemRandom);
        let inquiry = Rc::new(Inquiry {
            scan_id,
            callback: RefCell::new(Some(callback)),
            was_start_called: Cell::new(false),
        });
        let previous = shared
            .inquiries
            .borrow_mut()
            .insert(scan_id, inquiry.clone());
        assert!(previous.is_none(), "the scan ID is random and must be new");
        inquiry.start(shared, &executor, rendered_texts, url, tab_screenshot);
        Some(scan_id)
    }

    /// `CancelIntelligentScan`.
    pub fn cancel_scan(&self, scan_id: &UnguessableToken) -> bool {
        self.shared.cancel(scan_id)
    }

    /// `ShouldShowScamWarning`.
    pub fn should_show_warning(&self, verdict: Option<IntelligentScanVerdict>) -> bool {
        let Some(verdict) = verdict else {
            return false;
        };
        if verdict == IntelligentScanVerdict::INTELLIGENT_SCAN_VERDICT_UNSPECIFIED
            || verdict == IntelligentScanVerdict::INTELLIGENT_SCAN_VERDICT_SAFE
            || verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_CATCH_ALL_TELEMETRY
        {
            return false;
        }
        if verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_BILLING {
            return self
                .shared
                .features
                .is_enabled(&CLIENT_SIDE_DETECTION_TRICK_TO_BILL);
        }
        verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_1
            || verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_2
            || verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_3
            || verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_VERDICT_4
            || verdict == IntelligentScanVerdict::SCAM_EXPERIMENT_CATCH_ALL_ENFORCEMENT
    }

    /// `OnScamWarningShown`: records the quota count, then refunds one quota.
    pub fn on_warning_shown(&self) {
        let shared = &self.shared;
        let count = shared.timestamps_len();
        shared.histograms.record(
            histogram::SERVER_SIDE_MODEL_QUOTA_COUNT_ON_SCAM_WARNING_SHOWN,
            count as i64,
        );
        // The scan shows a warning and is effective, so the quota is refunded.
        self.refund_quota();
    }

    /// `RefundIntelligentScanQuota`.
    pub fn refund_quota(&self) {
        self.shared.refund_quota();
    }

    /// `GetAliveInquiryCountForTesting`.
    pub fn get_alive_inquiry_count_for_testing(&self) -> usize {
        self.shared.inquiries.borrow().len()
    }

    /// `Shutdown`.
    pub fn shutdown(&self) {
        self.shared.reset_all_inquiries();
        *self.shared.remote_model_executor.borrow_mut() = None;
        self.shared.pref_change_registrar.remove_all();
    }
}

impl Shared {
    fn on_prefs_updated(&self) {
        if !is_enhanced_protection_enabled(&self.pref) {
            self.reset_all_inquiries();
        }
    }

    /// `ResetAllInquiries`. The inquiries are dropped outside the borrow, since
    /// dropping a callback can run code.
    fn reset_all_inquiries(&self) {
        let dropped = std::mem::take(&mut *self.inquiries.borrow_mut());
        drop(dropped);
    }

    fn timestamps_len(&self) -> usize {
        self.pref
            .get_list(SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS)
            .len()
    }

    /// `IsAtIntelligentScanQuota`.
    fn is_at_quota(&self) -> bool {
        let now = self.clock.now();
        let is_expired = |timestamp: &Value| -> bool {
            // A value that cannot be converted to a time is invalid, and is removed.
            match value_to_time(timestamp) {
                None => true,
                Some(report_time) => report_time + INTELLIGENT_SCAN_QUOTA_INTERVAL < now,
            }
        };

        let timestamps = self
            .pref
            .get_list(SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS);
        if timestamps.iter().any(is_expired) {
            ScopedListPrefUpdate::new(&self.pref, SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS)
                .get(|list| list.retain(|timestamp| !is_expired(timestamp)));
        }

        self.timestamps_len() >= MAX_INTELLIGENT_SCANS_PER_DAY
    }

    /// `AddIntelligentScanQuota`.
    fn add_quota(&self) {
        let now = self.clock.now();
        let size =
            ScopedListPrefUpdate::new(&self.pref, SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS)
                .get(|list| {
                    list.push(time_to_value(now));
                    list.len()
                });
        self.histograms.record(
            histogram::SERVER_SIDE_MODEL_QUOTA_COUNT_ON_LOOKUP,
            size as i64,
        );
    }

    /// `RefundIntelligentScanQuota`: removes the most recent timestamp.
    fn refund_quota(&self) {
        let histograms = &self.histograms;
        ScopedListPrefUpdate::new(&self.pref, SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS).get(
            |list| {
                let empty = list.is_empty();
                histograms.record(
                    histogram::SERVER_SIDE_MODEL_PREF_EMPTY_WHEN_REMOVING_QUOTA,
                    empty as i64,
                );
                if !empty {
                    list.pop();
                }
            },
        );
    }

    /// `CancelIntelligentScan`. The inquiry is dropped outside the borrow.
    fn cancel(&self, scan_id: &UnguessableToken) -> bool {
        let removed = self.inquiries.borrow_mut().remove(scan_id);
        removed.is_some()
    }
}

impl Inquiry {
    /// `Inquiry::Start`.
    fn start(
        self: &Rc<Self>,
        shared: &Rc<Shared>,
        executor: &SharedRemoteModelExecutor,
        rendered_texts: String,
        url: String,
        tab_screenshot: Option<String>,
    ) {
        assert!(
            !self.was_start_called.get(),
            "Start() should only be called once per inquiry."
        );
        self.was_start_called.set(true);

        shared.add_quota();
        let mut request = ScamDetectionRequest {
            rendered_text: Some(rendered_texts),
            ..Default::default()
        };
        if shared
            .features
            .is_enabled(&CLIENT_SIDE_DETECTION_SCAM_DETECTION_REQUEST_WITH_URL)
        {
            request.url = Some(url);
        }
        if let Some(screenshot) = tab_screenshot {
            request.tab_screenshot = Some(screenshot.into_bytes());
        }

        let start_time = shared.clock.now_ticks();
        let weak_inquiry = Rc::downgrade(self);
        let weak_shared = Rc::downgrade(shared);
        executor.execute_model(
            ModelBasedCapabilityKey::ScamDetection,
            &request,
            &ModelExecutionOptions::default(),
            Box::new(move |result, _log_entry| {
                // The inquiry is gone if it was cancelled: then the callback is
                // not run.
                let (Some(inquiry), Some(shared)) = (weak_inquiry.upgrade(), weak_shared.upgrade())
                else {
                    return;
                };
                inquiry.on_remote_execution(&shared, start_time, result);
            }),
        );
        // Do not use `self` or `shared` here: the callback may already have
        // removed this inquiry.
    }

    /// `Inquiry::RemoteExecutionCallback`.
    fn on_remote_execution(
        &self,
        shared: &Shared,
        start_time: TimeTicks,
        result: OptimizationGuideModelExecutionResult,
    ) {
        let execution_success = result.response.is_ok();
        shared.histograms.record(
            histogram::SERVER_SIDE_MODEL_EXECUTION_SUCCESS,
            execution_success as i64,
        );
        let elapsed = shared.clock.now_ticks() - start_time;
        shared.histograms.record(
            histogram::SERVER_SIDE_MODEL_EXECUTION_DURATION,
            elapsed.in_millis(),
        );

        let model_version = shared.platform.server_model_version();
        let scan_result = match result.response {
            Err(error) => {
                shared.histograms.record(
                    histogram::SERVER_SIDE_MODEL_EXECUTION_ERROR,
                    error.error() as i64,
                );
                IntelligentScanResult::failure(
                    model_version,
                    ModelType::ServerSide,
                    IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_OUTPUT_MISSING,
                )
            }
            Ok(any) => match parsed_scam_detection_response(&any) {
                None => IntelligentScanResult::failure(
                    model_version,
                    ModelType::ServerSide,
                    IntelligentScanInfo_NoInfoReason::SERVER_SIDE_MODEL_OUTPUT_MISSING,
                ),
                Some(response) => IntelligentScanResult::success(
                    response.brand.unwrap_or_default(),
                    response.intent.unwrap_or_default(),
                    model_version,
                    ModelType::ServerSide,
                    response.scam_score,
                ),
            },
        };

        // Take the callback before the inquiry is removed, so that the inquiry
        // is not used after the callback runs.
        let callback = self.callback.borrow_mut().take();
        assert!(callback.is_some(), "the callback runs once per inquiry");
        shared.cancel(&self.scan_id);
        if let Some(callback) = callback {
            callback(scan_result);
        }
    }
}

/// `ParsedAnyMetadata<ScamDetectionResponse>`. The type names are compared by
/// their last part, as in `components/omnibox`, since the type is not a
/// `ProtoTypeName` of this crate.
fn parsed_scam_detection_response(any: &ProtoAny) -> Option<ScamDetectionResponse> {
    let type_url = any.type_url.as_deref()?;
    let any_type_name = type_url.rsplit(['/', '.']).next()?;
    let type_name = SCAM_DETECTION_RESPONSE_TYPE_NAME.rsplit('.').next()?;
    if any_type_name != type_name {
        return None;
    }
    ScamDetectionResponse::decode(any.value.as_deref().unwrap_or(&[])).ok()
}

impl IntelligentScanDelegate for IntelligentScanDelegateBase {
    fn should_request_intelligent_scan(&mut self, verdict: &mut ClientPhishingRequest) -> bool {
        self.should_request_intelligent_scan_for_verdict(Some(verdict))
    }

    fn get_intelligent_scan_model_type(
        &mut self,
        _log_failed_eligibility_reason: bool,
    ) -> ModelType {
        self.model_type_for_scan()
    }

    fn is_at_intelligent_scan_quota(&mut self) -> bool {
        self.is_at_quota()
    }

    fn start_intelligent_scan(
        &mut self,
        rendered_texts: String,
        url: String,
        tab_screenshot: Option<String>,
        callback: IntelligentScanDoneCallback,
    ) -> Option<UnguessableToken> {
        self.start_scan(rendered_texts, url, tab_screenshot, callback)
    }

    fn cancel_intelligent_scan(&mut self, scan_id: &UnguessableToken) -> bool {
        self.cancel_scan(scan_id)
    }

    fn should_show_scam_warning(&mut self, verdict: Option<IntelligentScanVerdict>) -> bool {
        self.should_show_warning(verdict)
    }

    fn on_scam_warning_shown(&mut self) {
        self.on_warning_shown();
    }

    fn refund_intelligent_scan_quota(&mut self) {
        self.refund_quota();
    }
}

impl KeyedService for IntelligentScanDelegateBase {
    fn shutdown(&mut self) {
        IntelligentScanDelegateBase::shutdown(self);
    }
}

#[cfg(test)]
#[path = "intelligent_scan_delegate_base_tests.rs"]
mod tests;
