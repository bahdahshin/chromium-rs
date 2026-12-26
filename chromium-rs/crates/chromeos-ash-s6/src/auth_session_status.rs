// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/auth_session_status.h`.

use std::collections::BTreeSet;

/// `ash::AuthSessionLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthSessionLevel {
    /// The session is still valid, but it may not be authenticated.
    SessionIsValid,
    /// The session is authenticated by a service other than cryptohome. No
    /// cryptohome operations can be performed.
    AuthenticatedOther,
    /// Lightweight authentication in cryptohome. Not all operations are
    /// authorized with this level.
    CryptohomeLightweight,
    /// Strong authentication in cryptohome. All cryptohome operations are
    /// available with this level.
    CryptohomeStrong,
}

/// `ash::AuthSessionStatus`: a `base::EnumSet` of levels, as an ordered set.
pub type AuthSessionStatus = BTreeSet<AuthSessionLevel>;
