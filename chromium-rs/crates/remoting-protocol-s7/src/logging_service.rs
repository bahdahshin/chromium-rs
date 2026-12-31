// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/proto/logging_service.{h,cc}`.

use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::session_policies::SessionPolicies;

/// The request of the session-disconnected report, without the protocol
/// buffer. The C++ copy and destructor are the defaults, so Rust needs no
/// code for them.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportSessionDisconnectedRequestStruct {
    pub session_authz_id: String,
    pub session_authz_reauth_token: String,
    pub host_token: String,
    pub error_code: ErrorCode,
    pub effective_session_policies: Option<SessionPolicies>,
}

impl ReportSessionDisconnectedRequestStruct {
    /// The C++ default constructor. The C++ leaves `error_code` without a
    /// value; here it is `ErrorCode::Ok`.
    pub fn new() -> Self {
        Self {
            session_authz_id: String::new(),
            session_authz_reauth_token: String::new(),
            host_token: String::new(),
            error_code: ErrorCode::Ok,
            effective_session_policies: None,
        }
    }
}

impl Default for ReportSessionDisconnectedRequestStruct {
    fn default() -> Self {
        Self::new()
    }
}
