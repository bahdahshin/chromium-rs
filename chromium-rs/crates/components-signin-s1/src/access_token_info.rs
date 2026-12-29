// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/access_token_info.h`.

use chromium_base::time::Time;

/// An OAuth access token with its expiry and the optional ID token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessTokenInfo {
    pub token: String,
    pub expiration_time: Time,
    pub id_token: String,
}

impl AccessTokenInfo {
    /// The constructor that takes the three values.
    pub fn new(token: String, expiration_time: Time, id_token: String) -> AccessTokenInfo {
        AccessTokenInfo {
            token,
            expiration_time,
            id_token,
        }
    }
}
