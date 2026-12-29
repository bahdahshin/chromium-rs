// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/credentials_type.h`.

/// The kind of credentials that an authenticator uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CredentialsType {
    /// The credentials type is unknown. This is usually reported by a wrapper
    /// (e.g. negotiating) authenticator when the underlying authenticator is not
    /// determined yet.
    #[default]
    Unknown,
    /// Key exchange based on a shared secret, e.g. a PIN or an IT2ME access code.
    SharedSecret,
    /// Key exchange based on a shared pairing secret.
    Paired,
    /// Authentication using the third-party authentication server, which
    /// generates a shared secret for key exchange.
    ThirdParty,
    /// Authentication using the Cloud SessionAuthz service, which generates a
    /// shared secret for key exchange.
    CloudSessionAuthz,
    /// Authentication using the corp-internal SessionAuthz service, which
    /// generates a shared secret for key exchange.
    CorpSessionAuthz,
}
