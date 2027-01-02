// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `email_one_time_token_fetch_coordinator`, with the inputs and
//! expected values of `email_one_time_token_fetch_coordinator_unittest.cc`.
//!
//! The C++ test `LogsBase64UrlEncodedMessageReference` is not ported as written:
//! its reference is binary (`"\xFF\xFE\x80\x01"`), and the reference of the
//! notification is a `String`. See `log_encodes_message_reference_as_base64url`
//! for the encoding check with a text reference.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};
use components_user_education_s2::one_time_token_backend_notification::{
    EncryptedMessageReference, OneTimeTokenBackendNotification,
};
use components_user_education_s2::one_time_token_log_sink::OneTimeTokenLogSink;

use crate::email_one_time_token_fetch_coordinator::{
    Delegate, EmailOneTimeTokenFetchCoordinator, QUEUE_LATENCY_HISTOGRAM, QUEUE_SIZE_HISTOGRAM,
};

/// The delegate of the tests: it records each call, and has an optional log sink.
#[derive(Default)]
struct MockDelegate {
    calls: RefCell<Vec<(String, TimeTicks)>>,
    log_sink: Option<OneTimeTokenLogSink>,
}

impl MockDelegate {
    /// The references of the calls, in order.
    fn references(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .map(|(reference, _)| reference.clone())
            .collect()
    }
}

impl Delegate for MockDelegate {
    fn on_can_send_network_request(
        &self,
        notification: &OneTimeTokenBackendNotification,
        trigger_time: TimeTicks,
    ) {
        self.calls.borrow_mut().push((
            notification.encrypted_message_reference.0.clone(),
            trigger_time,
        ));
    }

    fn get_log_sink(&self) -> Option<&OneTimeTokenLogSink> {
        self.log_sink.as_ref()
    }
}

fn notification(reference: &str) -> OneTimeTokenBackendNotification {
    OneTimeTokenBackendNotification {
        encrypted_message_reference: EncryptedMessageReference(reference.to_string()),
        ..Default::default()
    }
}

const QUEUE_SIZE: &str = QUEUE_SIZE_HISTOGRAM;
const QUEUE_LATENCY: &str = QUEUE_LATENCY_HISTOGRAM;

#[test]
fn signal_network_request_needed() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        histograms.clone(),
    );
    coordinator.signal_network_request_needed(&notification("test_reference"));
    assert_eq!(delegate.references(), vec!["test_reference"]);
    assert_eq!(histograms.samples(QUEUE_SIZE), vec![1]);
}

#[test]
fn enforces_concurrency_limit() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        histograms.clone(),
    );
    let notifications: Vec<_> = ["ref1", "ref2", "ref3", "ref4", "ref5"]
        .iter()
        .map(|reference| notification(reference))
        .collect();
    // Only the first 3 are allowed immediately, as kMaxConcurrentRequests is 3.
    for n in &notifications {
        coordinator.signal_network_request_needed(n);
    }
    assert_eq!(delegate.references(), vec!["ref1", "ref2", "ref3"]);
    // QueueSize is recorded after push_back and before ProcessQueue.
    // Notifications 1-4 are recorded with a queue of size 1, and notification 5
    // with a queue of size 2 (it follows notification 4).
    assert_eq!(histograms.count(QUEUE_SIZE, 1), 4);
    assert_eq!(histograms.count(QUEUE_SIZE, 2), 1);
}

#[test]
fn de_duplicates_incoming_tickles() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        histograms.clone(),
    );
    let n = notification("test_reference");
    // Only one request lifecycle starts even if multiple tickles arrive.
    coordinator.signal_network_request_needed(&n);
    coordinator.signal_network_request_needed(&n);
    coordinator.signal_network_request_needed(&n);
    assert_eq!(delegate.references(), vec!["test_reference"]);
    // The histogram is recorded only once, for the non-duplicate request.
    assert_eq!(histograms.samples(QUEUE_SIZE), vec![1]);
}

#[test]
fn de_duplicates_incoming_tickles_with_different_timestamps() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let coordinator =
        EmailOneTimeTokenFetchCoordinator::new(&delegate, Rc::new(clock.clone()), histograms);
    let notification1 = OneTimeTokenBackendNotification {
        otp_created_timestamp: chromium_base::time::Time::from_time_t(100),
        email_received_timestamp: chromium_base::time::Time::from_time_t(100),
        email_delivered_timestamp: chromium_base::time::Time::from_time_t(100),
        notification_sent_timestamp: chromium_base::time::Time::from_time_t(100),
        notification_received_timestamp: chromium_base::time::Time::from_time_t(100),
        notification_received_timeticks: clock.now_ticks(),
        ..notification("test_reference")
    };
    let notification2 = OneTimeTokenBackendNotification {
        otp_created_timestamp: chromium_base::time::Time::from_time_t(200),
        email_received_timestamp: chromium_base::time::Time::from_time_t(200),
        email_delivered_timestamp: chromium_base::time::Time::from_time_t(200),
        notification_sent_timestamp: chromium_base::time::Time::from_time_t(200),
        notification_received_timestamp: chromium_base::time::Time::from_time_t(200),
        notification_received_timeticks: clock.now_ticks(),
        ..notification("test_reference")
    };
    // Only one request lifecycle starts.
    coordinator.signal_network_request_needed(&notification1);
    coordinator.signal_network_request_needed(&notification2);
    assert_eq!(delegate.references(), vec!["test_reference"]);
}

#[test]
fn processes_queue_on_completion() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        Histograms::default(),
    );
    let n1 = notification("ref1");
    coordinator.signal_network_request_needed(&n1);
    coordinator.signal_network_request_needed(&notification("ref2"));
    coordinator.signal_network_request_needed(&notification("ref3"));
    coordinator.signal_network_request_needed(&notification("ref4"));
    assert_eq!(delegate.references(), vec!["ref1", "ref2", "ref3"]);
    // Finishing notification1 triggers notification4.
    coordinator.inform_of_network_request_finished(&n1);
    assert_eq!(delegate.references(), vec!["ref1", "ref2", "ref3", "ref4"]);
}

#[test]
fn de_duplicates_pending_requests() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        Histograms::default(),
    );
    let n1 = notification("ref1");
    coordinator.signal_network_request_needed(&n1);
    coordinator.signal_network_request_needed(&notification("ref2"));
    coordinator.signal_network_request_needed(&notification("ref3"));
    // notification4 is now pending.
    coordinator.signal_network_request_needed(&notification("ref4"));
    // Signal notification4 again. It is still de-duplicated.
    coordinator.signal_network_request_needed(&notification("ref4"));
    coordinator.inform_of_network_request_finished(&n1);
    // Finishing notification1 triggers notification4 only once.
    assert_eq!(delegate.references(), vec!["ref1", "ref2", "ref3", "ref4"]);
}

#[test]
fn records_queue_latency() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        histograms.clone(),
    );
    let n1 = notification("ref1");
    // Max concurrent requests is 3. The first 3 are dispatched immediately.
    coordinator.signal_network_request_needed(&n1);
    coordinator.signal_network_request_needed(&notification("ref2"));
    coordinator.signal_network_request_needed(&notification("ref3"));
    // The 4th notification is queued.
    let entry_time = clock.now_ticks();
    coordinator.signal_network_request_needed(&notification("ref4"));
    // The notification waits in the queue for 500ms.
    clock.advance(TimeDelta::from_millis(500));
    // Finish the first request to free up a slot for the 4th.
    coordinator.inform_of_network_request_finished(&n1);
    let calls = delegate.calls.borrow();
    let (reference, trigger_time) = calls.last().expect("a fourth call");
    assert_eq!(reference, "ref4");
    assert_eq!(*trigger_time, entry_time);
    drop(calls);
    // The histogram has the exact latency.
    assert_eq!(histograms.count(QUEUE_LATENCY, 500), 1);
    assert_eq!(histograms.total(QUEUE_LATENCY), 4);
}

#[test]
fn has_pending_requests() {
    let delegate = MockDelegate::default();
    let clock = TestClock::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        Histograms::default(),
    );
    assert!(!coordinator.has_pending_requests());
    let n = notification("ref1");
    coordinator.signal_network_request_needed(&n);
    assert!(coordinator.has_pending_requests());
    coordinator.inform_of_network_request_finished(&n);
    assert!(!coordinator.has_pending_requests());
}

#[test]
fn log_encodes_message_reference_as_base64url() {
    let mut delegate = MockDelegate::default();
    let sink = OneTimeTokenLogSink::default();
    let messages: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let messages_in_handler = Rc::clone(&messages);
    let _subscription = sink.add_log_handler(move |msg: &str| {
        messages_in_handler.borrow_mut().push(msg.to_string());
    });
    delegate.log_sink = Some(sink);
    let clock = TestClock::default();
    let coordinator = EmailOneTimeTokenFetchCoordinator::new(
        &delegate,
        Rc::new(clock.clone()),
        Histograms::default(),
    );

    // The text reference "test" has the base64url encoding "dGVzdA==" with padding.
    let active = notification("test");
    coordinator.signal_network_request_needed(&active);
    // Trigger the duplicate active request log.
    coordinator.signal_network_request_needed(&active);
    // Fill the remaining active slots, so the next notification stays pending.
    coordinator.signal_network_request_needed(&notification("ref2"));
    coordinator.signal_network_request_needed(&notification("ref3"));
    let pending = notification("pending");
    coordinator.signal_network_request_needed(&pending);
    // Trigger the duplicate pending request log.
    coordinator.signal_network_request_needed(&pending);

    let messages = messages.borrow();
    assert!(messages
        .iter()
        .any(|m| m.contains("message_reference: dGVzdA==")));
    assert!(messages
        .iter()
        .any(|m| m.contains("active request: dGVzdA==")));
    assert!(messages
        .iter()
        .any(|m| m.contains("pending request: cGVuZGluZw==")));
    assert_eq!(delegate.references().len(), 3);
}
