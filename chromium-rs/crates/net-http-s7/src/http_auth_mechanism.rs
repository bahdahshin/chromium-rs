// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_mechanism.h` and `net/http/http_auth_mechanism.cc`.
//!
//! [`HttpAuthMechanism`] is the interface of the Negotiate mechanisms. The
//! mechanisms are not ported here, so the caller implements the trait.

use std::sync::Arc;

use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::auth::AuthCredentials;
use net_extras_s1::net_log_with_source::NetLogWithSource;

use crate::http_auth::auth::{AuthorizationResult, DelegationType};
use crate::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use crate::http_auth_preferences::HttpAuthPreferences;

/// `HttpAuthMechanism::TargetPrincipalError`: why there is no target principal
/// host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetPrincipalError {
    /// `kNotReported`: the mechanism does not report a Kerberos-style principal.
    NotReported,
    /// `kQueryFailed`: querying the principal of an established context failed,
    /// or returned an empty name.
    QueryFailed,
    /// `kNonHttpServicePrincipal`: the principal is not an `HTTP` or `host`
    /// service principal.
    NonHttpServicePrincipal,
    /// `kUnparsableHost`: the principal cannot be parsed unambiguously, or its
    /// host part is not canonical.
    UnparsableHost,
}

/// `HttpAuthMechanism`: an authentication mechanism of the Negotiate scheme.
pub trait HttpAuthMechanism {
    /// `Init`.
    fn init(&mut self, net_log: &NetLogWithSource<'_>) -> bool;

    /// `NeedsIdentity`: true if the identity of the user from Chrome is needed.
    fn needs_identity(&self) -> bool;

    /// `AllowsExplicitCredentials`: true if credentials in the URL, or from a
    /// prompt, can be used.
    fn allows_explicit_credentials(&self) -> bool;

    /// `ParseChallenge`: parses a received Negotiate challenge.
    fn parse_challenge(&mut self, tok: &mut HttpAuthChallengeTokenizer<'_>) -> AuthorizationResult;

    /// `GenerateAuthToken`. Returns a net error code. The token is written to
    /// `auth_token`. `spn` is the service principal name, and `channel_bindings`
    /// is binary data. `credentials` is `None` for the default credentials. When
    /// the result is `ERR_IO_PENDING`, `callback` gets the real result, unless
    /// the mechanism is dropped first.
    #[allow(clippy::too_many_arguments)]
    fn generate_auth_token(
        &mut self,
        credentials: Option<&AuthCredentials>,
        spn: &str,
        channel_bindings: &[u8],
        auth_token: &mut String,
        net_log: &NetLogWithSource<'_>,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `SetDelegation`: the Kerberos delegation type of the ticket.
    fn set_delegation(&mut self, delegation_type: DelegationType);

    /// `GetTargetPrincipalHost`: the canonical host of the principal that the
    /// security context was established with, or why there is none. The
    /// default is `kNotReported`.
    fn get_target_principal_host(&self) -> Result<String, TargetPrincipalError> {
        Err(TargetPrincipalError::NotReported)
    }

    /// `ResetSecurityContext`: discards the security context, so that the next
    /// `generate_auth_token` starts a new handshake. The default is `false`,
    /// which means not supported.
    fn reset_security_context(&mut self) -> bool {
        false
    }
}

/// `HttpAuthMechanismFactory`: makes a mechanism from the preferences. The C++
/// preferences pointer may be null, so the argument is an `Option`.
pub type HttpAuthMechanismFactory =
    Arc<dyn Fn(Option<&HttpAuthPreferences>) -> Box<dyn HttpAuthMechanism> + Send + Sync>;
