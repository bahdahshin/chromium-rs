// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/token_data_wrapper.h`.

use chromium_base::time::Time;

/// `ash::babelorca::TokenDataWrapper`: a token and when it expires.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TokenDataWrapper {
    /// `token`.
    pub token: String,
    /// `expiration_time`.
    pub expiration_time: Time,
}

impl TokenDataWrapper {
    /// The constructor with the two parameters.
    pub fn new(token: String, expiration_time: Time) -> Self {
        Self {
            token,
            expiration_time,
        }
    }
}
