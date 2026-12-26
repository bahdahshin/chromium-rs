// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_error.h`. The methods that
//! `session_error.cc` defines (`GetDeletionReason`, `IsServerError` and
//! `GetRefreshResult`) are not in this crate.

use crate::failed_request::FailedRequest;

/// `SessionError::ErrorType`. The values are persisted to logs. The values that
/// the C++ marks as deprecated are not here, and their numbers are not reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ErrorType {
    /// Only used for metrics, a session error will never have this error type.
    #[default]
    Success = 0,
    SigningKeyGenerationError = 1,
    SigningError = 2,
    ServerRequestedTermination = 5,
    InvalidSessionId = 7,
    InvalidChallenge = 9,
    TooManyChallenges = 10,
    InvalidFetcherUrl = 11,
    InvalidRefreshUrl = 12,
    TransientHttpError = 13,
    ScopeOriginSameSiteMismatch = 15,
    RefreshUrlSameSiteMismatch = 16,
    MismatchedSessionId = 18,
    MissingScope = 21,
    NoCredentials = 22,
    SubdomainRegistrationWellKnownUnavailable = 24,
    SubdomainRegistrationUnauthorized = 25,
    SubdomainRegistrationWellKnownMalformed = 26,
    SessionProviderWellKnownUnavailable = 28,
    RelyingPartyWellKnownUnavailable = 30,
    FederatedKeyThumbprintMismatch = 32,
    InvalidFederatedSessionUrl = 33,
    InvalidFederatedKey = 35,
    TooManyRelyingOriginLabels = 36,
    BoundCookieSetForbidden = 37,
    NetError = 38,
    ProxyError = 39,
    EmptySessionConfig = 41,
    InvalidCredentialsConfig = 42,
    InvalidCredentialsType = 43,
    InvalidCredentialsEmptyName = 44,
    InvalidCredentialsCookie = 45,
    PersistentHttpError = 46,
    RegistrationAttemptedChallenge = 47,
    InvalidScopeOrigin = 48,
    ScopeOriginContainsPath = 49,
    RefreshInitiatorNotString = 50,
    RefreshInitiatorInvalidHostPattern = 51,
    InvalidScopeSpecification = 52,
    MissingScopeSpecificationType = 53,
    EmptyScopeSpecificationDomain = 54,
    EmptyScopeSpecificationPath = 55,
    InvalidScopeSpecificationType = 56,
    InvalidScopeIncludeSite = 57,
    MissingScopeIncludeSite = 58,
    FederatedNotAuthorizedByProvider = 59,
    FederatedNotAuthorizedByRelyingParty = 60,
    SessionProviderWellKnownMalformed = 61,
    SessionProviderWellKnownHasProviderOrigin = 62,
    RelyingPartyWellKnownMalformed = 63,
    RelyingPartyWellKnownHasRelyingOrigins = 64,
    InvalidFederatedSessionProviderSessionMissing = 65,
    InvalidFederatedSessionWrongProviderOrigin = 66,
    InvalidCredentialsCookieCreationTime = 67,
    InvalidCredentialsCookieName = 68,
    InvalidCredentialsCookieParsing = 69,
    InvalidCredentialsCookieUnpermittedAttribute = 70,
    InvalidCredentialsCookieInvalidDomain = 71,
    InvalidCredentialsCookiePrefix = 72,
    InvalidScopeRulePath = 73,
    InvalidScopeRuleHostPattern = 74,
    ScopeRuleOriginScopedHostPatternMismatch = 75,
    ScopeRuleSiteScopedHostPatternMismatch = 76,
    SigningQuotaExceeded = 77,
    InvalidConfigJson = 78,
    InvalidFederatedSessionProviderFailedToRestoreKey = 79,
    FailedToUnwrapKey = 80,
    SessionDeletedDuringRefresh = 81,
    TransientSigningError = 82,
    CrossOriginRegistrationSiteNotIncluded = 83,
    AttestationKeyGenerationError = 84,
    PreProvisionedKeyAccessNotGranted = 86,
    PreProvisionedKeyNotFound = 87,
    AttestationCertificationError = 88,
    AttestationSigningError = 89,
    FederatedRegistrationRedirected = 90,
    CrossSiteRefreshSessionConfig = 91,
    PreProvisionedKeyInUse = 92,
    PreProvisionedKeyDeletedDuringRegistration = 93,
    CrossSiteRegistrationSessionConfig = 94,
}

impl ErrorType {
    /// `kMaxValue`.
    pub const MAX_VALUE: ErrorType = ErrorType::CrossSiteRegistrationSessionConfig;
}

/// `net::device_bound_sessions::SessionError`: an error from a session
/// operation.
#[derive(Clone, Debug)]
pub struct SessionError {
    /// The error. The C++ field is `type`.
    pub error_type: ErrorType,
    /// If a network request failed during registration or refresh, details
    /// about that request.
    pub failed_request: Option<FailedRequest>,
}

impl SessionError {
    /// `explicit SessionError(ErrorType type)`.
    pub fn new(error_type: ErrorType) -> Self {
        Self {
            error_type,
            failed_request: None,
        }
    }
}

/// `SessionErrorOr<T>`: a value, or the error type.
pub type SessionErrorOr<T> = Result<T, ErrorType>;
