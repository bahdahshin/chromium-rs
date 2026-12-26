// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/bulk_leak_check_delegate_interface.h`.
//!
//! The class is an interface, compiled for systems other than Android. The
//! credential type is `LeakCheckCredential`, which has no crate yet, so the
//! trait takes it as an associated type.

use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};

/// `BulkLeakCheckDelegateInterface`: told about the results of a bulk leak
/// check.
pub trait BulkLeakCheckDelegateInterface {
    /// `LeakCheckCredential`: a credential that was checked.
    type Credential;

    /// `OnFinishedCredential(credential, is_leaked)`: called when `credential`
    /// was processed. `is_leaked` is true if it is leaked.
    fn on_finished_credential(&mut self, credential: Self::Credential, is_leaked: IsLeaked);

    /// `OnError(error)`: called when an error occurred on one of the
    /// credentials. The other credentials are still processed. The bulk leak
    /// check may be deleted from this call.
    fn on_error(&mut self, error: LeakDetectionError);
}
