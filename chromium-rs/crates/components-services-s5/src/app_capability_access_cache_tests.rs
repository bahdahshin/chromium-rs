// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `app_capability_access_cache`. The C++ fixture is its own observer;
//! here the observers are separate objects that hold the sets they record.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use components_services_s4::capability_access::CapabilityAccess;
use components_user_manager_s1::account_id::AccountId;

use crate::app_capability_access_cache::{AppCapabilityAccessCache, Observer};
use crate::capability_access_update::CapabilityAccessUpdate;

fn make_capability_access(
    app_id: &str,
    camera: Option<bool>,
    microphone: Option<bool>,
) -> Box<CapabilityAccess> {
    let mut access = Box::new(CapabilityAccess::new(app_id));
    access.camera = camera;
    access.microphone = microphone;
    access
}

fn test_account_id() -> AccountId {
    AccountId::from_user_email("test@gmail.com")
}

fn set_of(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

/// The recording observer of the C++ fixture.
struct TestObserver {
    account_id: AccountId,
    updated_ids: RefCell<BTreeSet<String>>,
    accessing_camera_apps: RefCell<BTreeSet<String>>,
    accessing_microphone_apps: RefCell<BTreeSet<String>>,
}

impl TestObserver {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            account_id: test_account_id(),
            updated_ids: RefCell::new(BTreeSet::new()),
            accessing_camera_apps: RefCell::new(BTreeSet::new()),
            accessing_microphone_apps: RefCell::new(BTreeSet::new()),
        })
    }

    /// `CallForEachApp`: records every app of the cache.
    fn call_for_each_app(&self, cache: &AppCapabilityAccessCache) {
        cache.for_each_app(|update| self.on_capability_access_update(update));
    }
}

impl Observer for TestObserver {
    fn on_capability_access_update(&self, update: &CapabilityAccessUpdate<'_>) {
        assert_eq!(self.account_id, *update.account_id());
        self.updated_ids
            .borrow_mut()
            .insert(update.app_id().to_owned());
        if update.camera().unwrap_or(false) {
            self.accessing_camera_apps
                .borrow_mut()
                .insert(update.app_id().to_owned());
        } else {
            self.accessing_camera_apps
                .borrow_mut()
                .remove(update.app_id());
        }
        if update.microphone().unwrap_or(false) {
            self.accessing_microphone_apps
                .borrow_mut()
                .insert(update.app_id().to_owned());
        } else {
            self.accessing_microphone_apps
                .borrow_mut()
                .remove(update.app_id());
        }
    }

    fn on_app_capability_access_cache_will_be_destroyed(&self, _cache: &AppCapabilityAccessCache) {
        panic!("NOTREACHED");
    }
}

fn as_observer(observer: &Rc<TestObserver>) -> Rc<dyn Observer> {
    observer.clone()
}

/// The `CapabilityAccessRecursiveObserver` of the C++ tests. It calls the
/// cache from inside its own callback.
struct RecursiveObserver {
    /// The observer itself, to remove it from the cache when the cache goes.
    this: Weak<RecursiveObserver>,
    cache: Weak<AppCapabilityAccessCache>,
    account_id: AccountId,
    accessing_camera_apps: RefCell<BTreeSet<String>>,
    accessing_microphone_apps: RefCell<BTreeSet<String>>,
    expected_num_apps: Cell<usize>,
    num_apps_seen_on_capability_access_update: Cell<usize>,
    /// Stacked with `None` as separators. The last one is popped first.
    super_recursive_accesses: RefCell<Vec<Option<Box<CapabilityAccess>>>>,
    destroyed: Cell<bool>,
}

impl RecursiveObserver {
    fn new(cache: &Rc<AppCapabilityAccessCache>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            cache: Rc::downgrade(cache),
            account_id: test_account_id(),
            accessing_camera_apps: RefCell::new(BTreeSet::new()),
            accessing_microphone_apps: RefCell::new(BTreeSet::new()),
            expected_num_apps: Cell::new(0),
            num_apps_seen_on_capability_access_update: Cell::new(0),
            super_recursive_accesses: RefCell::new(Vec::new()),
            destroyed: Cell::new(false),
        })
    }

    fn prepare_for_on_capability_accesses(
        &self,
        expected_num_apps: usize,
        super_recursive_accesses: Option<Vec<Option<Box<CapabilityAccess>>>>,
    ) {
        self.expected_num_apps.set(expected_num_apps);
        self.num_apps_seen_on_capability_access_update.set(0);
        if let Some(accesses) = super_recursive_accesses {
            *self.super_recursive_accesses.borrow_mut() = accesses;
        }
    }

    fn num_apps_seen_on_capability_access_update(&self) -> usize {
        self.num_apps_seen_on_capability_access_update.get()
    }
}

fn expect_eq(outer: &CapabilityAccessUpdate<'_>, inner: &CapabilityAccessUpdate<'_>) {
    assert_eq!(outer.app_id(), inner.app_id());
    assert_eq!(outer.state_is_null(), inner.state_is_null());
    assert_eq!(outer.camera(), inner.camera());
    assert_eq!(outer.microphone(), inner.microphone());
}

impl Observer for RecursiveObserver {
    fn on_capability_access_update(&self, outer: &CapabilityAccessUpdate<'_>) {
        assert_eq!(self.account_id, *outer.account_id());
        let cache = self.cache.upgrade().expect("the cache is alive");
        let mut num_apps = 0;
        cache.for_each_app(|inner| {
            if inner.camera().unwrap_or(false) {
                self.accessing_camera_apps
                    .borrow_mut()
                    .insert(inner.app_id().to_owned());
            } else {
                self.accessing_camera_apps
                    .borrow_mut()
                    .remove(inner.app_id());
            }
            if inner.microphone().unwrap_or(false) {
                self.accessing_microphone_apps
                    .borrow_mut()
                    .insert(inner.app_id().to_owned());
            } else {
                self.accessing_microphone_apps
                    .borrow_mut()
                    .remove(inner.app_id());
            }
            if outer.app_id() == inner.app_id() {
                expect_eq(outer, inner);
            }
            num_apps += 1;
        });
        assert_eq!(self.expected_num_apps.get(), num_apps);
        assert!(!cache.for_one_app("no_such_app_id", |inner| expect_eq(outer, inner)));
        assert!(cache.for_one_app(outer.app_id(), |inner| expect_eq(outer, inner)));

        let mut super_recursive = Vec::new();
        {
            let mut stack = self.super_recursive_accesses.borrow_mut();
            while let Some(access) = stack.pop() {
                match access {
                    None => break,
                    Some(access) => super_recursive.push(access),
                }
            }
        }
        if !super_recursive.is_empty() {
            cache.on_capability_accesses(super_recursive);
        }
        self.num_apps_seen_on_capability_access_update
            .set(self.num_apps_seen_on_capability_access_update.get() + 1);
    }

    /// `observation_.Reset()`: the observer removes itself from the cache.
    fn on_app_capability_access_cache_will_be_destroyed(&self, cache: &AppCapabilityAccessCache) {
        self.destroyed.set(true);
        if let Some(observer) = self.this.upgrade() {
            cache.remove_observer(&(observer as Rc<dyn Observer>));
        }
    }
}

fn as_recursive_observer(observer: &Rc<RecursiveObserver>) -> Rc<dyn Observer> {
    observer.clone()
}

#[test]
fn for_each_app() {
    let cache = Rc::new(AppCapabilityAccessCache::new());
    let observer = TestObserver::new();
    cache.set_account_id(&test_account_id());
    observer.call_for_each_app(&cache);
    assert_eq!(0, observer.updated_ids.borrow().len());

    let mut deltas = vec![
        make_capability_access("a", Some(true), Some(true)),
        make_capability_access("b", Some(false), Some(false)),
        make_capability_access("c", Some(true), Some(false)),
    ];
    cache.on_capability_accesses(std::mem::take(&mut deltas));
    observer.updated_ids.borrow_mut().clear();
    observer.call_for_each_app(&cache);
    assert_eq!(3, observer.updated_ids.borrow().len());
    assert_eq!(2, observer.accessing_camera_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_camera(),
        *observer.accessing_camera_apps.borrow()
    );
    assert_eq!(1, observer.accessing_microphone_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_microphone(),
        *observer.accessing_microphone_apps.borrow()
    );

    deltas.push(make_capability_access("a", Some(false), Some(false)));
    deltas.push(make_capability_access("d", Some(false), Some(true)));
    cache.on_capability_accesses(std::mem::take(&mut deltas));
    observer.updated_ids.borrow_mut().clear();
    observer.call_for_each_app(&cache);
    assert_eq!(4, observer.updated_ids.borrow().len());
    assert_eq!(1, observer.accessing_camera_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_camera(),
        *observer.accessing_camera_apps.borrow()
    );
    assert_eq!(1, observer.accessing_microphone_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_microphone(),
        *observer.accessing_microphone_apps.borrow()
    );

    let mut found_c = false;
    assert!(cache.for_one_app("c", |update| {
        found_c = true;
        assert_eq!("c", update.app_id());
        assert!(update.camera().unwrap_or(false));
        assert!(!update.microphone().unwrap_or(true));
    }));
    assert!(found_c);

    let mut found_e = false;
    assert!(!cache.for_one_app("e", |update| {
        found_e = true;
        assert_eq!("e", update.app_id());
    }));
    assert!(!found_e);
}

#[test]
fn observer() {
    let cache = Rc::new(AppCapabilityAccessCache::new());
    let observer = TestObserver::new();
    cache.set_account_id(&test_account_id());
    cache.add_observer(&as_observer(&observer));
    observer.updated_ids.borrow_mut().clear();

    cache.on_capability_accesses(vec![
        make_capability_access("a", Some(true), Some(true)),
        make_capability_access("b", Some(false), Some(false)),
        make_capability_access("c", Some(true), Some(false)),
    ]);
    assert_eq!(3, observer.updated_ids.borrow().len());
    assert_eq!(2, observer.accessing_camera_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_camera(),
        *observer.accessing_camera_apps.borrow()
    );
    assert_eq!(1, observer.accessing_microphone_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_microphone(),
        *observer.accessing_microphone_apps.borrow()
    );

    observer.updated_ids.borrow_mut().clear();
    cache.on_capability_accesses(vec![
        make_capability_access("b", Some(true), Some(true)),
        make_capability_access("c", Some(false), Some(true)),
    ]);
    assert_eq!(2, observer.updated_ids.borrow().len());
    assert_eq!(2, observer.accessing_camera_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_camera(),
        *observer.accessing_camera_apps.borrow()
    );
    assert_eq!(3, observer.accessing_microphone_apps.borrow().len());
    assert_eq!(
        cache.get_apps_accessing_microphone(),
        *observer.accessing_microphone_apps.borrow()
    );

    cache.remove_observer(&as_observer(&observer));
    observer.updated_ids.borrow_mut().clear();
    observer.accessing_camera_apps.borrow_mut().clear();
    observer.accessing_microphone_apps.borrow_mut().clear();
    cache.on_capability_accesses(vec![make_capability_access("d", Some(false), Some(true))]);
    assert_eq!(0, observer.accessing_camera_apps.borrow().len());
    assert_eq!(0, observer.accessing_microphone_apps.borrow().len());
}

#[test]
fn recursive() {
    let cache = Rc::new(AppCapabilityAccessCache::new());
    cache.set_account_id(&test_account_id());
    let observer = RecursiveObserver::new(&cache);
    cache.add_observer(&as_recursive_observer(&observer));

    observer.prepare_for_on_capability_accesses(2, None);
    cache.on_capability_accesses(vec![
        make_capability_access("a", Some(true), Some(false)),
        make_capability_access("b", Some(false), Some(true)),
    ]);
    assert_eq!(2, observer.num_apps_seen_on_capability_access_update());

    observer.prepare_for_on_capability_accesses(3, None);
    cache.on_capability_accesses(vec![
        make_capability_access("b", Some(true), Some(false)),
        make_capability_access("c", Some(true), Some(true)),
    ]);
    assert_eq!(2, observer.num_apps_seen_on_capability_access_update());

    observer.prepare_for_on_capability_accesses(3, None);
    cache.on_capability_accesses(vec![
        make_capability_access("b", Some(true), Some(false)),
        make_capability_access("b", Some(true), Some(false)),
        make_capability_access("b", Some(true), Some(true)),
    ]);
    assert_eq!(1, observer.num_apps_seen_on_capability_access_update());
    assert_eq!(
        cache.get_apps_accessing_camera(),
        *observer.accessing_camera_apps.borrow()
    );
    assert_eq!(
        cache.get_apps_accessing_microphone(),
        *observer.accessing_microphone_apps.borrow()
    );
}

#[test]
fn super_recursive() {
    let cache = Rc::new(AppCapabilityAccessCache::new());
    cache.set_account_id(&test_account_id());
    let observer = RecursiveObserver::new(&cache);
    cache.add_observer(&as_recursive_observer(&observer));

    let super_recursive_accesses = vec![
        None,
        Some(make_capability_access("b", Some(true), Some(true))),
        None,
        None,
        Some(make_capability_access("a", Some(true), Some(true))),
        None,
        Some(make_capability_access("b", Some(true), Some(false))),
        Some(make_capability_access("a", Some(false), Some(false))),
        Some(make_capability_access("b", Some(false), Some(false))),
        None,
        None,
        Some(make_capability_access("c", Some(true), Some(true))),
        Some(make_capability_access("b", Some(true), Some(true))),
    ];
    observer.prepare_for_on_capability_accesses(3, Some(super_recursive_accesses));
    cache.on_capability_accesses(vec![
        make_capability_access("a", Some(true), Some(false)),
        make_capability_access("b", Some(false), Some(true)),
        make_capability_access("c", Some(false), Some(false)),
    ]);

    let camera = observer.accessing_camera_apps.borrow().clone();
    assert_eq!(3, camera.len());
    assert!(camera.contains("a"));
    assert!(camera.contains("b"));
    assert!(camera.contains("c"));
    let microphone = observer.accessing_microphone_apps.borrow().clone();
    assert_eq!(3, microphone.len());
    assert!(microphone.contains("a"));
    assert!(microphone.contains("b"));
    assert!(microphone.contains("c"));
    assert_eq!(cache.get_apps_accessing_camera(), camera);
    assert_eq!(cache.get_apps_accessing_microphone(), microphone);
}

#[test]
fn get_apps_accessing_capabilities_empty() {
    let cache = AppCapabilityAccessCache::new();
    cache.set_account_id(&test_account_id());
    assert!(cache.get_apps_accessing_capabilities().is_empty());
}

#[test]
fn get_apps_accessing_capabilities_camera_and_microphone() {
    let cache = AppCapabilityAccessCache::new();
    cache.set_account_id(&test_account_id());
    cache.on_capability_accesses(vec![
        make_capability_access("a", Some(true), Some(false)),
        make_capability_access("b", Some(false), Some(true)),
    ]);
    assert_eq!(set_of(&["a", "b"]), cache.get_apps_accessing_capabilities());
}

#[test]
fn observer_is_told_when_the_cache_is_destroyed() {
    let cache = Rc::new(AppCapabilityAccessCache::new());
    let observer = RecursiveObserver::new(&cache);
    cache.add_observer(&as_recursive_observer(&observer));
    drop(cache);
    assert!(observer.destroyed.get());
}
