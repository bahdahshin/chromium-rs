// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage_policy_observer_unittest.cc`. The C++ test uses a
//! `MockSpecialStoragePolicy` and a `TaskEnvironment`. Here the task queue of
//! the test thread plays both roles, and `run_until_idle` runs its posted tasks.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::components::services::storage::public::mojom::storage_policy_update::StoragePolicyUpdate;
use sql_s1::special_storage_policy::{SpecialStoragePolicy, SpecialStoragePolicyObservers};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use super::StoragePolicyObserver;

const ORIGIN1: &str = "http://origin1.com";
const ORIGIN2: &str = "http://origin2.com";
const SESSION_ORIGIN1: &str = "http://session-origin1.com";
const SESSION_ORIGIN2: &str = "http://session-origin2.com";

/// `MockSpecialStoragePolicy`: the origins that are session only.
#[derive(Default)]
struct MockPolicy {
    observers: SpecialStoragePolicyObservers,
    session_only: RefCell<BTreeSet<Vec<u8>>>,
}

impl MockPolicy {
    fn add_session_only(&self, origin: &GURL) {
        self.session_only
            .borrow_mut()
            .insert(origin.spec().to_vec());
    }

    fn remove_session_only(&self, origin: &GURL) {
        self.session_only.borrow_mut().remove(origin.spec());
    }
}

impl SpecialStoragePolicy for MockPolicy {
    fn observers(&self) -> &SpecialStoragePolicyObservers {
        &self.observers
    }

    fn is_storage_protected(&self, _origin: &GURL) -> bool {
        false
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

    fn is_storage_session_only(&self, origin: &GURL) -> bool {
        self.session_only.borrow().contains(origin.spec())
    }

    fn has_session_only_origins(&self) -> bool {
        !self.session_only.borrow().is_empty()
    }
}

fn gurl(spec: &str) -> GURL {
    GURL::from_bytes(&Url::default(), spec.as_bytes())
}

fn origin(spec: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(spec))
}

/// The key of a mojom origin: its scheme, host and port.
fn origin_key(update: &StoragePolicyUpdate) -> String {
    format!(
        "{}://{}:{}",
        update.origin.scheme, update.origin.host, update.origin.port
    )
}

struct Fixture {
    queue: Rc<TaskQueue>,
    policy: Rc<MockPolicy>,
    observer: Option<StoragePolicyObserver>,
    /// `latest_updates_` of the C++ fixture, as a list of the batches received.
    batches: Rc<RefCell<Vec<Vec<StoragePolicyUpdate>>>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let policy = Rc::new(MockPolicy::default());
        let batches = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&batches);
        let observer = StoragePolicyObserver::new(
            Box::new(move |updates| sink.borrow_mut().push(updates)),
            Rc::clone(&queue),
            Rc::clone(&queue),
            Some(Rc::clone(&policy) as Rc<dyn SpecialStoragePolicy>),
        );
        policy.add_session_only(&gurl(SESSION_ORIGIN1));
        policy.add_session_only(&gurl(SESSION_ORIGIN2));
        // Make sure the policy observer is registered.
        queue.run_until_idle();
        Self {
            queue,
            policy,
            observer: Some(observer),
            batches,
        }
    }

    fn observer(&self) -> &StoragePolicyObserver {
        self.observer.as_ref().expect("observer is alive")
    }

    /// `TakeLatestUpdates`: the updates received since the last call, all
    /// batches together.
    fn take_latest_updates(&self) -> Vec<StoragePolicyUpdate> {
        self.batches.borrow_mut().drain(..).flatten().collect()
    }

    /// `ExpectUpdates`: the updates received are the expected ones, one for
    /// each expected origin, with the expected purge flag.
    fn expect_updates(&self, expectations: &[(&str, bool)]) {
        let updates = self.take_latest_updates();
        assert_eq!(updates.len(), expectations.len());
        for update in &updates {
            let key = origin_key(update);
            let expected = expectations
                .iter()
                .find(|(spec, _)| origin_key_of_spec(spec) == key)
                .map(|(_, purge)| *purge);
            assert_eq!(expected, Some(update.purge_on_shutdown), "{key}");
        }
    }
}

/// The key of `origin_key` for an origin spec, computed from its `Origin`.
fn origin_key_of_spec(spec: &str) -> String {
    let origin = origin(spec);
    format!(
        "{}://{}:{}",
        String::from_utf8_lossy(origin.scheme()),
        String::from_utf8_lossy(origin.host()),
        origin.port()
    )
}

#[test]
fn non_session_only_origin_does_not_create_update() {
    let fixture = Fixture::new();
    fixture
        .observer()
        .start_tracking_origins(&[origin(ORIGIN1), origin(ORIGIN2)]);
    let updates = fixture.take_latest_updates();
    assert!(updates.is_empty());
}

#[test]
fn session_only_origin_create_update() {
    let fixture = Fixture::new();
    let origin1 = origin(SESSION_ORIGIN1);
    fixture.observer().start_tracking_origin(&origin1);
    fixture.expect_updates(&[(SESSION_ORIGIN1, true)]);

    let origin2 = origin(SESSION_ORIGIN2);
    fixture.observer().start_tracking_origin(&origin2);
    fixture.expect_updates(&[(SESSION_ORIGIN2, true)]);

    fixture.policy.remove_session_only(&gurl(SESSION_ORIGIN1));
    fixture.policy.remove_session_only(&gurl(SESSION_ORIGIN2));
    fixture.observer().on_policy_changed();
    fixture.expect_updates(&[(SESSION_ORIGIN1, false), (SESSION_ORIGIN2, false)]);
}

/// Not in the C++ test: a tracked origin that stops being tracked gets no update.
#[test]
fn stopped_origin_gets_no_update() {
    let fixture = Fixture::new();
    let origin1 = origin(SESSION_ORIGIN1);
    fixture.observer().start_tracking_origin(&origin1);
    fixture.expect_updates(&[(SESSION_ORIGIN1, true)]);
    fixture.observer().stop_tracking_origin(&origin1);
    fixture.policy.remove_session_only(&gurl(SESSION_ORIGIN1));
    fixture.observer().on_policy_changed();
    assert!(fixture.take_latest_updates().is_empty());
}

/// Not in the C++ test: a change of the policy reaches the observer through the
/// IO side, which posts to the reply queue.
#[test]
fn policy_change_is_posted_to_the_observer() {
    let fixture = Fixture::new();
    fixture
        .observer()
        .start_tracking_origin(&origin(SESSION_ORIGIN2));
    fixture.expect_updates(&[(SESSION_ORIGIN2, true)]);
    fixture.policy.remove_session_only(&gurl(SESSION_ORIGIN2));
    sql_s1::special_storage_policy::SpecialStoragePolicy::notify_policy_changed(
        fixture.policy.as_ref(),
    );
    fixture.queue.run_until_idle();
    fixture.expect_updates(&[(SESSION_ORIGIN2, false)]);
}

/// Not in the C++ test: dropping the observer removes it from the policy, so a
/// later change of the policy sends nothing.
#[test]
fn dropped_observer_is_removed_from_policy() {
    let mut fixture = Fixture::new();
    fixture.observer = None;
    fixture.queue.run_until_idle();
    assert!(fixture.take_latest_updates().is_empty());
    fixture.policy.notify_policy_changed();
    fixture.queue.run_until_idle();
    assert!(fixture.take_latest_updates().is_empty());
}
