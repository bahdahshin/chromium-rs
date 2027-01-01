// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_enrollment_manager.{h,cc}`.
//!
//! `CryptAuthEnrollmentManager` is an interface. Its observers are kept in a
//! [`ObserverList`], which holds them weakly, as the C++ `ObserverList` does.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::InvocationReason;

/// `CryptAuthEnrollmentManager::Observer`. The methods do nothing by default.
pub trait EnrollmentManagerObserver {
    /// `OnEnrollmentStarted()`.
    fn on_enrollment_started(&self) {}

    /// `OnEnrollmentFinished()`.
    fn on_enrollment_finished(&self, _success: bool) {}
}

/// The observers of an enrollment manager.
#[derive(Default)]
pub struct EnrollmentManagerObservers {
    observers: ObserverList<dyn EnrollmentManagerObserver>,
}

impl EnrollmentManagerObservers {
    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn EnrollmentManagerObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn EnrollmentManagerObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyEnrollmentStarted()`.
    pub fn notify_enrollment_started(&self) {
        self.observers
            .notify(|observer| observer.on_enrollment_started());
    }

    /// `NotifyEnrollmentFinished()`.
    pub fn notify_enrollment_finished(&self, success: bool) {
        self.observers
            .notify(|observer| observer.on_enrollment_finished(success));
    }
}

/// `CryptAuthEnrollmentManager`.
pub trait CryptAuthEnrollmentManager {
    /// The observers that the implementation keeps.
    fn observers(&self) -> &EnrollmentManagerObservers;

    /// `AddObserver()`.
    fn add_observer(&self, observer: &Rc<dyn EnrollmentManagerObserver>) {
        self.observers().add_observer(observer);
    }

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn EnrollmentManagerObserver>) {
        self.observers().remove_observer(observer);
    }

    /// `Start()`.
    fn start(&mut self);

    /// `ForceEnrollmentNow()`.
    fn force_enrollment_now(
        &mut self,
        invocation_reason: InvocationReason,
        session_id: Option<String>,
    );

    /// `IsEnrollmentValid()`.
    fn is_enrollment_valid(&self) -> bool;

    /// `GetLastEnrollmentTime()`.
    fn get_last_enrollment_time(&self) -> Time;

    /// `GetTimeToNextAttempt()`.
    fn get_time_to_next_attempt(&self) -> TimeDelta;

    /// `IsEnrollmentInProgress()`.
    fn is_enrollment_in_progress(&self) -> bool;

    /// `IsRecoveringFromFailure()`.
    fn is_recovering_from_failure(&self) -> bool;

    /// `GetUserPublicKey()`. The key is bytes.
    fn get_user_public_key(&self) -> Vec<u8>;

    /// `GetUserPrivateKey()`. The key is bytes.
    fn get_user_private_key(&self) -> Vec<u8>;
}
