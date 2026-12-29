// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/auth.h` and `net/base/auth.cc`.

use url_s3::scheme_host_port::SchemeHostPort;

/// A challenge from a server or a proxy that asks for credentials.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthChallengeInfo {
    /// Whether this came from a proxy. A server challenge is `false`.
    pub is_proxy: bool,
    /// The service issuing the challenge.
    pub challenger: SchemeHostPort,
    /// The authentication scheme, such as "basic" or "digest". ASCII.
    pub scheme: String,
    /// The realm of the challenge. May be empty. UTF-8.
    pub realm: String,
    /// The authentication challenge.
    pub challenge: String,
    /// The path on which authentication was requested.
    pub path: String,
}

impl AuthChallengeInfo {
    /// Returns true if this challenge is equal to `other` except for `path`.
    /// The same credentials can then be provided for two requests.
    pub fn matches_except_path(&self, other: &AuthChallengeInfo) -> bool {
        self.is_proxy == other.is_proxy
            && self.challenger == other.challenger
            && self.scheme == other.scheme
            && self.realm == other.realm
            && self.challenge == other.challenge
    }
}

/// A username and password. Both are UTF-16, as in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthCredentials {
    username: Vec<u16>,
    password: Vec<u16>,
}

impl AuthCredentials {
    /// Creates empty credentials.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates credentials from a username and a password.
    pub fn from_parts(username: &[u16], password: &[u16]) -> Self {
        Self {
            username: username.to_vec(),
            password: password.to_vec(),
        }
    }

    /// Sets the username and the password.
    pub fn set(&mut self, username: &[u16], password: &[u16]) {
        self.username = username.to_vec();
        self.password = password.to_vec();
    }

    /// Whether `self` is equivalent to `other`.
    pub fn equals(&self, other: &AuthCredentials) -> bool {
        self.username == other.username && self.password == other.password
    }

    /// Whether all credentials are empty.
    pub fn is_empty(&self) -> bool {
        self.username.is_empty() && self.password.is_empty()
    }

    /// The username, possibly empty.
    pub fn username(&self) -> &[u16] {
        &self.username
    }

    /// The password, possibly empty.
    pub fn password(&self) -> &[u16] {
        &self.password
    }
}

/// The state of an authentication attempt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AuthState {
    /// No authentication is needed.
    #[default]
    DontNeedAuth,
    /// Authentication is needed.
    NeedAuth,
    /// Credentials are available.
    HaveAuth,
    /// Authentication was cancelled.
    Canceled,
}
