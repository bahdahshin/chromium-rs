// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Delegate for intelligent scanning from client-side detection.
//!
//! Port of `components/safe_browsing/core/browser/client_side_detection/intelligent_scan_delegate/intelligent_scan_delegate.h`
//! and `.cc`.

use chromium_base::token::UnguessableToken;
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientPhishingRequest, IntelligentScanInfo_NoInfoReason, IntelligentScanVerdict,
};
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `IntelligentScanDelegate::ModelType`: the model that the client uses to
/// perform an intelligent scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ModelType {
    NotSupportedOnDevice = 0,
    NotSupportedServerSide = 1,
    OnDevice = 2,
    ServerSide = 3,
}

/// `IntelligentScanDelegate::IntelligentScanResult`: the result of an
/// intelligent scan.
#[derive(Clone, Debug, PartialEq)]
pub struct IntelligentScanResult {
    pub brand: String,
    pub intent: String,
    pub scam_score: Option<f32>,
    pub model_version: i32,
    pub execution_success: bool,
    pub model_type: ModelType,
    pub no_info_reason: IntelligentScanInfo_NoInfoReason,
}

impl IntelligentScanResult {
    /// `kModelVersionUnavailable`.
    pub const MODEL_VERSION_UNAVAILABLE: i32 = -1;
    /// `kDefaultServerModelVersion`: the magic number for the default server
    /// model version.
    pub const DEFAULT_SERVER_MODEL_VERSION: i32 = 1000;

    /// `IntelligentScanResult::Success()`.
    pub fn success(
        brand: String,
        intent: String,
        model_version: i32,
        model_type: ModelType,
        scam_score: Option<f32>,
    ) -> Self {
        Self {
            brand,
            intent,
            scam_score,
            model_version,
            execution_success: true,
            model_type,
            no_info_reason: IntelligentScanInfo_NoInfoReason::NO_INFO_REASON_UNSPECIFIED,
        }
    }

    /// `IntelligentScanResult::Failure()`.
    pub fn failure(
        model_version: i32,
        model_type: ModelType,
        no_info_reason: IntelligentScanInfo_NoInfoReason,
    ) -> Self {
        Self {
            brand: String::new(),
            intent: String::new(),
            scam_score: None,
            model_version,
            execution_success: false,
            model_type,
            no_info_reason,
        }
    }
}

impl Default for IntelligentScanResult {
    /// Default value: empty text, no score, model version 0, not executed,
    /// model type `NotSupportedOnDevice` and no reason.
    fn default() -> Self {
        Self {
            brand: String::new(),
            intent: String::new(),
            scam_score: None,
            model_version: 0,
            execution_success: false,
            model_type: ModelType::NotSupportedOnDevice,
            no_info_reason: IntelligentScanInfo_NoInfoReason::NO_INFO_REASON_UNSPECIFIED,
        }
    }
}

/// `IntelligentScanDelegate::IntelligentScanDoneCallback`.
pub type IntelligentScanDoneCallback = Box<dyn FnOnce(IntelligentScanResult)>;

/// `IntelligentScanDelegate::IsIntelligentScanAvailable()`: whether an
/// intelligent scan is available for the given model type.
pub fn is_intelligent_scan_available(model_type: ModelType) -> bool {
    match model_type {
        ModelType::NotSupportedOnDevice | ModelType::NotSupportedServerSide => false,
        ModelType::OnDevice | ModelType::ServerSide => true,
    }
}

/// `IntelligentScanDelegate`: the delegate for intelligent scanning from
/// client-side detection. A keyed service.
pub trait IntelligentScanDelegate: KeyedService {
    /// Determines if an intelligent scan should be requested based on the
    /// verdict. Called from client-side detection.
    fn should_request_intelligent_scan(&mut self, verdict: &mut ClientPhishingRequest) -> bool;

    /// Returns the model type that the client uses to perform intelligent
    /// scan. Also logs failed eligibility reason histograms if
    /// `log_failed_eligibility_reason` is true.
    fn get_intelligent_scan_model_type(&mut self, log_failed_eligibility_reason: bool)
        -> ModelType;

    /// Returns whether the daily quota for server-side intelligent scans has
    /// been reached. Implementations that do not enforce a daily quota return
    /// false. May prune expired quota timestamps, and must not emit
    /// inquiry-time UMA histograms.
    fn is_at_intelligent_scan_quota(&mut self) -> bool {
        false
    }

    /// Gets the intelligent scan result. The callback is given an empty result
    /// if intelligent scan is not available. Returns a token that can be used
    /// to cancel the request. The token is `None` in case the inquiry fails
    /// immediately without start.
    fn start_intelligent_scan(
        &mut self,
        rendered_texts: String,
        url: String,
        tab_screenshot: Option<String>,
        callback: IntelligentScanDoneCallback,
    ) -> Option<UnguessableToken>;

    /// Cancels a specific intelligent scan request. If `scan_id` is ongoing,
    /// it returns true, and false otherwise.
    fn cancel_intelligent_scan(&mut self, scan_id: &UnguessableToken) -> bool;

    /// Determines if a client-side detection scam warning should be shown
    /// based on the intelligent scan verdict.
    fn should_show_scam_warning(&mut self, verdict: Option<IntelligentScanVerdict>) -> bool;

    /// Called when a scam warning is shown based on an intelligent scan
    /// verdict. Records warning-shown quota metrics and refunds the consumed
    /// scan quota. The default does nothing.
    fn on_scam_warning_shown(&mut self) {}

    /// Refunds the most recent consumed intelligent scan quota entry without
    /// recording scam-warning-shown metrics. The default does nothing.
    fn refund_intelligent_scan_quota(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_intelligent_scan_available() {
        assert!(!super::is_intelligent_scan_available(
            ModelType::NotSupportedOnDevice
        ));
        assert!(!super::is_intelligent_scan_available(
            ModelType::NotSupportedServerSide
        ));
        assert!(super::is_intelligent_scan_available(ModelType::OnDevice));
        assert!(super::is_intelligent_scan_available(ModelType::ServerSide));
    }

    #[test]
    fn success_sets_fields_and_no_reason() {
        let result = IntelligentScanResult::success(
            "brand".to_string(),
            "intent".to_string(),
            7,
            ModelType::ServerSide,
            Some(0.5),
        );
        assert_eq!(result.brand, "brand");
        assert_eq!(result.intent, "intent");
        assert_eq!(result.scam_score, Some(0.5));
        assert_eq!(result.model_version, 7);
        assert!(result.execution_success);
        assert_eq!(result.model_type, ModelType::ServerSide);
        assert_eq!(
            result.no_info_reason,
            IntelligentScanInfo_NoInfoReason::NO_INFO_REASON_UNSPECIFIED
        );
    }

    #[test]
    fn failure_clears_text_and_score() {
        let result = IntelligentScanResult::failure(
            IntelligentScanResult::MODEL_VERSION_UNAVAILABLE,
            ModelType::OnDevice,
            IntelligentScanInfo_NoInfoReason::EMPTY_TEXT,
        );
        assert!(result.brand.is_empty());
        assert!(result.intent.is_empty());
        assert_eq!(result.scam_score, None);
        assert_eq!(result.model_version, -1);
        assert!(!result.execution_success);
        assert_eq!(result.model_type, ModelType::OnDevice);
        assert_eq!(
            result.no_info_reason,
            IntelligentScanInfo_NoInfoReason::EMPTY_TEXT
        );
    }
}
