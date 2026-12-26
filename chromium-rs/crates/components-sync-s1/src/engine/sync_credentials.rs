// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_credentials.h`.

use components_signin_s1::access_token_info::AccessTokenInfo;

/// The credentials that the engine uses to talk to the server.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncCredentials {
    /// The OAuth2 access token info.
    pub access_token_info: AccessTokenInfo,
}
