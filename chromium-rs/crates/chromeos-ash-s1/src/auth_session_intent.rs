// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/auth_session_intent.h`.

use std::collections::BTreeSet;

/// `ash::AuthSessionIntent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthSessionIntent {
    /// Intent to decrypt the user's data protection keys. Authorizing for this
    /// intent allows to access user data (e.g., for login), change the user's
    /// authentication configuration (adding/removing/updating means of
    /// authentication for the future).
    Decrypt,
    /// Intent to simply check whether the authentication succeeds. Authorizing for
    /// this intent doesn't allow any privileged operation. It's suitable in
    /// scenarios that only require a boolean result: can the user authenticate or
    /// not.
    VerifyOnly,
    /// Specific for the WebAuthN use case. Additionally to `VerifyOnly`,
    /// instructs Cryptohome that is should release the WebAuthN secret.
    WebAuthn,
}

/// `ash::AuthSessionIntents`, a set of intents. The C++ `base::EnumSet` is a
/// `BTreeSet` here.
pub type AuthSessionIntents = BTreeSet<AuthSessionIntent>;
