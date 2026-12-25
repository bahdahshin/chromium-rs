// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_access.h` and
//! `session_access.cc`.

use crate::session_key::SessionKey;

/// `SessionAccess::AccessType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccessType {
    /// `kCreation`.
    #[default]
    Creation = 0,
    /// `kUpdate`.
    Update = 1,
    /// `kTermination`.
    Termination = 2,
}

/// `net::device_bound_sessions::SessionAccess`: an access to a session, which
/// is reported to observers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionAccess {
    /// Type of access.
    pub access_type: AccessType,
    /// Key of accessed session.
    pub session_key: SessionKey,
    /// Cookies bound by this session. Only populated when `access_type` is
    /// `Termination`.
    pub cookies: Vec<String>,
}

impl SessionAccess {
    /// `SessionAccess(AccessType access, SessionKey key)`.
    pub fn new(access_type: AccessType, session_key: SessionKey) -> Self {
        Self {
            access_type,
            session_key,
            cookies: Vec::new(),
        }
    }

    /// `SessionAccess(AccessType access, SessionKey key, cookies)`.
    ///
    /// # Panics
    ///
    /// Panics if `access_type` is not `Termination`. The C++ `CHECK_EQ` does
    /// the same.
    pub fn with_cookies(
        access_type: AccessType,
        session_key: SessionKey,
        cookies: Vec<String>,
    ) -> Self {
        assert_eq!(access_type, AccessType::Termination);
        Self {
            access_type,
            session_key,
            cookies,
        }
    }
}
