// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/policy/remote_commands/crd/public/crd_session_result_codes.{h,cc}`:
//! the result codes of a remotely started Chrome Remote Desktop session, and
//! their conversion to the codes that the policy server receives.

use chromium_proto::components::policy::proto::device_management_backend::StartCrdSessionResultCode;
use remoting_base_s1::errors::ErrorCode;

/// `policy::ExtendedStartCrdSessionResultCode`. The values 1 and 5 were
/// deprecated (`FAILURE_SERVICES_NOT_READY` and `FAILURE_NO_ICE_CONFIG`) and
/// are not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ExtendedStartCrdSessionResultCode {
    /// Successfully obtained access code.
    Success = 0,
    /// Failure as the current user type does not support remotely starting CRD.
    FailureUnsupportedUserType = 2,
    /// Failed as device is currently in use and no interruptUser flag is set.
    FailureNotIdle = 3,
    /// Failed as we could not get OAuth token for whatever reason.
    FailureNoOauthToken = 4,
    /// Failure during attempt to start CRD host and obtain CRD token.
    FailureCrdHostError = 6,
    /// Failure to start a curtained session as we're not in a managed
    /// environment.
    FailureUnmanagedEnvironment = 7,
    /// Failed because RemoteAccessHostAllowEnterpriseRemoteSupportConnections
    /// policy is disabled.
    FailureDisabledByPolicy = 8,
    /// Failure to start because client device is unreachable.
    FailurePeerIsOffline = 9,
    /// Failure to start the session because the local user on the host device
    /// rejected the support session request.
    FailureSessionRejected = 10,
    /// Failure to start because the protocol doesn't match between the host and
    /// the client device.
    FailureIncompatibleProtocol = 11,
    /// Failure to start the session because authentication failed.
    FailureAuthenticationFailed = 12,
    /// Failure to start the session because the admin user's domain is blocked
    /// by policy or if the username is invalid.
    FailureInvalidAccount = 13,
    /// Failure when webrtc operations failed while establishing a channel
    /// connection.
    FailureChannelConnectionError = 14,
    /// Failure when the signaling service is failed or disconnected.
    FailureSignalingError = 15,
    /// Failure when a signaling request has timed out.
    FailureSignalingTimeout = 16,
    /// Failure while starting the session as host was overloaded with failed
    /// login attempts.
    FailureHostOverload = 17,
    /// Failure on the host device when the maximum session length is reached.
    FailureMaxSessionLength = 18,
    /// Failure as the host could not create a desktop environment (for instance
    /// the curtain could not be initialized).
    FailureHostConfigurationError = 19,
    /// Failure as the certificate generation on the host device has failed.
    FailureHostCertificateError = 20,
    /// Failure as the registration support host failed to parse the received
    /// response.
    FailureHostRegistrationError = 21,
    /// Failure to start the session as there is an existing admin session
    /// ongoing on the host device.
    FailureExistingAdminSession = 22,
    /// Failure because the client is authorized to connect to the host device
    /// due to a policy defined by third party auth service has failed.
    FailureAuthzPolicyCheckFailed = 23,
    /// Failure because the client is not authorized to connect to the host
    /// device based on their current location due to a policy defined by the
    /// third party auth service.
    FailureLocationAuthzPolicyCheckFailed = 24,
    /// Failure to start the session as the admin user is not authorized for
    /// starting a remote desktop session.
    FailureUnauthorizedAccount = 25,
    /// Failure as the host is unable to load the device policy.
    FailureHostPolicyError = 26,
    /// Failure as Indicates the remote support host could not start as the
    /// user's domain is not included in the device policy allowlist.
    FailureHostInvalidDomainError = 27,
    /// Host session was disconnected without any error.
    HostSessionDisconnected = 28,
    FailureUnknownError = 29,
    /// Failure because a policy defined by the third party auth service no
    /// longer permits the connection.
    FailureReauthzPolicyCheckFailed = 30,
    /// Failed to find an authentication method that is supported by both the
    /// host and the client.
    FailureNoCommonAuthMethod = 31,
    /// Failure because the session policies have changed.
    FailureSessionPoliciesChanged = 32,
    /// Failure because the session authenticator has returned an unexpected
    /// error.
    FailureUnexpectedAuthenticatorError = 33,
    /// Failure because the application is in an invalid state.
    FailureInvalidState = 34,
    /// Failure because the peer has sent an invalid message. E.g. fields are
    /// missing in the message.
    FailureInvalidArgument = 35,
    /// Failure because a local network issue has prevented the remote
    /// connection.
    FailureNetworkFailure = 36,
    /// Failure when an operation has timed out.
    FailureOperationTimeout = 37,
}

/// `ExtendedStartCrdSessionResultCode::kMaxValue`.
pub const MAX_VALUE: ExtendedStartCrdSessionResultCode =
    ExtendedStartCrdSessionResultCode::FailureOperationTimeout;

/// `policy::ToExtendedStartCrdSessionResultCode`. Every `remoting::ErrorCode`
/// has a result code.
pub fn to_extended_start_crd_session_result_code(
    error_code: ErrorCode,
) -> ExtendedStartCrdSessionResultCode {
    use ExtendedStartCrdSessionResultCode as Code;
    match error_code {
        ErrorCode::Ok => Code::Success,
        ErrorCode::PeerIsOffline => Code::FailurePeerIsOffline,
        ErrorCode::SessionRejected => Code::FailureSessionRejected,
        ErrorCode::IncompatibleProtocol => Code::FailureIncompatibleProtocol,
        ErrorCode::AuthenticationFailed => Code::FailureAuthenticationFailed,
        ErrorCode::InvalidAccount => Code::FailureInvalidAccount,
        ErrorCode::ChannelConnectionError => Code::FailureChannelConnectionError,
        ErrorCode::SignalingError => Code::FailureSignalingError,
        ErrorCode::SignalingTimeout => Code::FailureSignalingTimeout,
        ErrorCode::HostOverload => Code::FailureHostOverload,
        ErrorCode::MaxSessionLength => Code::FailureMaxSessionLength,
        ErrorCode::HostConfigurationError => Code::FailureHostConfigurationError,
        ErrorCode::HostCertificateError => Code::FailureHostCertificateError,
        ErrorCode::HostRegistrationError => Code::FailureHostRegistrationError,
        ErrorCode::ExistingAdminSession => Code::FailureExistingAdminSession,
        ErrorCode::AuthzPolicyCheckFailed => Code::FailureAuthzPolicyCheckFailed,
        ErrorCode::LocationAuthzPolicyCheckFailed => Code::FailureLocationAuthzPolicyCheckFailed,
        ErrorCode::DisallowedByPolicy => Code::FailureDisabledByPolicy,
        ErrorCode::UnauthorizedAccount => Code::FailureUnauthorizedAccount,
        // UnknownError is only reported on Windows, ElevationError only on
        // Mac and LoginScreenNotSupported only on Linux. The last three
        // cannot reach commercial CRD.
        ErrorCode::UnknownError
        | ErrorCode::ElevationError
        | ErrorCode::LoginScreenNotSupported
        | ErrorCode::SoftwareUpgraded
        | ErrorCode::LocalSessionRunning
        | ErrorCode::UncurtainedSession => Code::FailureUnknownError,
        ErrorCode::ReauthzPolicyCheckFailed => Code::FailureReauthzPolicyCheckFailed,
        ErrorCode::NoCommonAuthMethod => Code::FailureNoCommonAuthMethod,
        ErrorCode::SessionPoliciesChanged => Code::FailureSessionPoliciesChanged,
        ErrorCode::UnexpectedAuthenticatorError => Code::FailureUnexpectedAuthenticatorError,
        ErrorCode::InvalidState => Code::FailureInvalidState,
        ErrorCode::InvalidArgument => Code::FailureInvalidArgument,
        ErrorCode::NetworkFailure => Code::FailureNetworkFailure,
        ErrorCode::OperationTimeout => Code::FailureOperationTimeout,
    }
}

/// `policy::ToStartCrdSessionResultCode`. The server is not interested in most
/// of the CRD host failures, so they all map to `FAILURE_CRD_HOST_ERROR`.
pub fn to_start_crd_session_result_code(
    result_code: ExtendedStartCrdSessionResultCode,
) -> StartCrdSessionResultCode {
    use ExtendedStartCrdSessionResultCode as Code;
    match result_code {
        Code::Success => StartCrdSessionResultCode::START_CRD_SESSION_SUCCESS,
        Code::FailureUnsupportedUserType => {
            StartCrdSessionResultCode::FAILURE_UNSUPPORTED_USER_TYPE
        }
        Code::FailureNotIdle => StartCrdSessionResultCode::FAILURE_NOT_IDLE,
        Code::FailureNoOauthToken => StartCrdSessionResultCode::FAILURE_NO_OAUTH_TOKEN,
        Code::FailureCrdHostError => StartCrdSessionResultCode::FAILURE_CRD_HOST_ERROR,
        Code::FailureUnmanagedEnvironment => {
            StartCrdSessionResultCode::FAILURE_UNMANAGED_ENVIRONMENT
        }
        Code::FailureDisabledByPolicy => StartCrdSessionResultCode::FAILURE_DISABLED_BY_POLICY,
        Code::FailureUnknownError => StartCrdSessionResultCode::START_CRD_SESSION_RESULT_UNKNOWN,
        Code::FailureAuthzPolicyCheckFailed
        | Code::FailurePeerIsOffline
        | Code::FailureSessionRejected
        | Code::FailureIncompatibleProtocol
        | Code::FailureAuthenticationFailed
        | Code::FailureInvalidAccount
        | Code::FailureChannelConnectionError
        | Code::FailureSignalingError
        | Code::FailureSignalingTimeout
        | Code::FailureHostOverload
        | Code::FailureMaxSessionLength
        | Code::FailureHostConfigurationError
        | Code::FailureHostCertificateError
        | Code::FailureHostRegistrationError
        | Code::FailureExistingAdminSession
        | Code::FailureLocationAuthzPolicyCheckFailed
        | Code::FailureUnauthorizedAccount
        | Code::FailureHostPolicyError
        | Code::FailureHostInvalidDomainError
        | Code::HostSessionDisconnected
        | Code::FailureReauthzPolicyCheckFailed
        | Code::FailureNoCommonAuthMethod
        | Code::FailureSessionPoliciesChanged
        | Code::FailureUnexpectedAuthenticatorError
        | Code::FailureInvalidState
        | Code::FailureInvalidArgument
        | Code::FailureNetworkFailure
        | Code::FailureOperationTimeout => StartCrdSessionResultCode::FAILURE_CRD_HOST_ERROR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `remoting::ErrorCode`, in the order of the enum.
    const ALL_ERROR_CODES: [ErrorCode; 33] = [
        ErrorCode::Ok,
        ErrorCode::PeerIsOffline,
        ErrorCode::SessionRejected,
        ErrorCode::IncompatibleProtocol,
        ErrorCode::AuthenticationFailed,
        ErrorCode::InvalidAccount,
        ErrorCode::ChannelConnectionError,
        ErrorCode::SignalingError,
        ErrorCode::SignalingTimeout,
        ErrorCode::HostOverload,
        ErrorCode::MaxSessionLength,
        ErrorCode::HostConfigurationError,
        ErrorCode::UnknownError,
        ErrorCode::ElevationError,
        ErrorCode::HostCertificateError,
        ErrorCode::HostRegistrationError,
        ErrorCode::ExistingAdminSession,
        ErrorCode::AuthzPolicyCheckFailed,
        ErrorCode::DisallowedByPolicy,
        ErrorCode::LocationAuthzPolicyCheckFailed,
        ErrorCode::UnauthorizedAccount,
        ErrorCode::ReauthzPolicyCheckFailed,
        ErrorCode::NoCommonAuthMethod,
        ErrorCode::LoginScreenNotSupported,
        ErrorCode::SessionPoliciesChanged,
        ErrorCode::UnexpectedAuthenticatorError,
        ErrorCode::InvalidState,
        ErrorCode::InvalidArgument,
        ErrorCode::NetworkFailure,
        ErrorCode::OperationTimeout,
        ErrorCode::SoftwareUpgraded,
        ErrorCode::LocalSessionRunning,
        ErrorCode::UncurtainedSession,
    ];

    #[test]
    fn max_value_is_last_code() {
        assert_eq!(MAX_VALUE as i32, 37);
        assert_eq!(ExtendedStartCrdSessionResultCode::Success as i32, 0);
        assert_eq!(
            ExtendedStartCrdSessionResultCode::FailureUnknownError as i32,
            29
        );
    }

    #[test]
    fn error_codes_map_to_extended_codes() {
        assert_eq!(
            to_extended_start_crd_session_result_code(ErrorCode::Ok),
            ExtendedStartCrdSessionResultCode::Success
        );
        assert_eq!(
            to_extended_start_crd_session_result_code(ErrorCode::DisallowedByPolicy),
            ExtendedStartCrdSessionResultCode::FailureDisabledByPolicy
        );
        assert_eq!(
            to_extended_start_crd_session_result_code(ErrorCode::LocationAuthzPolicyCheckFailed),
            ExtendedStartCrdSessionResultCode::FailureLocationAuthzPolicyCheckFailed
        );
        assert_eq!(
            to_extended_start_crd_session_result_code(ErrorCode::OperationTimeout),
            ExtendedStartCrdSessionResultCode::FailureOperationTimeout
        );
    }

    #[test]
    fn platform_specific_error_codes_map_to_unknown() {
        for error in [
            ErrorCode::UnknownError,
            ErrorCode::ElevationError,
            ErrorCode::LoginScreenNotSupported,
            ErrorCode::SoftwareUpgraded,
            ErrorCode::LocalSessionRunning,
            ErrorCode::UncurtainedSession,
        ] {
            assert_eq!(
                to_extended_start_crd_session_result_code(error),
                ExtendedStartCrdSessionResultCode::FailureUnknownError,
                "{error:?}"
            );
        }
    }

    #[test]
    fn every_error_code_has_a_result_code() {
        for error in ALL_ERROR_CODES {
            let code = to_extended_start_crd_session_result_code(error);
            assert!((code as i32) <= MAX_VALUE as i32, "{error:?}");
        }
    }

    #[test]
    fn success_and_unknown_map_to_proto_codes() {
        assert_eq!(
            to_start_crd_session_result_code(ExtendedStartCrdSessionResultCode::Success),
            StartCrdSessionResultCode::START_CRD_SESSION_SUCCESS
        );
        assert_eq!(
            to_start_crd_session_result_code(
                ExtendedStartCrdSessionResultCode::FailureUnknownError
            ),
            StartCrdSessionResultCode::START_CRD_SESSION_RESULT_UNKNOWN
        );
    }

    #[test]
    fn named_failures_map_to_proto_codes() {
        assert_eq!(
            to_start_crd_session_result_code(
                ExtendedStartCrdSessionResultCode::FailureUnsupportedUserType
            ),
            StartCrdSessionResultCode::FAILURE_UNSUPPORTED_USER_TYPE
        );
        assert_eq!(
            to_start_crd_session_result_code(ExtendedStartCrdSessionResultCode::FailureNotIdle),
            StartCrdSessionResultCode::FAILURE_NOT_IDLE
        );
        assert_eq!(
            to_start_crd_session_result_code(
                ExtendedStartCrdSessionResultCode::FailureNoOauthToken
            ),
            StartCrdSessionResultCode::FAILURE_NO_OAUTH_TOKEN
        );
        assert_eq!(
            to_start_crd_session_result_code(
                ExtendedStartCrdSessionResultCode::FailureCrdHostError
            ),
            StartCrdSessionResultCode::FAILURE_CRD_HOST_ERROR
        );
        assert_eq!(
            to_start_crd_session_result_code(
                ExtendedStartCrdSessionResultCode::FailureUnmanagedEnvironment
            ),
            StartCrdSessionResultCode::FAILURE_UNMANAGED_ENVIRONMENT
        );
        assert_eq!(
            to_start_crd_session_result_code(
                ExtendedStartCrdSessionResultCode::FailureDisabledByPolicy
            ),
            StartCrdSessionResultCode::FAILURE_DISABLED_BY_POLICY
        );
    }

    #[test]
    fn other_failures_map_to_crd_host_error() {
        for code in [
            ExtendedStartCrdSessionResultCode::FailurePeerIsOffline,
            ExtendedStartCrdSessionResultCode::FailureSessionRejected,
            ExtendedStartCrdSessionResultCode::FailureAuthzPolicyCheckFailed,
            ExtendedStartCrdSessionResultCode::HostSessionDisconnected,
            ExtendedStartCrdSessionResultCode::FailureHostPolicyError,
            ExtendedStartCrdSessionResultCode::FailureHostInvalidDomainError,
            ExtendedStartCrdSessionResultCode::FailureOperationTimeout,
        ] {
            assert_eq!(
                to_start_crd_session_result_code(code),
                StartCrdSessionResultCode::FAILURE_CRD_HOST_ERROR,
                "{code:?}"
            );
        }
    }
}
