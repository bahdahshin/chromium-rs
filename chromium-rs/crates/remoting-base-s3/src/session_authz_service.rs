// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/proto/session_authz_service.h` and `.cc`.
//!
//! These are the plain request and response structs of the session
//! authorization service. The C++ constructors and destructors are the
//! `Default` and `Drop` of Rust, so they have no functions here. The C++
//! `operator==` functions are `PartialEq` derives.

use chromium_base::time::TimeDelta;
use remoting_base_s1::session_policies::SessionPolicies;

/// Request for a new host token. Its fields are the protocol's `support_id`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GenerateHostTokenRequestStruct {
    pub support_id: String,
}

/// Response to a request for a new host token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GenerateHostTokenResponseStruct {
    pub host_token: String,
    pub session_id: String,
}

/// Request to verify a session token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifySessionTokenRequestStruct {
    pub session_token: String,
    pub support_id: String,
}

/// Response to a request to verify a session token.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VerifySessionTokenResponseStruct {
    pub session_id: String,
    pub shared_secret: String,
    pub session_reauth_token: String,
    pub session_reauth_token_lifetime: TimeDelta,
    pub session_policies: Option<SessionPolicies>,
}

/// Request to reauthorize a host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReauthorizeHostRequestStruct {
    pub session_reauth_token: String,
    pub session_id: String,
    pub support_id: String,
}

/// Response to a request to reauthorize a host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReauthorizeHostResponseStruct {
    pub session_reauth_token: String,
    pub session_reauth_token_lifetime: TimeDelta,
}
