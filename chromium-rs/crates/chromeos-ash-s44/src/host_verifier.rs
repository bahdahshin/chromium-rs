// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/host_verifier.{h,cc}`.
//!
//! The non-virtual part of the C++ class is [`HostVerifierBase`], which holds the
//! observers. The virtual part is the trait [`HostVerifier`], whose
//! `attempt_verification_now` is the non-virtual `AttemptVerificationNow`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `HostVerifier::Observer`.
pub trait HostVerifierObserver {
    /// Called when the current MultiDevice host has been verified.
    fn on_host_verified(&self);
}

/// `HostVerifier`: the verification flow of the MultiDevice host device.
pub trait HostVerifier {
    /// Returns the `HostVerifierBase` that holds the observers of this verifier.
    fn base(&self) -> &HostVerifierBase;

    /// Returns whether verification for the current MultiDevice host device has
    /// completed. If no MultiDevice host is set at all, false is returned.
    fn is_host_verified(&self) -> bool;

    /// `PerformAttemptVerificationNow()`: runs the verification flow. Successful
    /// completion of the flow is communicated through
    /// [`HostVerifierBase::notify_host_verified`].
    fn perform_attempt_verification_now(&self);

    /// `AttemptVerificationNow()`: attempts the verification flow.
    ///
    /// # Panics
    ///
    /// Panics when the current host has already been verified, as the C++
    /// `NOTREACHED` does.
    fn attempt_verification_now(&self) {
        assert!(
            !self.is_host_verified(),
            "HostVerifier::AttemptVerificationNow(): Attempted to start verification, \
             but the current host has already been verified."
        );
        self.perform_attempt_verification_now();
    }

    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn HostVerifierObserver>) {
        self.base().add_observer(observer);
    }

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn HostVerifierObserver>) {
        self.base().remove_observer(observer);
    }
}

/// The part of `HostVerifier` that the class itself holds: its observer list.
#[derive(Default)]
pub struct HostVerifierBase {
    observer_list: ObserverList<dyn HostVerifierObserver>,
}

impl HostVerifierBase {
    /// `HostVerifier()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn HostVerifierObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn HostVerifierObserver>) {
        self.observer_list.remove(observer);
    }

    /// `NotifyHostVerified()`: calls `on_host_verified` on every observer.
    pub fn notify_host_verified(&self) {
        self.observer_list
            .notify(|observer| observer.on_host_verified());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct FakeVerifier {
        base: HostVerifierBase,
        verified: Cell<bool>,
        attempts: Cell<u32>,
    }

    impl HostVerifier for FakeVerifier {
        fn base(&self) -> &HostVerifierBase {
            &self.base
        }

        fn is_host_verified(&self) -> bool {
            self.verified.get()
        }

        fn perform_attempt_verification_now(&self) {
            self.attempts.set(self.attempts.get() + 1);
            self.verified.set(true);
            self.base.notify_host_verified();
        }
    }

    struct CountingObserver {
        count: Cell<u32>,
    }

    impl HostVerifierObserver for CountingObserver {
        fn on_host_verified(&self) {
            self.count.set(self.count.get() + 1);
        }
    }

    fn new_verifier() -> FakeVerifier {
        FakeVerifier {
            base: HostVerifierBase::new(),
            verified: Cell::new(false),
            attempts: Cell::new(0),
        }
    }

    #[test]
    fn attempt_verification_notifies_observers() {
        let verifier = new_verifier();
        let observer = Rc::new(CountingObserver {
            count: Cell::new(0),
        });
        let observer_dyn: Rc<dyn HostVerifierObserver> = observer.clone();
        verifier.add_observer(&observer_dyn);
        verifier.attempt_verification_now();
        assert_eq!(verifier.attempts.get(), 1);
        assert_eq!(observer.count.get(), 1);
        assert!(verifier.is_host_verified());
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let verifier = new_verifier();
        let observer = Rc::new(CountingObserver {
            count: Cell::new(0),
        });
        let observer_dyn: Rc<dyn HostVerifierObserver> = observer.clone();
        verifier.add_observer(&observer_dyn);
        verifier.remove_observer(&observer_dyn);
        verifier.attempt_verification_now();
        assert_eq!(observer.count.get(), 0);
    }

    #[test]
    #[should_panic(expected = "already been verified")]
    fn attempt_after_verification_panics() {
        let verifier = new_verifier();
        verifier.verified.set(true);
        verifier.attempt_verification_now();
    }
}
