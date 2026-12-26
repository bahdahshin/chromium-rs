// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/base/binding_key_registration_token_result.h` and `.cc`.

use components_prefs_s1::unexportable_key_id::UnexportableSigningKeyId;

/// The result of registering a binding key. It is move-only, as in C++.
#[derive(Debug)]
pub struct BindingKeyRegistrationTokenResult {
    pub binding_key_id: UnexportableSigningKeyId,
    pub wrapped_binding_key: Vec<u8>,
    pub registration_token: String,
}

impl BindingKeyRegistrationTokenResult {
    /// The constructor that takes the three values.
    pub fn new(
        binding_key_id: UnexportableSigningKeyId,
        wrapped_binding_key: Vec<u8>,
        registration_token: String,
    ) -> BindingKeyRegistrationTokenResult {
        BindingKeyRegistrationTokenResult {
            binding_key_id,
            wrapped_binding_key,
            registration_token,
        }
    }
}
