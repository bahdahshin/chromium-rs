// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Error codes of the remoting protocol. Ports `remoting/base/errors.{h,cc}`.

use crate::name_value_map::{name_to_value, value_to_name, NameMapElement};
use chromium_proto::remoting::proto::error_code as proto_error_code;

/// `ErrorCode`. The values are stable: do not change them, since they are sent
/// between versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErrorCode {
    Ok = 0,
    PeerIsOffline = 1,
    SessionRejected = 2,
    IncompatibleProtocol = 3,
    AuthenticationFailed = 4,
    InvalidAccount = 5,
    ChannelConnectionError = 6,
    SignalingError = 7,
    SignalingTimeout = 8,
    HostOverload = 9,
    MaxSessionLength = 10,
    HostConfigurationError = 11,
    UnknownError = 12,
    ElevationError = 13,
    HostCertificateError = 14,
    HostRegistrationError = 15,
    ExistingAdminSession = 16,
    AuthzPolicyCheckFailed = 17,
    DisallowedByPolicy = 18,
    LocationAuthzPolicyCheckFailed = 19,
    UnauthorizedAccount = 20,
    ReauthzPolicyCheckFailed = 21,
    NoCommonAuthMethod = 22,
    LoginScreenNotSupported = 23,
    SessionPoliciesChanged = 24,
    UnexpectedAuthenticatorError = 25,
    InvalidState = 26,
    InvalidArgument = 27,
    NetworkFailure = 28,
    OperationTimeout = 29,
    SoftwareUpgraded = 30,
    LocalSessionRunning = 31,
    UncurtainedSession = 32,
}

/// `kMaxValue` of `ErrorCode`.
pub const MAX_VALUE: ErrorCode = ErrorCode::UncurtainedSession;

const ERROR_CODE_NAMES: [NameMapElement<ErrorCode>; 33] = [
    NameMapElement {
        value: ErrorCode::Ok,
        name: "OK",
    },
    NameMapElement {
        value: ErrorCode::PeerIsOffline,
        name: "PEER_IS_OFFLINE",
    },
    NameMapElement {
        value: ErrorCode::SessionRejected,
        name: "SESSION_REJECTED",
    },
    NameMapElement {
        value: ErrorCode::IncompatibleProtocol,
        name: "INCOMPATIBLE_PROTOCOL",
    },
    NameMapElement {
        value: ErrorCode::AuthenticationFailed,
        name: "AUTHENTICATION_FAILED",
    },
    NameMapElement {
        value: ErrorCode::InvalidAccount,
        name: "INVALID_ACCOUNT",
    },
    NameMapElement {
        value: ErrorCode::ChannelConnectionError,
        name: "CHANNEL_CONNECTION_ERROR",
    },
    NameMapElement {
        value: ErrorCode::SignalingError,
        name: "SIGNALING_ERROR",
    },
    NameMapElement {
        value: ErrorCode::SignalingTimeout,
        name: "SIGNALING_TIMEOUT",
    },
    NameMapElement {
        value: ErrorCode::HostOverload,
        name: "HOST_OVERLOAD",
    },
    NameMapElement {
        value: ErrorCode::MaxSessionLength,
        name: "MAX_SESSION_LENGTH",
    },
    NameMapElement {
        value: ErrorCode::HostConfigurationError,
        name: "HOST_CONFIGURATION_ERROR",
    },
    NameMapElement {
        value: ErrorCode::ElevationError,
        name: "ELEVATION_ERROR",
    },
    NameMapElement {
        value: ErrorCode::HostCertificateError,
        name: "HOST_CERTIFICATE_ERROR",
    },
    NameMapElement {
        value: ErrorCode::HostRegistrationError,
        name: "HOST_REGISTRATION_ERROR",
    },
    NameMapElement {
        value: ErrorCode::UnknownError,
        name: "UNKNOWN_ERROR",
    },
    NameMapElement {
        value: ErrorCode::ExistingAdminSession,
        name: "EXISTING_ADMIN_SESSION",
    },
    NameMapElement {
        value: ErrorCode::AuthzPolicyCheckFailed,
        name: "AUTHZ_POLICY_CHECK_FAILED",
    },
    NameMapElement {
        value: ErrorCode::DisallowedByPolicy,
        name: "DISALLOWED_BY_POLICY",
    },
    NameMapElement {
        value: ErrorCode::LocationAuthzPolicyCheckFailed,
        name: "LOCATION_AUTHZ_POLICY_CHECK_FAILED",
    },
    NameMapElement {
        value: ErrorCode::UnauthorizedAccount,
        name: "UNAUTHORIZED_ACCOUNT",
    },
    NameMapElement {
        value: ErrorCode::ReauthzPolicyCheckFailed,
        name: "REAUTHZ_POLICY_CHECK_FAILED",
    },
    NameMapElement {
        value: ErrorCode::NoCommonAuthMethod,
        name: "NO_COMMON_AUTH_METHOD",
    },
    NameMapElement {
        value: ErrorCode::LoginScreenNotSupported,
        name: "LOGIN_SCREEN_NOT_SUPPORTED",
    },
    NameMapElement {
        value: ErrorCode::SessionPoliciesChanged,
        name: "SESSION_POLICIES_CHANGED",
    },
    NameMapElement {
        value: ErrorCode::UnexpectedAuthenticatorError,
        name: "UNEXPECTED_AUTHENTICATOR_ERROR",
    },
    NameMapElement {
        value: ErrorCode::InvalidState,
        name: "INVALID_STATE",
    },
    NameMapElement {
        value: ErrorCode::InvalidArgument,
        name: "INVALID_ARGUMENT",
    },
    NameMapElement {
        value: ErrorCode::NetworkFailure,
        name: "NETWORK_FAILURE",
    },
    NameMapElement {
        value: ErrorCode::OperationTimeout,
        name: "OPERATION_TIMEOUT",
    },
    NameMapElement {
        value: ErrorCode::SoftwareUpgraded,
        name: "SOFTWARE_UPGRADED",
    },
    NameMapElement {
        value: ErrorCode::LocalSessionRunning,
        name: "LOCAL_SESSION_RUNNING",
    },
    NameMapElement {
        value: ErrorCode::UncurtainedSession,
        name: "UNCURTAINED_SESSION",
    },
];

/// Returns the literal string of `error`.
pub fn error_code_to_string(error: ErrorCode) -> &'static str {
    value_to_name(&ERROR_CODE_NAMES, error)
}

/// Parses the name of an error code. Returns `None` if the name is unknown.
pub fn parse_error_code(name: &str) -> Option<ErrorCode> {
    name_to_value(&ERROR_CODE_NAMES, name)
}

/// Converts a protocol `ErrorCode` to the protobuf `ErrorCode`.
pub fn error_code_to_proto_enum(error: ErrorCode) -> proto_error_code::ErrorCode {
    use proto_error_code::ErrorCode as Proto;
    match error {
        ErrorCode::Ok => Proto::NONE,
        ErrorCode::PeerIsOffline => Proto::CLIENT_IS_OFFLINE,
        ErrorCode::SessionRejected => Proto::SESSION_REJECTED,
        ErrorCode::IncompatibleProtocol => Proto::INCOMPATIBLE_PROTOCOL,
        ErrorCode::AuthenticationFailed => Proto::AUTHENTICATION_FAILED,
        ErrorCode::InvalidAccount => Proto::INVALID_ACCOUNT,
        ErrorCode::ChannelConnectionError => Proto::P2P_FAILURE,
        ErrorCode::SignalingError => Proto::SIGNALING_ERROR,
        ErrorCode::SignalingTimeout => Proto::SIGNALING_TIMEOUT,
        ErrorCode::HostOverload => Proto::HOST_OVERLOAD,
        ErrorCode::MaxSessionLength => Proto::MAX_SESSION_LENGTH,
        ErrorCode::HostConfigurationError => Proto::HOST_CONFIGURATION_ERROR,
        ErrorCode::UnknownError => Proto::UNEXPECTED,
        ErrorCode::ElevationError => Proto::ELEVATION_ERROR,
        ErrorCode::HostCertificateError => Proto::HOST_CERTIFICATE_ERROR,
        ErrorCode::HostRegistrationError => Proto::HOST_REGISTRATION_ERROR,
        ErrorCode::ExistingAdminSession => Proto::EXISTING_ADMIN_SESSION,
        ErrorCode::AuthzPolicyCheckFailed => Proto::AUTHZ_POLICY_CHECK_FAILED,
        ErrorCode::DisallowedByPolicy => Proto::DISALLOWED_BY_POLICY,
        ErrorCode::LocationAuthzPolicyCheckFailed => Proto::LOCATION_AUTHZ_POLICY_CHECK_FAILED,
        ErrorCode::UnauthorizedAccount => Proto::UNAUTHORIZED_ACCOUNT,
        ErrorCode::ReauthzPolicyCheckFailed => Proto::REAUTHORIZATION_FAILED,
        ErrorCode::NoCommonAuthMethod => Proto::NO_COMMON_AUTH_METHOD,
        ErrorCode::LoginScreenNotSupported => Proto::LOGIN_SCREEN_NOT_SUPPORTED,
        ErrorCode::SessionPoliciesChanged => Proto::SESSION_POLICIES_CHANGED,
        ErrorCode::UnexpectedAuthenticatorError => Proto::UNEXPECTED_AUTHENTICATOR_ERROR,
        ErrorCode::InvalidState => Proto::INVALID_STATE,
        ErrorCode::InvalidArgument => Proto::INVALID_ARGUMENT,
        ErrorCode::NetworkFailure => Proto::NETWORK_FAILURE,
        ErrorCode::OperationTimeout => Proto::OPERATION_TIMEOUT,
        ErrorCode::SoftwareUpgraded => Proto::SOFTWARE_UPGRADED,
        ErrorCode::LocalSessionRunning => Proto::LOCAL_SESSION_RUNNING,
        ErrorCode::UncurtainedSession => Proto::UNCURTAINED_SESSION,
    }
}
