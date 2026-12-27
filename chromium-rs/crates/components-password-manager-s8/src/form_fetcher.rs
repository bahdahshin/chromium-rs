// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/form_fetcher.h`.
//!
//! `FormFetcher` is an interface: all its methods are pure virtual in C++. The
//! implementation (`FormFetcherImpl`) is in another slice, so this module has
//! the trait, the `State` and `MatchedFormType` values, and the `Consumer`.

use chromium_base::observers::Subscription;
use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use std::rc::Rc;

/// `PasswordFormMetricsRecorder::MatchedFormType`. The C++ class is in no crate
/// of the tree, so the values are named here. `kGrouped = 4` is deprecated and
/// has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchedFormType {
    ExactMatch = 0,
    PublicSuffixMatch = 1,
    AffiliatedApp = 2,
    AffiliatedWebsites = 3,
    GroupedApp = 5,
    GroupedWebsites = 6,
}

/// `FormFetcher::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Waiting for a response from a PasswordStore.
    Waiting,
    /// No response is pending.
    NotWaiting,
}

/// `FormFetcher::Consumer`. `OnFetchCompleted` is called every time the state
/// changes from `Waiting` to `NotWaiting`.
pub trait Consumer {
    fn on_fetch_completed(&self);
}

/// `password_manager::FormFetcher`.
pub trait FormFetcher {
    /// Adds `consumer`. If the current state is `NotWaiting`, the consumer is
    /// notified via `on_fetch_completed()` asynchronously.
    fn add_consumer(&mut self, consumer: Rc<dyn Consumer>);

    /// Stops `consumer` from receiving updates from `self`.
    fn remove_consumer(&mut self, consumer: &Rc<dyn Consumer>);

    /// Fetches stored matching logins, and the statistics on platforms with the
    /// password bubble.
    fn fetch(&mut self);

    /// The current state of the fetcher.
    fn get_state(&self) -> State;

    /// Statistics for recent password bubble usage.
    fn get_interactions_stats(&self) -> &[InteractionsStats];

    /// All `StoredCredential` entries that have insecure features.
    fn get_insecure_credentials(&self) -> &[StoredCredential];

    /// Non-federated matches obtained from the backend.
    fn get_non_federated_matches(&self) -> &[StoredCredential];

    /// Federated matches obtained from the backend.
    fn get_federated_matches(&self) -> &[StoredCredential];

    /// Whether there are blocklisted matches in the backend. Valid only if
    /// `get_state()` returns `NotWaiting`.
    fn is_blocklisted(&self) -> bool;

    /// Whether moving the credentials with `username` from the local store to the
    /// account store for the user with `destination` is blocked.
    fn is_moving_blocked(&self, destination: &GaiaIdHash, username: &[u16]) -> bool;

    /// Non-federated matches obtained from the backend that have the same scheme
    /// as this form.
    fn get_all_relevant_matches(&self) -> &[StoredCredential];

    /// Nonblocklisted matches obtained from the backend.
    fn get_best_matches(&self) -> &[StoredCredential];

    /// The preferred entry in the list returned by `get_best_matches()`.
    fn get_preferred_match(&self) -> Option<&StoredCredential>;

    /// The form type of the preferred match, or of the potential grouped
    /// credential when grouped credentials are available. `None` if no
    /// credentials were available.
    fn get_preferred_or_potential_matched_form_type(&self) -> Option<MatchedFormType>;

    /// A copy of `self` with the same credentials, without calling `fetch()`.
    fn clone_fetcher(&mut self) -> Box<dyn FormFetcher>;

    /// The error that occurred while retrieving logins from the profile store.
    fn get_profile_store_backend_error(&self) -> Option<PasswordStoreBackendError>;

    /// The error that occurred while retrieving logins from the account store.
    fn get_account_store_backend_error(&self) -> Option<PasswordStoreBackendError>;

    /// Registers `callback` to run synchronously during this fetcher's
    /// destruction, unless the returned subscription is dropped first.
    fn register_destruction_callback(&mut self, callback: Box<dyn FnOnce()>) -> Subscription;
}
