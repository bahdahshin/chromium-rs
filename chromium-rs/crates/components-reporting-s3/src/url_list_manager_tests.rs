// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/blocked_content/url_list_manager_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use media_capabilities_s1::url_deps::UrlDeps;
use url_s2::gurl::GURL;

use crate::url_list_manager::{ObserverRef, UrlListManager, UrlListManagerObserver};

fn gurl(text: &str) -> GURL {
    GURL::from_bytes(&UrlDeps, text.as_bytes())
}

/// Observer that resets its observation when the manager is destroyed, as UI
/// surfaces that can outlive the manager do.
struct ResettingObserver {
    observing: Cell<bool>,
    added_ids: Vec<i32>,
    destroying_count: i32,
    destroying_manager_address: usize,
}

impl ResettingObserver {
    fn new(manager: &mut UrlListManager) -> Rc<RefCell<Self>> {
        let observer = Rc::new(RefCell::new(Self {
            observing: Cell::new(false),
            added_ids: Vec::new(),
            destroying_count: 0,
            destroying_manager_address: 0,
        }));
        let as_ref: ObserverRef = observer.clone();
        manager.add_observer(&as_ref);
        observer.borrow().observing.set(true);
        observer
    }
}

impl UrlListManagerObserver for ResettingObserver {
    fn blocked_url_added(&mut self, id: i32, _url: &GURL) {
        self.added_ids.push(id);
    }

    fn on_url_list_manager_destroying(&mut self, manager: &UrlListManager) {
        self.destroying_count += 1;
        self.destroying_manager_address = manager as *const UrlListManager as usize;
        assert!(self.observing.get());
        self.observing.set(false);
    }
}

/// Observer that relies on the default (no-op) destroying notification.
#[derive(Default)]
struct PassiveObserver {
    added: i32,
}

impl UrlListManagerObserver for PassiveObserver {
    fn blocked_url_added(&mut self, _id: i32, _url: &GURL) {
        self.added += 1;
    }
}

fn as_observer<T: UrlListManagerObserver + 'static>(observer: &Rc<RefCell<T>>) -> ObserverRef {
    observer.clone()
}

#[test]
fn notifies_blocked_url_added() {
    let mut manager = Box::new(UrlListManager::new());
    let observer = ResettingObserver::new(&mut manager);
    manager.notify_observers(1, &gurl("https://a.test"));
    manager.notify_observers(2, &gurl("https://b.test"));
    assert_eq!(observer.borrow().added_ids, vec![1, 2]);
    assert_eq!(observer.borrow().destroying_count, 0);
}

// Tests that an observer that outlives the manager is told about the
// manager's destruction and can stop observing.
#[test]
fn observer_outliving_manager_is_notified_and_can_reset() {
    let mut manager = Box::new(UrlListManager::new());
    let manager_address = manager.as_ref() as *const UrlListManager as usize;
    let observer = ResettingObserver::new(&mut manager);
    assert!(observer.borrow().observing.get());
    drop(manager);
    assert_eq!(observer.borrow().destroying_count, 1);
    assert_eq!(
        observer.borrow().destroying_manager_address,
        manager_address
    );
    assert!(!observer.borrow().observing.get());
    // Destroying the observer after the manager must not touch the manager.
    drop(observer);
}

#[test]
fn all_observers_notified_while_resetting_during_iteration() {
    let mut manager = Box::new(UrlListManager::new());
    let observer1 = ResettingObserver::new(&mut manager);
    let observer2 = ResettingObserver::new(&mut manager);
    let observer3 = ResettingObserver::new(&mut manager);
    // Every observer stops observing within the destruction notification; the
    // iteration must still reach all of them exactly once.
    drop(manager);
    for observer in [&observer1, &observer2, &observer3] {
        assert_eq!(observer.borrow().destroying_count, 1);
        assert!(!observer.borrow().observing.get());
    }
}

#[test]
fn removed_observer_is_not_notified_of_destruction() {
    let mut manager = Box::new(UrlListManager::new());
    let observer = ResettingObserver::new(&mut manager);
    let remaining = ResettingObserver::new(&mut manager);
    // An observer destroyed before the manager unregisters itself normally.
    let as_ref = as_observer(&observer);
    manager.remove_observer(&as_ref);
    drop(as_ref);
    drop(observer);
    manager.notify_observers(7, &gurl("https://c.test"));
    drop(manager);
    assert_eq!(remaining.borrow().added_ids, vec![7]);
    assert_eq!(remaining.borrow().destroying_count, 1);
}

#[test]
fn default_destroying_notification_is_no_op() {
    let mut manager = Box::new(UrlListManager::new());
    let passive = Rc::new(RefCell::new(PassiveObserver::default()));
    let passive_ref = as_observer(&passive);
    manager.add_observer(&passive_ref);
    let resetting = ResettingObserver::new(&mut manager);
    manager.notify_observers(3, &gurl("https://d.test"));
    assert_eq!(passive.borrow().added, 1);
    // The passive observer does not override the destroying notification; the
    // manager must still notify everyone else.
    drop(manager);
    assert_eq!(resetting.borrow().destroying_count, 1);
}

#[test]
fn manager_without_observers_destroys_cleanly() {
    let manager = UrlListManager::new();
    manager.notify_observers(1, &gurl("https://e.test"));
    drop(manager);
}
