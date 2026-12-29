// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/special_storage_policy.h` and `.cc`.
//!
//! The C++ class is reference counted and thread safe, with a sequence checker
//! that is left out. Here the policy is a trait, and the observers are held
//! through `Weak` references, because the C++ policy does not own them.
//!
//! The observers are called in the order they were added, as with the `ALL`
//! policy of `base::ObserverList`. An observer that is removed during a
//! notification is not called. An observer that is added during one is called
//! in that round.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `StoragePolicy`: the type of the policy values.
pub type StoragePolicy = i32;

/// `STORAGE_PROTECTED`: the origin's storage is not subject to removal by the
/// browsing data remover.
pub const STORAGE_PROTECTED: i32 = 1 << 0;

/// `STORAGE_UNLIMITED`: the origin's storage is not subject to quota or storage
/// pressure eviction.
pub const STORAGE_UNLIMITED: i32 = 1 << 1;

/// `SpecialStoragePolicy::Observer`. Each method has an empty default, as the
/// C++ virtual methods do.
pub trait SpecialStoragePolicyObserver {
    /// `OnGranted`: one or more features in `change_flags` were granted for the
    /// origin's storage.
    fn on_granted(&self, _origin: &Origin, _change_flags: i32) {}

    /// `OnRevoked`: one or more features in `change_flags` were revoked for the
    /// origin's storage.
    fn on_revoked(&self, _origin: &Origin, _change_flags: i32) {}

    /// `OnCleared`: all features were revoked for all origins.
    fn on_cleared(&self) {}

    /// `OnPolicyChanged`: the policy changed in a way that may change the answers
    /// of the `Is` and `Has` methods.
    fn on_policy_changed(&self) {}
}

/// The observers of a policy. The policy does not own them.
#[derive(Default)]
pub struct SpecialStoragePolicyObservers {
    observers: RefCell<Vec<Weak<dyn SpecialStoragePolicyObserver>>>,
}

impl SpecialStoragePolicyObservers {
    /// Whether `observer` is in the list.
    fn contains(&self, observer: &Rc<dyn SpecialStoragePolicyObserver>) -> bool {
        self.observers.borrow().iter().any(|weak| {
            weak.upgrade()
                .is_some_and(|live| Rc::ptr_eq(&live, observer))
        })
    }

    /// Calls `notify` on each observer, in the order they were added, as
    /// `base::ObserverList` does with its `ALL` policy:
    ///
    /// - An observer that is removed before its turn is not called.
    /// - An observer that is added during the notification is called too.
    /// - Each observer is called once.
    ///
    /// No borrow of the list is held while `notify` runs, so the callbacks may add
    /// or remove observers.
    fn notify_each(&self, notify: impl Fn(&dyn SpecialStoragePolicyObserver)) {
        // Weak references keep the addresses of the observers that were called, so
        // that a new observer cannot take the address of an old one.
        let mut notified: Vec<Weak<dyn SpecialStoragePolicyObserver>> = Vec::new();
        loop {
            let next = self
                .observers
                .borrow()
                .iter()
                .filter(|weak| !notified.iter().any(|done| Weak::ptr_eq(done, weak)))
                .find_map(Weak::upgrade);
            let Some(observer) = next else {
                break;
            };
            notify(observer.as_ref());
            notified.push(Rc::downgrade(&observer));
        }
    }
}

/// `storage::SpecialStoragePolicy`: says which origins have special storage.
pub trait SpecialStoragePolicy {
    /// The observer list of this policy.
    fn observers(&self) -> &SpecialStoragePolicyObservers;

    /// `IsStorageProtected`: protected storage is not subject to removal by the
    /// browsing data remover.
    fn is_storage_protected(&self, origin: &GURL) -> bool;

    /// `IsStorageUnlimited`: unlimited storage is not subject to quota or storage
    /// pressure eviction.
    fn is_storage_unlimited(&self, origin: &GURL) -> bool;

    /// `IsStoragePersistent`: persistent storage is not subject to storage pressure
    /// eviction.
    fn is_storage_persistent(&self, origin: &GURL) -> bool;

    /// `HasIsolatedStorage`: whether the origin has per-site isolated storage.
    fn has_isolated_storage(&self, origin: &GURL) -> bool;

    /// `IsStorageSessionOnly`: some origins may only store data for the session.
    fn is_storage_session_only(&self, origin: &GURL) -> bool;

    /// `HasSessionOnlyOrigins`: whether some origins are only allowed session-only
    /// storage.
    fn has_session_only_origins(&self) -> bool;

    /// `AddObserver`: adds `observer`. The policy does not own it.
    ///
    /// Adding an observer that is already in the list does nothing, as in C++.
    fn add_observer(&self, observer: &Rc<dyn SpecialStoragePolicyObserver>) {
        if self.observers().contains(observer) {
            return;
        }
        self.observers()
            .observers
            .borrow_mut()
            .push(Rc::downgrade(observer));
    }

    /// `RemoveObserver`: removes `observer`.
    fn remove_observer(&self, observer: &Rc<dyn SpecialStoragePolicyObserver>) {
        self.observers().observers.borrow_mut().retain(|weak| {
            weak.upgrade()
                .is_some_and(|live| !Rc::ptr_eq(&live, observer))
        });
    }

    /// `NotifyGranted`: tells the observers, then notifies that the policy changed.
    fn notify_granted(&self, origin: &Origin, change_flags: i32) {
        self.observers()
            .notify_each(|observer| observer.on_granted(origin, change_flags));
        self.notify_policy_changed();
    }

    /// `NotifyRevoked`: tells the observers, then notifies that the policy changed.
    fn notify_revoked(&self, origin: &Origin, change_flags: i32) {
        self.observers()
            .notify_each(|observer| observer.on_revoked(origin, change_flags));
        self.notify_policy_changed();
    }

    /// `NotifyCleared`: tells the observers, then notifies that the policy changed.
    fn notify_cleared(&self) {
        self.observers()
            .notify_each(|observer| observer.on_cleared());
        self.notify_policy_changed();
    }

    /// `NotifyPolicyChanged`: tells the observers that the policy changed.
    fn notify_policy_changed(&self) {
        self.observers()
            .notify_each(|observer| observer.on_policy_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A policy that grants the storage of `protected` origins, and records the
    /// notifications.
    struct TestPolicy {
        observers: SpecialStoragePolicyObservers,
        protected: Vec<Vec<u8>>,
    }

    impl SpecialStoragePolicy for TestPolicy {
        fn observers(&self) -> &SpecialStoragePolicyObservers {
            &self.observers
        }

        fn is_storage_protected(&self, origin: &GURL) -> bool {
            self.protected
                .iter()
                .any(|host| host.as_slice() == origin.host())
        }

        fn is_storage_unlimited(&self, _origin: &GURL) -> bool {
            false
        }

        fn is_storage_persistent(&self, _origin: &GURL) -> bool {
            false
        }

        fn has_isolated_storage(&self, _origin: &GURL) -> bool {
            false
        }

        fn is_storage_session_only(&self, _origin: &GURL) -> bool {
            false
        }

        fn has_session_only_origins(&self) -> bool {
            false
        }
    }

    impl TestPolicy {
        fn new(protected: Vec<Vec<u8>>) -> Self {
            Self {
                observers: SpecialStoragePolicyObservers::default(),
                protected,
            }
        }
    }

    /// Records each notification it gets, as a string.
    struct Recorder {
        name: &'static str,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl SpecialStoragePolicyObserver for Recorder {
        fn on_granted(&self, _origin: &Origin, change_flags: i32) {
            self.log
                .borrow_mut()
                .push(format!("{} granted {change_flags}", self.name));
        }

        fn on_revoked(&self, _origin: &Origin, change_flags: i32) {
            self.log
                .borrow_mut()
                .push(format!("{} revoked {change_flags}", self.name));
        }

        fn on_cleared(&self) {
            self.log.borrow_mut().push(format!("{} cleared", self.name));
        }

        fn on_policy_changed(&self) {
            self.log.borrow_mut().push(format!("{} changed", self.name));
        }
    }

    fn origin() -> Origin {
        Origin::new()
    }

    #[test]
    fn flag_values() {
        assert_eq!(STORAGE_PROTECTED, 1);
        assert_eq!(STORAGE_UNLIMITED, 2);
        let policy_value: StoragePolicy = STORAGE_PROTECTED | STORAGE_UNLIMITED;
        assert_eq!(policy_value, 3);
    }

    #[test]
    fn notifications_reach_observers_then_policy_changed() {
        let policy = TestPolicy::new(Vec::new());
        let log = Rc::new(RefCell::new(Vec::new()));
        let observer: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(Recorder {
            name: "a",
            log: Rc::clone(&log),
        });
        policy.add_observer(&observer);
        policy.notify_granted(&origin(), STORAGE_PROTECTED);
        policy.notify_revoked(&origin(), STORAGE_UNLIMITED);
        policy.notify_cleared();
        policy.notify_policy_changed();
        assert_eq!(
            log.borrow().as_slice(),
            [
                "a granted 1",
                "a changed",
                "a revoked 2",
                "a changed",
                "a cleared",
                "a changed",
                "a changed",
            ]
        );
    }

    #[test]
    fn removed_observers_are_not_notified() {
        let policy = TestPolicy::new(Vec::new());
        let log = Rc::new(RefCell::new(Vec::new()));
        let observer: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(Recorder {
            name: "a",
            log: Rc::clone(&log),
        });
        policy.add_observer(&observer);
        policy.remove_observer(&observer);
        policy.notify_cleared();
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn dropped_observers_are_not_notified_and_not_owned() {
        let policy = TestPolicy::new(Vec::new());
        let log = Rc::new(RefCell::new(Vec::new()));
        {
            let observer: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(Recorder {
                name: "gone",
                log: Rc::clone(&log),
            });
            policy.add_observer(&observer);
        }
        policy.notify_cleared();
        assert!(log.borrow().is_empty());
    }

    /// Adds `other` to the policy the first time it is told that the storage was
    /// cleared, as an observer may do from a callback.
    struct AddsOther {
        policy: Rc<TestPolicy>,
        other: Rc<dyn SpecialStoragePolicyObserver>,
        added: Cell<bool>,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl SpecialStoragePolicyObserver for AddsOther {
        fn on_cleared(&self) {
            self.log.borrow_mut().push("a cleared".to_owned());
            if !self.added.replace(true) {
                self.policy.add_observer(&self.other);
            }
        }

        fn on_policy_changed(&self) {
            self.log.borrow_mut().push("a changed".to_owned());
        }
    }

    #[test]
    fn observer_added_during_a_notification_is_notified_in_that_round() {
        let policy = Rc::new(TestPolicy::new(Vec::new()));
        let log = Rc::new(RefCell::new(Vec::new()));
        let other: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(Recorder {
            name: "b",
            log: Rc::clone(&log),
        });
        let adder: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(AddsOther {
            policy: Rc::clone(&policy),
            other,
            added: Cell::new(false),
            log: Rc::clone(&log),
        });
        policy.add_observer(&adder);
        policy.notify_cleared();
        assert_eq!(
            log.borrow().as_slice(),
            ["a cleared", "b cleared", "a changed", "b changed"]
        );
    }

    #[test]
    fn adding_an_observer_twice_adds_it_once() {
        let policy = TestPolicy::new(Vec::new());
        let log = Rc::new(RefCell::new(Vec::new()));
        let observer: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(Recorder {
            name: "a",
            log: Rc::clone(&log),
        });
        policy.add_observer(&observer);
        policy.add_observer(&observer);
        policy.notify_cleared();
        assert_eq!(log.borrow().as_slice(), ["a cleared", "a changed"]);
    }

    #[test]
    fn protected_origin_query_goes_through_the_trait() {
        let policy = TestPolicy::new(vec![b"example.com".to_vec()]);
        let protected = GURL::from_bytes(&url_parse_s1::Url::default(), b"https://example.com/");
        let other = GURL::from_bytes(&url_parse_s1::Url::default(), b"https://other.com/");
        assert!(policy.is_storage_protected(&protected));
        assert!(!policy.is_storage_protected(&other));
    }
}
