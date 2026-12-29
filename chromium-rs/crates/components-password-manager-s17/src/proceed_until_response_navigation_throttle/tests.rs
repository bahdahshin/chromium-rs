// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `proceed_until_response_navigation_throttle_unittest.cc`.
//!
//! The C++ tests drive the throttle with a `NavigationSimulator`. Here the
//! `FakeNavigation` plays that part: it runs one throttle for each event,
//! records whether the runner is deferred, and records the last action that
//! the runner saw. A resume or a cancel from the registry updates it the same
//! way the content layer does.

use super::{Client, DeferredResultCallback, ProceedUntilResponseNavigationThrottle};
use content_public_s2::navigation_handle::NavigationHandle;
use content_public_s2::navigation_throttle::{
    NavigationThrottle, NavigationThrottleCallbacks, ThrottleAction, ThrottleCheckResult,
};
use content_public_s2::navigation_throttle_registry::NavigationThrottleRegistry;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ThrottleAction::{CANCEL, DEFER, PROCEED};

/// The expectation of one event: whether the internal throttle must see it,
/// the action it returns, and whether it did see it.
#[derive(Clone, Copy)]
struct Slot {
    expected: bool,
    visited: bool,
    action: ThrottleAction,
}

impl Slot {
    fn new() -> Self {
        Self {
            expected: false,
            visited: false,
            action: PROCEED,
        }
    }

    fn expect(&mut self, action: ThrottleAction) {
        self.action = action;
        self.expected = true;
    }

    fn visit(&mut self) -> ThrottleCheckResult {
        assert!(
            self.expected,
            "the internal throttle was not expected to run"
        );
        self.visited = true;
        ThrottleCheckResult::new(self.action)
    }

    fn check(&self) {
        assert_eq!(self.expected, self.visited);
    }
}

/// `EventExpectation`: shared by the test and the internal throttle.
struct EventExpectation {
    will_start_request: Slot,
    will_redirect_request: Slot,
    will_process_response: Slot,
    deferred_result_callback: Option<DeferredResultCallback>,
}

/// `EventMonitorNavigationThrottleClient`: the internal throttle. It only
/// records the events and returns the expected actions.
struct EventMonitorClient {
    callbacks: NavigationThrottleCallbacks,
    expectation: Rc<RefCell<EventExpectation>>,
}

impl NavigationThrottle for EventMonitorClient {
    fn callbacks(&self) -> &NavigationThrottleCallbacks {
        &self.callbacks
    }

    fn callbacks_mut(&mut self) -> &mut NavigationThrottleCallbacks {
        &mut self.callbacks
    }

    fn will_start_request(&mut self) -> ThrottleCheckResult {
        self.expectation.borrow_mut().will_start_request.visit()
    }

    fn will_redirect_request(&mut self) -> ThrottleCheckResult {
        self.expectation.borrow_mut().will_redirect_request.visit()
    }

    fn will_process_response(&mut self) -> ThrottleCheckResult {
        self.expectation.borrow_mut().will_process_response.visit()
    }

    fn get_name_for_logging(&self) -> &'static str {
        "EventMonitorNavigationThrottle"
    }
}

impl Client for EventMonitorClient {
    fn set_deferred_result_callback(&mut self, deferred_result_callback: DeferredResultCallback) {
        self.expectation.borrow_mut().deferred_result_callback = Some(deferred_result_callback);
    }
}

/// The events that the fake runner delivers.
#[derive(Clone, Copy)]
enum Event {
    Start,
    Redirect,
    ReadyToCommit,
}

/// A navigation with one throttle, which plays the part of the
/// `NavigationSimulator` and of the throttle runner.
struct FakeNavigation {
    throttle: RefCell<Option<Box<dyn NavigationThrottle>>>,
    deferred: Cell<bool>,
    last_action: Cell<ThrottleAction>,
    /// The name of the throttle that the last resume or cancel was given.
    seen_name: Cell<Option<&'static str>>,
}

impl FakeNavigation {
    fn new() -> Self {
        Self {
            throttle: RefCell::new(None),
            deferred: Cell::new(false),
            last_action: Cell::new(PROCEED),
            seen_name: Cell::new(None),
        }
    }

    /// Delivers `event` to the throttle. A DEFER from the throttle makes the
    /// runner deferred. Any other action becomes the last action.
    fn run(&self, event: Event) {
        let result = {
            let mut slot = self.throttle.borrow_mut();
            let throttle = slot.as_mut().expect("the throttle is added");
            match event {
                Event::Start => throttle.will_start_request(),
                Event::Redirect => throttle.will_redirect_request(),
                Event::ReadyToCommit => throttle.will_process_response(),
            }
        };
        if result.action() == DEFER {
            self.deferred.set(true);
        } else {
            self.last_action.set(result.action());
        }
    }

    fn start(&self) {
        self.run(Event::Start);
    }

    fn redirect(&self) {
        self.run(Event::Redirect);
    }

    fn ready_to_commit(&self) {
        self.run(Event::ReadyToCommit);
    }

    fn is_deferred(&self) -> bool {
        self.deferred.get()
    }

    fn last_action(&self) -> ThrottleAction {
        self.last_action.get()
    }

    fn has_failed(&self) -> bool {
        self.last_action.get() != PROCEED
    }
}

impl NavigationThrottleRegistry for FakeNavigation {
    fn get_navigation_handle(&self) -> &dyn NavigationHandle {
        unreachable!("the throttle under test does not use the navigation handle")
    }

    fn add_throttle(&mut self, navigation_throttle: Box<dyn NavigationThrottle>) {
        *self.throttle.get_mut() = Some(navigation_throttle);
    }

    fn has_throttle(&self, name: &str) -> bool {
        self.throttle
            .borrow()
            .as_ref()
            .is_some_and(|throttle| throttle.get_name_for_logging() == name)
    }

    fn erase_throttle_for_testing(&mut self, name: &str) -> bool {
        if self.has_throttle(name) {
            *self.throttle.get_mut() = None;
            return true;
        }
        false
    }

    /// `Resume()`: the navigation continues past the throttle.
    fn resume_navigation_throttle(&self, throttle: &dyn NavigationThrottle) {
        self.seen_name.set(Some(throttle.get_name_for_logging()));
        self.deferred.set(false);
        self.last_action.set(PROCEED);
    }

    /// `CancelDeferredNavigation()`: the navigation ends with `result`.
    fn cancel_deferred_navigation_throttle(
        &self,
        throttle: &dyn NavigationThrottle,
        result: ThrottleCheckResult,
    ) {
        self.seen_name.set(Some(throttle.get_name_for_logging()));
        self.deferred.set(false);
        self.last_action.set(result.action());
    }
}

/// The test fixture: the expectation, and the navigations that it starts.
struct Fixture {
    expectation: Rc<RefCell<EventExpectation>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            expectation: Rc::new(RefCell::new(EventExpectation {
                will_start_request: Slot::new(),
                will_redirect_request: Slot::new(),
                will_process_response: Slot::new(),
                deferred_result_callback: None,
            })),
        }
    }

    fn expect_will_start_request(&self, action: ThrottleAction) {
        self.expectation
            .borrow_mut()
            .will_start_request
            .expect(action);
    }

    fn expect_will_redirect_request(&self, action: ThrottleAction) {
        self.expectation
            .borrow_mut()
            .will_redirect_request
            .expect(action);
    }

    fn expect_will_process_response(&self, action: ThrottleAction) {
        self.expectation
            .borrow_mut()
            .will_process_response
            .expect(action);
    }

    fn check_expectations(&self) {
        let expectation = self.expectation.borrow();
        expectation.will_start_request.check();
        expectation.will_redirect_request.check();
        expectation.will_process_response.check();
    }

    /// `Resolve()`: reports the result of the internal throttle's task.
    fn resolve(&self, proceed: bool, result: Option<ThrottleCheckResult>) {
        // The callback is cloned out, so that the expectation is not borrowed
        // while the throttle runs.
        let callback = self
            .expectation
            .borrow()
            .deferred_result_callback
            .clone()
            .expect("the throttle set its deferred result callback");
        callback(proceed, result);
    }

    /// `StartNavigation()`: a navigation with the wrapper as its throttle,
    /// started with WillStartRequest.
    fn start_navigation(&self) -> Rc<FakeNavigation> {
        let navigation = Rc::new(FakeNavigation::new());
        let registry: Rc<dyn NavigationThrottleRegistry> = navigation.clone();
        let client = Box::new(EventMonitorClient {
            callbacks: NavigationThrottleCallbacks::default(),
            expectation: Rc::clone(&self.expectation),
        });
        let throttle = ProceedUntilResponseNavigationThrottle::new(registry, client, None);
        assert_eq!(
            throttle.name(),
            "ProceedUntilResponseNavigationThrottle::EventMonitorNavigationThrottle"
        );
        *navigation.throttle.borrow_mut() = Some(Box::new(throttle));
        navigation.start();
        navigation
    }
}

/// `ThrottleCheckResult` with the action only, for comparisons with the
/// expected results of the C++ tests.
fn result(action: ThrottleAction) -> ThrottleCheckResult {
    ThrottleCheckResult::new(action)
}

// Test a simple case, the internal throttle doesn't ask DEFER.
#[test]
fn proceed() {
    let fixture = Fixture::new();
    // Proceed on WillStartRequest.
    fixture.expect_will_start_request(PROCEED);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Proceed on WillRedirectRequest.
    fixture.expect_will_redirect_request(PROCEED);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Proceed on WillProcessResponse.
    fixture.expect_will_process_response(PROCEED);
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    assert!(!navigation.has_failed());
    fixture.check_expectations();
}

// Test a simplest case, the internal throttle doesn't ask DEFER, but CANCEL
// on WillStartRequest.
#[test]
fn cancel_on_start_request() {
    let fixture = Fixture::new();
    // Cancel on WillStartRequest.
    fixture.expect_will_start_request(CANCEL);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a simplest case, the internal throttle doesn't ask DEFER, but CANCEL
// on WillRedirectRequest.
#[test]
fn cancel_on_redirect_request() {
    let fixture = Fixture::new();
    // Proceed on WillStartRequest.
    fixture.expect_will_start_request(PROCEED);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Cancel on WillRedirectRequest.
    fixture.expect_will_redirect_request(CANCEL);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a simplest case, the internal throttle doesn't ask DEFER, but CANCEL
// on WillProcessResponse.
#[test]
fn cancel_on_process_response() {
    let fixture = Fixture::new();
    // Proceed on WillStartRequest.
    fixture.expect_will_start_request(PROCEED);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Proceed on WillRedirectRequest.
    fixture.expect_will_redirect_request(PROCEED);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Cancel on WillProcessResponse.
    fixture.expect_will_process_response(CANCEL);
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request before WillRedirectRequest. It asks DEFER on WillRedirectRequest
// again and resumes the request before WillProcessResponse.
#[test]
fn defer_on_start_and_redirect() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to proceed.
    fixture.resolve(true, None);

    // Defer on WillRedirectRequest.
    // This will be observed as PROCEED again in the throttle runner.
    fixture.expect_will_redirect_request(DEFER);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred redirect request to proceed.
    fixture.resolve(true, None);

    // Proceed on WillProcessResponse.
    fixture.expect_will_process_response(PROCEED);
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    assert!(!navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request before WillRedirectRequest with a junk action, but intended to
// proceed.
#[test]
fn defer_on_start_and_resolve_to_proceed_with_junk_action() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to proceed, but with a junk action, `CANCEL`.
    // If the `proceed` is true, the given action should be ignored.
    fixture.resolve(true, Some(result(CANCEL)));
    // Proceed on WillProcessResponse.
    fixture.expect_will_process_response(PROCEED);
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    assert!(!navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request to cancel before WillRedirectRequest.
#[test]
fn defer_on_start_and_resolve_to_cancel_on_redirect() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to cancel.
    fixture.resolve(false, Some(result(CANCEL)));

    // Cancel on WillRedirectRequest without calling the internal throttle.
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request to cancel before WillProcessResponse.
#[test]
fn defer_on_start_and_resolve_to_cancel_on_response() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to cancel.
    fixture.resolve(false, Some(result(CANCEL)));

    // Cancel on WillProcessResponse without calling the internal throttle.
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request before WillRedirectRequest. It asks DEFER on WillRedirectRequest
// again and resumes the request to cancel before WillProcessResponse.
#[test]
fn defer_on_start_and_redirect_and_resolve_redirect_to_cancel_before_response() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to proceed.
    fixture.resolve(true, None);

    // Defer on WillRedirectRequest.
    // This will be observed as PROCEED again in the throttle runner.
    fixture.expect_will_redirect_request(DEFER);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred redirect request to cancel.
    fixture.resolve(false, Some(result(CANCEL)));

    // Proceed on WillProcessResponse.
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request before WillRedirectRequest. It asks DEFER on WillRedirectRequest
// again and resumes the request after WillProcessResponse.
#[test]
fn defer_on_start_and_redirect_and_resolve_redirect_after_response() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to proceed.
    fixture.resolve(true, None);

    // Defer on WillRedirectRequest.
    // This will be observed as PROCEED again in the throttle runner.
    fixture.expect_will_redirect_request(DEFER);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Proceed later on WillProcessResponse, observed as DEFER without calling the
    // internal throttle.
    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    // Resolve the deferred redirect request.
    fixture.expect_will_process_response(PROCEED);
    fixture.resolve(true, None);
    assert!(!navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request before WillRedirectRequest. It asks DEFER on WillRedirectRequest
// again and resumes the request to cancel after WillProcessResponse.
#[test]
fn defer_on_start_and_redirect_and_resolve_redirect_to_cancel_after_response() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to proceed.
    fixture.resolve(true, None);

    // Defer on WillRedirectRequest.
    // This will be observed as PROCEED again in the throttle runner.
    fixture.expect_will_redirect_request(DEFER);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Proceed later on WillProcessResponse, observed as DEFER without calling the
    // internal throttle.
    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    // Resolve the deferred redirect request to cancel.
    fixture.resolve(false, Some(result(CANCEL)));
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request before WillRedirectRequest. It asks DEFER on WillRedirectRequest
// again and resumes the request after WillProcessResponse that will cancel.
#[test]
fn defer_on_start_and_redirect_and_resolve_redirect_after_response_to_be_canceled() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Resolve the deferred request to proceed.
    fixture.resolve(true, None);

    // Defer on WillRedirectRequest.
    // This will be observed as PROCEED again in the throttle runner.
    fixture.expect_will_redirect_request(DEFER);
    navigation.redirect();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Proceed later on WillProcessResponse, observed as DEFER without calling the
    // internal throttle.
    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    // Resolve the deferred redirect request, and the throttle cancel on
    // WillProcessResponse.
    fixture.expect_will_process_response(CANCEL);
    fixture.resolve(true, None);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request to cancel after WillRedirectRequest.
#[test]
fn defer_on_start_and_resolve_to_cancel_after_redirect() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Defer on WillRedirectRequest without calling the internal throttle.
    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    // Resolve the deferred request to cancel.
    fixture.resolve(false, Some(result(CANCEL)));
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request after WillRedirectRequest that will cancel the request.
#[test]
fn defer_on_start_and_resolve_after_redirect_to_be_canceled() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Defer on WillRedirectRequest without calling the internal throttle.
    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    // Resolve the deferred request to proceed.
    fixture.expect_will_redirect_request(CANCEL);
    fixture.resolve(true, None);

    // Deferred cancel on the redirect will be resolved.
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// Test a case, the internal throttle asks DEFER on WillStartRequest and resumes
// the request to cancel after WillProcessResponse.
#[test]
fn defer_on_start_and_resolve_to_cancel_after_response() {
    let fixture = Fixture::new();
    // Defer on WillStartRequest.
    // This will be observed as PROCEED in the throttle runner.
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    // Defer on WillProcessResponse without calling the internal throttle.
    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    // Resolve the deferred request to cancel.
    fixture.resolve(false, Some(result(CANCEL)));
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_on_start_and_resolve_after_response_to_be_canceled() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_process_response(CANCEL);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_with_pending() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_redirect_request(DEFER);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_process_response(PROCEED);
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    assert!(!navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_with_pending_and_cancel() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_redirect_request(DEFER);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_process_response(CANCEL);
    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), CANCEL);
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_with_pending_and_resolve_to_cancel() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_redirect_request(DEFER);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    fixture.resolve(false, Some(result(CANCEL)));
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    navigation.ready_to_commit();
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_with_pending_and_defer_response() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_redirect_request(DEFER);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_process_response(PROCEED);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    assert!(!navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_with_pending_and_resolve_response_to_cancel() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_redirect_request(DEFER);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_process_response(CANCEL);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

#[test]
fn defer_with_pending_and_resolve_response_and_cancel() {
    let fixture = Fixture::new();
    fixture.expect_will_start_request(DEFER);
    let navigation = fixture.start_navigation();
    assert!(!navigation.is_deferred());
    assert_eq!(navigation.last_action(), PROCEED);
    fixture.check_expectations();

    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.expect_will_redirect_request(DEFER);
    fixture.resolve(true, None);
    assert!(!navigation.is_deferred());
    fixture.check_expectations();

    navigation.ready_to_commit();
    assert!(navigation.is_deferred());
    fixture.check_expectations();

    fixture.resolve(false, Some(result(CANCEL)));
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    fixture.check_expectations();
}

// The wrapper's name has the client's name after `::`, as the C++ name does.
#[test]
fn get_name_for_logging_has_the_client_name() {
    let fixture = Fixture::new();
    let navigation = navigation_with_callbacks(&fixture, NavigationThrottleCallbacks::default());
    let throttle = navigation.throttle.borrow();
    assert_eq!(
        throttle
            .as_ref()
            .map(|throttle| throttle.get_name_for_logging()),
        Some("ProceedUntilResponseNavigationThrottle::EventMonitorNavigationThrottle")
    );
}

/// Builds a wrapper with `callbacks` set, and hands it to `navigation`.
fn navigation_with_callbacks(
    fixture: &Fixture,
    callbacks: NavigationThrottleCallbacks,
) -> Rc<FakeNavigation> {
    let navigation = Rc::new(FakeNavigation::new());
    let registry: Rc<dyn NavigationThrottleRegistry> = navigation.clone();
    let client = Box::new(EventMonitorClient {
        callbacks: NavigationThrottleCallbacks::default(),
        expectation: Rc::clone(&fixture.expectation),
    });
    let mut throttle = ProceedUntilResponseNavigationThrottle::new(registry, client, None);
    *throttle.callbacks_mut() = callbacks;
    *navigation.throttle.borrow_mut() = Some(Box::new(throttle));
    navigation
}

// A resolved proceed resumes through the wrapper's own resume callback, and
// the registry is not asked. The registry gets the wrapper's name otherwise.
#[test]
fn resume_after_a_resolved_deferral_runs_the_wrapper_resume_callback() {
    let fixture = Fixture::new();
    let resumed = Rc::new(Cell::new(0));
    let resumed_in_callback = Rc::clone(&resumed);
    let resume: Rc<dyn Fn()> =
        Rc::new(move || resumed_in_callback.set(resumed_in_callback.get() + 1));
    let navigation = navigation_with_callbacks(
        &fixture,
        NavigationThrottleCallbacks {
            resume_callback: Some(resume),
            cancel_deferred_navigation_callback: None,
        },
    );
    // Defer on WillStartRequest, then on WillRedirectRequest, which the wrapper
    // exposes. The deferred redirect then proceeds.
    fixture.expect_will_start_request(DEFER);
    navigation.start();
    assert!(!navigation.is_deferred());
    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.expect_will_redirect_request(PROCEED);
    fixture.resolve(true, None);
    assert_eq!(resumed.get(), 1);
    assert_eq!(navigation.seen_name.get(), None);
    assert!(navigation.is_deferred());
    fixture.check_expectations();
}

// A resolved cancel without a wrapper callback goes to the registry with the
// wrapper's full name.
#[test]
fn cancel_after_a_resolved_deferral_is_given_the_wrapper_name() {
    let fixture = Fixture::new();
    let navigation = navigation_with_callbacks(&fixture, NavigationThrottleCallbacks::default());
    fixture.expect_will_start_request(DEFER);
    navigation.start();
    navigation.redirect();
    assert!(navigation.is_deferred());
    fixture.resolve(false, Some(result(CANCEL)));
    assert!(!navigation.is_deferred());
    assert!(navigation.has_failed());
    assert_eq!(
        navigation.seen_name.get(),
        Some("ProceedUntilResponseNavigationThrottle::EventMonitorNavigationThrottle")
    );
    fixture.check_expectations();
}

// A resolved cancel runs the wrapper's cancel callback with the result.
#[test]
fn cancel_after_a_resolved_deferral_runs_the_wrapper_cancel_callback() {
    let fixture = Fixture::new();
    let cancelled = Rc::new(RefCell::new(None));
    let cancelled_in_callback = Rc::clone(&cancelled);
    let cancel: Rc<dyn Fn(ThrottleCheckResult)> =
        Rc::new(move |result| *cancelled_in_callback.borrow_mut() = Some(result.action()));
    let navigation = navigation_with_callbacks(
        &fixture,
        NavigationThrottleCallbacks {
            resume_callback: None,
            cancel_deferred_navigation_callback: Some(cancel),
        },
    );
    fixture.expect_will_start_request(DEFER);
    navigation.start();
    navigation.redirect();
    fixture.resolve(false, Some(result(CANCEL)));
    assert_eq!(*cancelled.borrow(), Some(CANCEL));
    assert_eq!(navigation.seen_name.get(), None);
    fixture.check_expectations();
}
