// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_consumer.h`
//! and `password_store_consumer.cc`.
//!
//! The consumer is held by the store as a `Weak` pointer, as the C++ code holds
//! a `base::WeakPtr`. The methods take `&self`, and an implementation keeps its
//! state in cells.

use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;

use super::password_store_interface::PasswordStoreInterface;
use super::stored_credential::StoredCredential;

/// `password_manager::PasswordStoreConsumer`.
pub trait PasswordStoreConsumer {
    /// Called when a `GetLogins()` request is finished, with the logins or with an
    /// error. `store` is the store that the request went to. The store is
    /// useful to tell the profile-scoped and the account-scoped stores apart.
    fn on_get_password_store_results_or_error_from(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    );

    /// Called when the `GetSiteStats()` request is finished. The default does
    /// nothing, as in C++.
    fn on_get_site_statistics(&self, _stats: Vec<InteractionsStats>) {}
}
