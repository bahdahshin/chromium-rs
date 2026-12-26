// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/it2me/it2me_constants.{h,cc}`.
//!
//! The C++ names are `k` followed by the name in CamelCase. Each constant here
//! is the same name in SCREAMING_SNAKE_CASE, and its value is the C++ value.

pub use crate::native_messaging::native_messaging_constants::*;

/// `It2MeHostState`. The website client has the same values, so keep them in
/// step with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum It2MeHostState {
    Disconnected,
    Starting,
    RequestedAccessCode,
    ReceivedAccessCode,
    Connecting,
    Connected,
    Error,
    InvalidDomainError,
}

/// Indicates that an OAuth access token can be provided to the host, which
/// uses it for service requests (ICE config, signaling, host registration).
pub const FEATURE_ACCESS_TOKEN_AUTH: &str = "accessTokenAuth";

/// Indicates that the host supports setting an authorized helper.
pub const FEATURE_AUTHORIZED_HELPER: &str = "authorizedHelper";

/// Sent from the client to the host to begin the connection process.
pub const CONNECT_MESSAGE: &str = "connect";
/// Connect message parameter.
pub const USER_NAME: &str = "userName";
/// Connect message parameter.
pub const AUTH_SERVICE_WITH_TOKEN: &str = "authServiceWithToken";
/// Connect message parameter.
pub const ACCESS_TOKEN: &str = "accessToken";
/// Connect message parameter.
pub const SIGNALING_ACCESS_TOKEN: &str = "signalingAccessToken";
/// Connect message parameter.
pub const API_ACCESS_TOKEN: &str = "apiAccessToken";
/// Connect message parameter.
pub const LOCAL_JID: &str = "localJid";
/// Connect message parameter.
pub const IS_ENTERPRISE_ADMIN_USER: &str = "isEnterpriseAdminUser";
/// Connect message parameter.
pub const USE_ELEVATED_HOST: &str = "useElevatedHost";
/// Connect message parameter.
pub const AUTHORIZED_HELPER: &str = "authorizedHelper";
/// Connect message parameter.
pub const IS_CORP_USER: &str = "isCorpUser";
/// Response sent back to the client after the Connect message has been handled.
pub const CONNECT_RESPONSE: &str = "connectResponse";

/// Message sent from the host to the client when the connection state changes.
/// No response from the client is returned for this message.
pub const HOST_STATE_CHANGED_MESSAGE: &str = "hostStateChanged";
/// HostStateChanged message parameter.
pub const STATE: &str = "state";
/// Host state values for the `STATE` field of the HostStateChanged message.
pub const HOST_STATE_ERROR: &str = "ERROR";
/// Host state value (`kHostStateStarting`).
pub const HOST_STATE_STARTING: &str = "STARTING";
/// Host state value (`kHostStateRequestedAccessCode`).
pub const HOST_STATE_REQUESTED_ACCESS_CODE: &str = "REQUESTED_ACCESS_CODE";
/// Host state value (`kHostStateDomainError`).
pub const HOST_STATE_DOMAIN_ERROR: &str = "INVALID_DOMAIN_ERROR";
/// Host state value (`kHostStateReceivedAccessCode`).
pub const HOST_STATE_RECEIVED_ACCESS_CODE: &str = "RECEIVED_ACCESS_CODE";
/// Host state value (`kHostStateDisconnected`).
pub const HOST_STATE_DISCONNECTED: &str = "DISCONNECTED";
/// Host state value (`kHostStateConnecting`).
pub const HOST_STATE_CONNECTING: &str = "CONNECTING";
/// Host state value (`kHostStateConnected`).
pub const HOST_STATE_CONNECTED: &str = "CONNECTED";
/// Included in the message sent for the ReceivedAccessCode state.
pub const ACCESS_CODE: &str = "accessCode";
/// Included in the message sent for the ReceivedAccessCode state.
pub const ACCESS_CODE_LIFETIME: &str = "accessCodeLifetime";
/// Included in the message sent for the Connected state.
pub const CLIENT: &str = "client";
/// Included in the message sent for the Disconnected state.
pub const DISCONNECT_REASON: &str = "disconnectReason";

/// Sent from the client to the host to disconnect the current connection.
pub const DISCONNECT_MESSAGE: &str = "disconnect";
/// Response sent to the client after the Disconnect message has been handled.
pub const DISCONNECT_RESPONSE: &str = "disconnectResponse";

/// Generic message sent from the host to the client when an error occurs.
pub const ERROR_MESSAGE: &str = "error";
/// Parameter of the generic error message.
pub const ERROR_MESSAGE_CODE: &str = "errorCode";

/// Sent from the host when there is a change in the NAT traversal policies.
pub const NAT_POLICY_CHANGED_MESSAGE: &str = "natPolicyChanged";
/// Parameter of the NAT policy message.
pub const NAT_POLICY_CHANGED_MESSAGE_NAT_ENABLED: &str = "natTraversalEnabled";
/// Parameter of the NAT policy message.
pub const NAT_POLICY_CHANGED_MESSAGE_RELAY_ENABLED: &str = "relayConnectionsAllowed";

/// Sent from the host when there is a problem reading the local policy.
pub const POLICY_ERROR_MESSAGE: &str = "policyError";

/// Sent from the website to notify that the OAuth access tokens have changed.
pub const UPDATE_ACCESS_TOKENS_MESSAGE: &str = "updateAccessTokens";

/// Key used for storing and retrieving the session parameters of reconnectable
/// sessions.
pub const SESSION_PARAMS_DICT: &str = "sessionParamsDict";
/// Key used for the enterprise parameters.
pub const ENTERPRISE_PARAMS_DICT: &str = "enterpriseParamsDict";
/// Key used for the reconnect parameters.
pub const RECONNECT_PARAMS_DICT: &str = "reconnectParamsDict";
/// Key used for the reconnect support ID.
pub const RECONNECT_SUPPORT_ID: &str = "reconnectSupportId";
/// Key used for the reconnect host secret.
pub const RECONNECT_HOST_SECRET: &str = "reconnectHostSecret";
/// Key used for the reconnect private key.
pub const RECONNECT_PRIVATE_KEY: &str = "reconnectPrivateKey";
/// Key used for the reconnect FTL device ID.
pub const RECONNECT_FTL_DEVICE_ID: &str = "reconnectFtlDeviceId";
/// Key used for the reconnect client FTL address.
pub const RECONNECT_CLIENT_FTL_ADDRESS: &str = "reconnectClientFtlAddress";
