// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/bulk_leak_check_service_interface.{h,cc}`.
//!
//! The interface of the service that checks many saved credentials at once,
//! and the observer that is told about its progress.

use std::rc::Rc;

use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::IsLeaked;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s4::browser::leak_detection::bulk_leak_check::LeakCheckCredential;
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;

/// The state of a bulk check, as `BulkLeakCheckServiceInterface::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Running,
    Canceled,
    SignedOut,
    TokenRequestFailure,
    HashingFailure,
    NetworkError,
    ServiceError,
    QuotaLimit,
}

/// `BulkLeakCheckServiceInterface::Observer`. The methods that have no
/// default body in C++ are required here.
pub trait BulkLeakCheckServiceObserver {
    /// `OnStateChanged(state)`.
    fn on_state_changed(&self, state: State);

    /// `OnCredentialDone(credential, is_leaked)`.
    fn on_credential_done(&self, credential: &LeakCheckCredential, is_leaked: IsLeaked);

    /// `OnBulkCheckServiceShutDown()`. The C++ default does nothing.
    fn on_bulk_check_service_shut_down(&self) {}
}

/// `BulkLeakCheckServiceInterface`: the service that checks many saved
/// username and password pairs.
pub trait BulkLeakCheckServiceInterface: KeyedService {
    /// `CheckUsernamePasswordPairs(initiator, credentials)`.
    fn check_username_password_pairs(
        &mut self,
        initiator: LeakDetectionInitiator,
        credentials: Vec<LeakCheckCredential>,
    );

    /// `Cancel()`.
    fn cancel(&mut self);

    /// `GetPendingChecksCount()`.
    fn get_pending_checks_count(&self) -> usize;

    /// `GetState()`.
    fn get_state(&self) -> State;

    /// `AddObserver(obs)`.
    fn add_observer(&mut self, observer: Rc<dyn BulkLeakCheckServiceObserver>);

    /// `RemoveObserver(obs)`.
    fn remove_observer(&mut self, observer: &Rc<dyn BulkLeakCheckServiceObserver>);
}
