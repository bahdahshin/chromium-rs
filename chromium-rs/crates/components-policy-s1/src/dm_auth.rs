// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Authentication for requests to the device management service.
//!
//! Ports `components/policy/core/common/cloud/dm_auth.h` and `.cc`.

/// The kind of token used for authentication. The values are set explicitly to
/// make them easy to identify in the logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DMAuthTokenType {
    #[default]
    NoAuth = 0,
    // The obsolete kGaia = 1 is skipped.
    Dm = 2,
    Enrollment = 3,
    Oauth = 4,
    Oidc = 5,
}

/// Encapsulates the different authentication methods used to interact with the
/// device management service:
/// - an OAuth token, passed as part of the URL;
/// - an enrollment token, provided by the installation configuration, passed in
///   the `GoogleEnrollmentToken` authorization header;
/// - a DM token, created during the register request, passed in the
///   `GoogleDMToken` authorization header.
///
/// Some requests need no authentication, or embed it in the payload.
///
/// The C++ copy constructor is deleted and `Clone()` is explicit. Here the type
/// is not `Clone`, and `clone_auth()` makes the copy explicit in the same way.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DMAuth {
    token: String,
    token_type: DMAuthTokenType,
}

impl DMAuth {
    pub fn from_dm_token(dm_token: &str) -> Self {
        Self::new(dm_token, DMAuthTokenType::Dm)
    }

    pub fn from_oauth_token(oauth_token: &str) -> Self {
        Self::new(oauth_token, DMAuthTokenType::Oauth)
    }

    pub fn from_enrollment_token(enrollment_token: &str) -> Self {
        Self::new(enrollment_token, DMAuthTokenType::Enrollment)
    }

    pub fn from_oidc_response(oidc_id_token: &str) -> Self {
        Self::new(oidc_id_token, DMAuthTokenType::Oidc)
    }

    pub fn no_auth() -> Self {
        Self::default()
    }

    fn new(token: &str, token_type: DMAuthTokenType) -> Self {
        Self {
            token: token.to_owned(),
            token_type,
        }
    }

    /// Creates a copy of this authentication.
    pub fn clone_auth(&self) -> Self {
        Self::new(&self.token, self.token_type)
    }

    /// Returns true if no authentication is provided.
    pub fn empty(&self) -> bool {
        self.token_type == DMAuthTokenType::NoAuth
    }

    /// The DM token. Only valid if `has_dm_token()`.
    pub fn dm_token(&self) -> &str {
        debug_assert_eq!(DMAuthTokenType::Dm, self.token_type);
        &self.token
    }

    pub fn has_dm_token(&self) -> bool {
        self.token_type == DMAuthTokenType::Dm
    }

    /// The enrollment token. Only valid if `has_enrollment_token()`.
    pub fn enrollment_token(&self) -> &str {
        debug_assert_eq!(DMAuthTokenType::Enrollment, self.token_type);
        &self.token
    }

    pub fn has_enrollment_token(&self) -> bool {
        self.token_type == DMAuthTokenType::Enrollment
    }

    /// The OAuth token. Only valid if `has_oauth_token()`.
    pub fn oauth_token(&self) -> &str {
        debug_assert!(self.token_type == DMAuthTokenType::Oauth);
        &self.token
    }

    pub fn has_oauth_token(&self) -> bool {
        self.token_type == DMAuthTokenType::Oauth
    }

    /// The OIDC ID token. Only valid if `has_oidc_id_token()`.
    pub fn oidc_id_token(&self) -> &str {
        debug_assert_eq!(DMAuthTokenType::Oidc, self.token_type);
        &self.token
    }

    pub fn has_oidc_id_token(&self) -> bool {
        self.token_type == DMAuthTokenType::Oidc
    }

    pub fn token_type(&self) -> DMAuthTokenType {
        self.token_type
    }
}
