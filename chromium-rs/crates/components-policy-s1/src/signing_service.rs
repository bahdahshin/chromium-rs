// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Signing of data with the policy signing key.
//!
//! Ports `components/policy/core/common/cloud/signing_service.h`.

use chromium_proto::components::policy::proto::device_management_backend::SignedData;

/// Data signing interface.
pub trait SigningService {
    /// Signs `data` and runs `callback` with the signed data. `success` is false
    /// if the signing failed.
    fn sign_data(&self, data: &[u8], callback: Box<dyn FnOnce(bool, SignedData)>);
}
