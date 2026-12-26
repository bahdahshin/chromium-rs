// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/token_binding_info.h` and `.cc`.

/// The binding key of a token and whether it is an mTLS binding.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenBindingInfo {
    pub wrapped_binding_key: Vec<u8>,
    pub mtls_token_binding: bool,
}

impl TokenBindingInfo {
    /// The explicit constructor that takes the two values.
    pub fn new(wrapped_binding_key: Vec<u8>, mtls_token_binding: bool) -> TokenBindingInfo {
        TokenBindingInfo {
            wrapped_binding_key,
            mtls_token_binding,
        }
    }
}
