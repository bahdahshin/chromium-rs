// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/webid/federated_embedder_login_request_unittest.cc`,
//! with fakes for the `WebContents` openers and the timers.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use url_s3::origin::Origin;

use crate::federated_embedder_login_request::{
    FederatedEmbedderLoginRequests, FederatedLoginTimeout, OpenerLookup, RequestTimeouts,
    REQUEST_TIMEOUT,
};

/// The identifier of a `WebContents` in the tests.
type WebContentsId = u32;

/// The web contents of the fixture (`web_contents()`).
const WEB_CONTENTS: WebContentsId = 1;
const OPENER: WebContentsId = 2;
const OPENER1: WebContentsId = 3;
const OPENER2: WebContentsId = 4;

/// The `FederatedLoginResult` of the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestResult {
    Success,
    Timeout,
}

impl FederatedLoginTimeout for TestResult {
    fn timeout() -> Self {
        TestResult::Timeout
    }
}

/// `GetOpener()` of the fake `WebContents`: a map from a `WebContents` to its
/// opener.
#[derive(Default)]
struct FakeOpeners {
    openers: HashMap<WebContentsId, WebContentsId>,
}

impl FakeOpeners {
    /// `WebContentsTester::SetOpener`.
    fn set_opener(&mut self, web_contents: WebContentsId, opener: WebContentsId) {
        self.openers.insert(web_contents, opener);
    }
}

impl OpenerLookup<WebContentsId> for FakeOpeners {
    fn opener_of(&self, web_contents: WebContentsId) -> Option<WebContentsId> {
        self.openers.get(&web_contents).copied()
    }
}

/// The timers of the fake: the calls, in order, and the timers that are armed.
#[derive(Default)]
struct TimerLog {
    started: Vec<(WebContentsId, TimeDelta)>,
    stopped: Vec<WebContentsId>,
    armed: Vec<WebContentsId>,
}

struct FakeTimeouts(Rc<RefCell<TimerLog>>);

impl RequestTimeouts<WebContentsId> for FakeTimeouts {
    fn start(&mut self, web_contents: WebContentsId, delay: TimeDelta) {
        let mut log = self.0.borrow_mut();
        log.started.push((web_contents, delay));
        log.armed.push(web_contents);
    }

    fn stop(&mut self, web_contents: WebContentsId) {
        let mut log = self.0.borrow_mut();
        log.stopped.push(web_contents);
        log.armed.retain(|&id| id != web_contents);
    }
}

/// The fixture: the requests, the fake openers and the timer log.
struct Fixture {
    requests: FederatedEmbedderLoginRequests<WebContentsId, TestResult>,
    openers: FakeOpeners,
    timers: Rc<RefCell<TimerLog>>,
}

impl Fixture {
    fn new() -> Self {
        let timers = Rc::new(RefCell::new(TimerLog::default()));
        Self {
            requests: FederatedEmbedderLoginRequests::new(Box::new(FakeTimeouts(timers.clone()))),
            openers: FakeOpeners::default(),
            timers,
        }
    }

    fn idp_origin() -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), b"idp.example".to_vec(), 443)
    }
}

#[test]
fn opener_cycle() {
    let mut f = Fixture::new();
    // web_contents() -> opener -> web_contents()
    f.openers.set_opener(WEB_CONTENTS, OPENER);
    f.openers.set_opener(OPENER, WEB_CONTENTS);

    // Get() does not hang, and returns nothing since no request is set.
    assert!(f.requests.get(Some(WEB_CONTENTS), &f.openers).is_none());
}

#[test]
fn opener_self_cycle() {
    let mut f = Fixture::new();
    // web_contents() -> web_contents()
    f.openers.set_opener(WEB_CONTENTS, WEB_CONTENTS);

    assert!(f.requests.get(Some(WEB_CONTENTS), &f.openers).is_none());
}

#[test]
fn opener_chain() {
    let mut f = Fixture::new();
    f.openers.set_opener(OPENER2, OPENER1);
    f.openers.set_opener(WEB_CONTENTS, OPENER2);

    let idp_origin = Fixture::idp_origin();
    let account_id = "account123";

    f.requests.set(
        OPENER1,
        idp_origin.clone(),
        account_id.to_owned(),
        Box::new(|_| {}),
    );

    let request = f
        .requests
        .get(Some(WEB_CONTENTS), &f.openers)
        .expect("the request of the opener");
    assert_eq!(*request.idp_origin(), idp_origin);
    assert_eq!(request.account_id(), account_id);
}

#[test]
fn request_in_opener_cycle() {
    let mut f = Fixture::new();
    // web_contents() -> opener -> web_contents()
    f.openers.set_opener(WEB_CONTENTS, OPENER);
    f.openers.set_opener(OPENER, WEB_CONTENTS);

    let idp_origin = Fixture::idp_origin();
    let account_id = "account123";

    // Set the request on the opener.
    f.requests.set(
        OPENER,
        idp_origin.clone(),
        account_id.to_owned(),
        Box::new(|_| {}),
    );

    // Get() finds the request on the opener before it detects the cycle.
    let request = f
        .requests
        .get(Some(WEB_CONTENTS), &f.openers)
        .expect("the request of the opener");
    assert_eq!(*request.idp_origin(), idp_origin);
    assert_eq!(request.account_id(), account_id);
}

#[test]
fn set_starts_the_timeout_and_a_result_removes_the_request() {
    let mut f = Fixture::new();
    let results: Rc<RefCell<Vec<TestResult>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = results.clone();
    f.requests.set(
        WEB_CONTENTS,
        Fixture::idp_origin(),
        "account".to_owned(),
        Box::new(move |r| sink.borrow_mut().push(r)),
    );
    assert_eq!(
        f.timers.borrow().started,
        vec![(WEB_CONTENTS, REQUEST_TIMEOUT)]
    );
    assert!(f.requests.contains(WEB_CONTENTS));

    f.requests
        .on_federated_result_received(WEB_CONTENTS, TestResult::Success);

    assert_eq!(*results.borrow(), vec![TestResult::Success]);
    assert!(!f.requests.contains(WEB_CONTENTS));
    assert!(f.timers.borrow().armed.is_empty());
    assert_eq!(f.timers.borrow().stopped, vec![WEB_CONTENTS]);
}

#[test]
fn timeout_runs_the_callback_with_the_timeout_result() {
    let mut f = Fixture::new();
    let results: Rc<RefCell<Vec<TestResult>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = results.clone();
    f.requests.set(
        WEB_CONTENTS,
        Fixture::idp_origin(),
        "account".to_owned(),
        Box::new(move |r| sink.borrow_mut().push(r)),
    );

    f.requests.on_timeout(WEB_CONTENTS);

    assert_eq!(*results.borrow(), vec![TestResult::Timeout]);
    assert!(!f.requests.contains(WEB_CONTENTS));
}

#[test]
fn set_again_runs_the_completion_of_the_old_request() {
    let mut f = Fixture::new();
    let completed = Rc::new(RefCell::new(0));
    f.requests.set(
        WEB_CONTENTS,
        Fixture::idp_origin(),
        "first".to_owned(),
        Box::new(|_| {}),
    );
    let old_completion = {
        let counter = completed.clone();
        let request = f
            .requests
            .get(Some(WEB_CONTENTS), &f.openers)
            .expect("the first request");
        request.register_completion(Box::new(move || *counter.borrow_mut() += 1))
    };

    f.requests.set(
        WEB_CONTENTS,
        Fixture::idp_origin(),
        "second".to_owned(),
        Box::new(|_| {}),
    );

    assert_eq!(*completed.borrow(), 1);
    // The completion has run, so dropping its subscription does nothing more.
    drop(old_completion);
    assert_eq!(*completed.borrow(), 1);
    let request = f
        .requests
        .get(Some(WEB_CONTENTS), &f.openers)
        .expect("the second request");
    assert_eq!(request.account_id(), "second");
}

#[test]
fn destroying_the_web_contents_notifies_and_removes_the_request() {
    let mut f = Fixture::new();
    let completed = Rc::new(RefCell::new(0));
    f.requests.set(
        WEB_CONTENTS,
        Fixture::idp_origin(),
        "account".to_owned(),
        Box::new(|_| {}),
    );
    let counter = completed.clone();
    let request = f
        .requests
        .get(Some(WEB_CONTENTS), &f.openers)
        .expect("the request");
    let _subscription = request.register_completion(Box::new(move || {
        *counter.borrow_mut() += 1;
    }));

    f.requests.web_contents_destroyed(WEB_CONTENTS);

    assert_eq!(*completed.borrow(), 1);
    assert!(!f.requests.contains(WEB_CONTENTS));
}

#[test]
fn dropping_a_subscription_cancels_its_completion() {
    let mut f = Fixture::new();
    let completed = Rc::new(RefCell::new(0));
    f.requests.set(
        WEB_CONTENTS,
        Fixture::idp_origin(),
        "account".to_owned(),
        Box::new(|_| {}),
    );
    let counter = completed.clone();
    let request = f
        .requests
        .get(Some(WEB_CONTENTS), &f.openers)
        .expect("the request");
    let subscription = request.register_completion(Box::new(move || {
        *counter.borrow_mut() += 1;
    }));
    drop(subscription);

    f.requests.remove(Some(WEB_CONTENTS));

    assert_eq!(*completed.borrow(), 0);
}

#[test]
fn remove_none_does_nothing() {
    let mut f = Fixture::new();
    f.requests.remove(None);
    assert!(f.timers.borrow().stopped.is_empty());
}
