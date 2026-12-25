// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/personal_context/core/personal_context_types.{h,cc}`:
//! the types of the personal context service.
//!
//! A C++ `base::expected<const T, E>` is a `Result<T, E>` here. The `const`
//! of the value is not kept.

use chromium_base::time::TimeDelta;
use chromium_proto::components::personal_context::proto::context_memory_service::{
    Any, FetchPiiEntitiesResponse,
};

use crate::context_memory_error::ContextMemoryError;

/// `PersonalContextNonEligibilityReason`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonalContextNonEligibilityReason {
    NotSignedIn = 0,
    NotConsumerAccount = 1,
    NotAgeEligible = 2,
    NotLocaleEnUs = 3,
    NotGeoIpUs = 4,
    NotOptedInToContext = 5,
    NotPhotosAndWorkspaceAvailable = 6,
    PersonalIntelligencePrefDisabled = 7,
    NotGlicFirstRun = 8,
    FindAndFillWithGeminiSettingsDisabled = 9,
    NotG1SubscriberOrAndroidPremiumDevice = 10,
    Eligible = 11,
    UnsupportedGlicProvider = 12,
}

impl PersonalContextNonEligibilityReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnsupportedGlicProvider;
}

/// `PersonalContextNonEligibilityReasonToString()`.
pub fn personal_context_non_eligibility_reason_to_string(
    reason: PersonalContextNonEligibilityReason,
) -> &'static str {
    use PersonalContextNonEligibilityReason as Reason;
    match reason {
        Reason::NotSignedIn => "Not signed in",
        Reason::NotConsumerAccount => "Not consumer account",
        Reason::NotAgeEligible => "Not age eligible",
        Reason::NotLocaleEnUs => "Not locale en-US",
        Reason::NotGeoIpUs => "Not GeoIP US",
        Reason::NotOptedInToContext => "Not opted in to context",
        Reason::NotPhotosAndWorkspaceAvailable => "Photos and Workspace context unavailable",
        Reason::PersonalIntelligencePrefDisabled => "Personal Intelligence preferences disabled",
        Reason::NotGlicFirstRun => "Glic first run not complete",
        Reason::FindAndFillWithGeminiSettingsDisabled => {
            "Find and Fill with Gemini settings disabled"
        }
        Reason::NotG1SubscriberOrAndroidPremiumDevice => {
            "Not G1 subscriber or Android premium device"
        }
        Reason::Eligible => "Eligible",
        Reason::UnsupportedGlicProvider => "Unsupported Glic provider",
    }
}

/// `PersonalContextDecryptionStatus`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonalContextDecryptionStatus {
    Success = 0,
    NoKeyManager = 1,
    EmptyEncryptedEntity = 2,
    DecryptionFailed = 3,
    ProtoParseFailed = 4,
}

impl PersonalContextDecryptionStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ProtoParseFailed;
}

/// `PersonalContextEligibilityState`: the global eligibility of the feature
/// for the current profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonalContextEligibilityState {
    /// Not eligible.
    DisabledNotEligible = 0,
    /// Eligible. C++ notes that this value becomes 1 once the force
    /// enablement parameter is removed.
    Eligible = 2,
}

/// `FetchContextResult`: the result of `PersonalContextService::FetchContext`.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchContextResult {
    /// The server response: the feature-specific metadata (originally packed
    /// in an `Any`), or a `ContextMemoryError`.
    pub response: Result<Any, ContextMemoryError>,
    /// The server request ID, used to identify the request in the logs.
    pub server_request_id: String,
}

impl FetchContextResult {
    pub fn new(response: Result<Any, ContextMemoryError>, server_request_id: String) -> Self {
        Self {
            response,
            server_request_id,
        }
    }
}

impl Default for FetchContextResult {
    fn default() -> Self {
        Self::new(Ok(Any::default()), String::new())
    }
}

/// `FetchContextCallback`.
pub type FetchContextCallback = Box<dyn FnOnce(FetchContextResult)>;

/// `FetchPiiEntitiesResult`: the result of `PersonalContextService::FetchPiiEntities`.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchPiiEntitiesResult {
    pub response: Result<FetchPiiEntitiesResponse, ContextMemoryError>,
}

impl FetchPiiEntitiesResult {
    pub fn new(response: Result<FetchPiiEntitiesResponse, ContextMemoryError>) -> Self {
        Self { response }
    }
}

impl Default for FetchPiiEntitiesResult {
    fn default() -> Self {
        Self::new(Ok(FetchPiiEntitiesResponse::default()))
    }
}

/// `FetchPiiContextCallback`.
pub type FetchPiiContextCallback = Box<dyn FnOnce(FetchPiiEntitiesResult)>;

/// `MutateContextResult`: the result of `PersonalContextService::MutateContext()`.
/// It has no default value, and is not copied.
#[derive(Debug, PartialEq)]
pub struct MutateContextResult {
    /// The server response: the feature-specific metadata (an empty `Any`
    /// when the server omits it), or a `ContextMemoryError`.
    pub response: Result<Any, ContextMemoryError>,
    /// The server request ID, used to identify the request in the logs.
    pub server_request_id: String,
}

impl MutateContextResult {
    pub fn new(response: Result<Any, ContextMemoryError>, server_request_id: String) -> Self {
        Self {
            response,
            server_request_id,
        }
    }
}

/// `MutateContextCallback`.
pub type MutateContextCallback = Box<dyn FnOnce(MutateContextResult)>;

/// `ContextMemoryRequestOptions`: optional parameters of the requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextMemoryRequestOptions {
    /// Sets the X-Server-Timeout header of the HTTP request.
    pub request_timeout: Option<TimeDelta>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_eligibility_reason_strings() {
        assert_eq!(
            personal_context_non_eligibility_reason_to_string(
                PersonalContextNonEligibilityReason::NotSignedIn
            ),
            "Not signed in"
        );
        assert_eq!(
            personal_context_non_eligibility_reason_to_string(
                PersonalContextNonEligibilityReason::UnsupportedGlicProvider
            ),
            "Unsupported Glic provider"
        );
        assert_eq!(PersonalContextNonEligibilityReason::MAX_VALUE as i32, 12);
    }

    #[test]
    fn default_results_hold_an_empty_success() {
        assert_eq!(
            FetchContextResult::default(),
            FetchContextResult::new(Ok(Any::default()), String::new())
        );
        assert_eq!(
            FetchPiiEntitiesResult::default().response,
            Ok(FetchPiiEntitiesResponse::default())
        );
    }

    #[test]
    fn decryption_status_max_value() {
        assert_eq!(PersonalContextDecryptionStatus::MAX_VALUE as i32, 4);
        assert_eq!(PersonalContextEligibilityState::Eligible as i32, 2);
    }
}
