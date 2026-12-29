// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`CorpMessageChannelStrategy`], ported from
//! `corp_message_channel_strategy_unittest.cc`. There are 13 tests, and each
//! has the same name in snake case.
//!
//! The fake stream opener runs the script of each open attempt in a task that
//! is posted to the queue, as the C++ `StartStream()` does. The scripts run in
//! the queue's time, so `fast_forward_by()` makes the backoff timers fire.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_host_s11::signaling::ftl_services_context::get_backoff_policy;
use remoting_host_s12::message_channel_strategy::{ChannelClosedCallback, MessageChannelStrategy};
use remoting_protocol_s3::messaging_service::{
    ChannelActiveStruct, ChannelOpenStruct, HostOpenChannelMessage, HostOpenChannelResponseStruct,
    PeerMessageStruct, PeerPayload, SignalingAddress as MessagingSignalingAddress, SimpleStruct,
    SystemTestMessage, SystemTestStruct,
};
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_4::signaling_tracker::SignalingTracker;

use super::{CorpMessageChannelStrategy, MessageReceivedCallback, StreamOpener};
use remoting_protocol_s6::message_channel::MessageChannel;

/// `kInactivityTimeout` of the C++ test. The channel open message carries it.
fn inactivity_timeout() -> TimeDelta {
    TimeDelta::from_secs(15)
}

/// The `kTestBackoffInitialDelay` and `kTestBackoffMaxDelay` of the C++ test:
/// the constants of the Compute Engine backoff policy.
fn backoff_initial_delay() -> TimeDelta {
    TimeDelta::from_millis(get_backoff_policy().initial_delay_ms)
}

fn backoff_max_delay() -> TimeDelta {
    TimeDelta::from_millis(get_backoff_policy().maximum_backoff_ms)
}

/// `CreateChannelActiveMessage()`.
fn channel_active_message() -> HostOpenChannelResponseStruct {
    HostOpenChannelResponseStruct {
        message: HostOpenChannelMessage::ChannelActive(ChannelActiveStruct),
    }
}

/// `CreateChannelOpenMessage()`.
fn channel_open_message() -> HostOpenChannelResponseStruct {
    channel_open_message_with_address("fake_jid")
}

/// `CreateChannelOpenMessageWithAddress()`.
fn channel_open_message_with_address(jid: &str) -> HostOpenChannelResponseStruct {
    HostOpenChannelResponseStruct {
        message: HostOpenChannelMessage::ChannelOpen(ChannelOpenStruct {
            channel_lifetime: Some(TimeDelta::from_minutes(15)),
            inactivity_timeout: Some(inactivity_timeout()),
            signaling_address: MessagingSignalingAddress {
                jid: jid.to_string(),
            },
        }),
    }
}

/// `CreatePeerMessage()`: a system test message with a simple payload.
fn peer_message(payload: &str) -> HostOpenChannelResponseStruct {
    HostOpenChannelResponseStruct {
        message: HostOpenChannelMessage::PeerMessage(Box::new(PeerMessageStruct {
            message_id: "42".to_string(),
            payload: PeerPayload::SystemTest(SystemTestStruct {
                test_message: SystemTestMessage::Simple(SimpleStruct {
                    payload: payload.to_string(),
                }),
            }),
        })),
    }
}

/// One open attempt of the stream: the callbacks that the strategy gave.
struct Attempt {
    ready: RefCell<Option<Box<dyn FnOnce()>>>,
    incoming: MessageReceivedCallback,
    closed: RefCell<Option<ChannelClosedCallback>>,
}

impl Attempt {
    /// Runs the `on_channel_ready` callback, once.
    fn ready(&self) {
        let callback = self.ready.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// Passes a response of the stream to the strategy.
    fn incoming(&self, response: HostOpenChannelResponseStruct) {
        (*self.incoming)(Box::new(response));
    }

    /// Closes the stream with `status`, once.
    fn closed(&self, status: &HttpStatus) {
        let callback = self.closed.borrow_mut().take();
        if let Some(callback) = callback {
            callback(status);
        }
    }
}

/// The script that one open attempt runs.
type Script = Rc<dyn Fn(Rc<Attempt>)>;

fn script(f: impl Fn(Rc<Attempt>) + 'static) -> Script {
    Rc::new(f)
}

/// `StartStream()`: the fake stream opener.
struct FakeOpener {
    queue: TaskQueue,
    scripts: RefCell<Vec<Script>>,
    /// Whether the last script runs for every attempt past the end of the list.
    repeat_last: Cell<bool>,
    opened: Cell<usize>,
    /// The destroyed flag of each stream, in the order the streams were made.
    /// A flag is set when the stream object is dropped, which is how the C++
    /// test checks that the old stream was destroyed.
    streams: RefCell<Vec<Rc<Cell<bool>>>>,
}

impl FakeOpener {
    fn open(
        &self,
        ready: Box<dyn FnOnce()>,
        incoming: MessageReceivedCallback,
        closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest> {
        let index = self.opened.get();
        self.opened.set(index + 1);
        let script = {
            let scripts = self.scripts.borrow();
            match scripts.get(index) {
                Some(script) => script.clone(),
                None if self.repeat_last.get() => match scripts.last() {
                    Some(script) => script.clone(),
                    None => panic!("no script for open attempt {index}"),
                },
                None => panic!("unexpected open attempt {index}"),
            }
        };
        let attempt = Rc::new(Attempt {
            ready: RefCell::new(Some(ready)),
            incoming,
            closed: RefCell::new(Some(closed)),
        });
        self.queue.post(move || script(attempt));

        let destroyed = Rc::new(Cell::new(false));
        self.streams.borrow_mut().push(destroyed.clone());
        Box::new(ScopedProtobufHttpRequest::new(Box::new(move || {
            destroyed.set(true)
        })))
    }
}

/// `MockSignalingTracker`: counts the calls of `OnSignalingActive()`.
struct FakeSignalingTracker {
    calls: Rc<Cell<u32>>,
}

impl SignalingTracker for FakeSignalingTracker {
    fn on_signaling_active(&mut self) {
        self.calls.set(self.calls.get() + 1);
    }
}

/// `CorpMessageChannelStrategyTest`.
struct Fixture {
    queue: TaskQueue,
    opener: Rc<FakeOpener>,
    channel: Rc<MessageChannel>,
    tracker_calls: Rc<Cell<u32>>,
    incoming_payloads: Rc<RefCell<Vec<String>>>,
    address_changes: Rc<RefCell<Vec<String>>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let opener = Rc::new(FakeOpener {
            queue: queue.clone(),
            scripts: RefCell::new(Vec::new()),
            repeat_last: Cell::new(false),
            opened: Cell::new(0),
            streams: RefCell::new(Vec::new()),
        });
        let tracker_calls = Rc::new(Cell::new(0));
        let incoming_payloads = Rc::new(RefCell::new(Vec::new()));
        let address_changes = Rc::new(RefCell::new(Vec::new()));

        let opener_for_strategy = opener.clone();
        let stream_opener: StreamOpener = Rc::new(move |ready, incoming, closed| {
            opener_for_strategy.open(ready, incoming, closed)
        });
        let payloads = incoming_payloads.clone();
        let addresses = address_changes.clone();
        let mut strategy = CorpMessageChannelStrategy::new();
        strategy.initialize(
            stream_opener,
            Rc::new(move |message: &PeerMessageStruct| {
                if let PeerPayload::SystemTest(SystemTestStruct {
                    test_message: SystemTestMessage::Simple(simple),
                }) = &message.payload
                {
                    payloads.borrow_mut().push(simple.payload.clone());
                }
            }),
            Rc::new(move |address: &SignalingAddress| {
                addresses.borrow_mut().push(address.id().to_string());
            }),
        );

        let tracker: Rc<RefCell<dyn SignalingTracker>> =
            Rc::new(RefCell::new(FakeSignalingTracker {
                calls: tracker_calls.clone(),
            }));
        let channel = Rc::new(MessageChannel::new(
            Box::new(strategy) as Box<dyn MessageChannelStrategy>,
            Some(tracker),
            queue.clone(),
        ));
        Self {
            queue,
            opener,
            channel,
            tracker_calls,
            incoming_payloads,
            address_changes,
        }
    }

    /// Sets the scripts of the open attempts, in order.
    fn set_scripts(&self, scripts: Vec<Script>, repeat_last: bool) {
        *self.opener.scripts.borrow_mut() = scripts;
        self.opener.repeat_last.set(repeat_last);
    }
}

/// `GetRetryFailureCount()`.
fn retry_failure_count(channel: &MessageChannel) -> i32 {
    channel.with_reconnect_retry_backoff_for_testing(|backoff| backoff.failure_count())
}

/// `GetTimeUntilRetry()`.
fn time_until_retry(channel: &MessageChannel) -> TimeDelta {
    channel.with_reconnect_retry_backoff_for_testing(|backoff| backoff.get_time_until_release())
}

/// `ASSERT_NEAR(expected, actual, 0.5)` in seconds.
fn assert_near_seconds(expected: TimeDelta, actual: TimeDelta) {
    let diff = (expected.in_micros() - actual.in_micros()).abs();
    assert!(
        diff < 500_000,
        "expected about {:?}, got {:?}",
        expected,
        actual
    );
}

/// A flag that a callback sets, so that the test can check it ran.
fn flag() -> Rc<Cell<bool>> {
    Rc::new(Cell::new(false))
}

fn not_reached_closed() -> ChannelClosedCallback {
    Box::new(|status: &HttpStatus| panic!("closed with {}", status.error_code().0))
}

fn not_reached_ready() -> Box<dyn FnOnce()> {
    Box::new(|| panic!("ready callback not expected"))
}

#[test]
fn test_start_receiving_messages_stopped_immediately() {
    let f = Fixture::new();
    let channel = f.channel.clone();
    f.set_scripts(
        vec![script(move |_attempt| channel.stop_receiving_messages())],
        false,
    );
    f.channel
        .start_receiving_messages(not_reached_ready(), not_reached_closed());
    f.queue.run_until_idle();
    assert!(!f.channel.is_receiving_messages());
}

#[test]
fn test_start_receiving_messages_not_authenticated() {
    let f = Fixture::new();
    let done = flag();
    f.set_scripts(
        vec![script(|attempt| {
            attempt.closed(&HttpStatus::new(Code::UNAUTHENTICATED, String::new()));
        })],
        false,
    );
    let done_in_callback = done.clone();
    f.channel.start_receiving_messages(
        not_reached_ready(),
        Box::new(move |status: &HttpStatus| {
            assert_eq!(status.error_code(), Code::UNAUTHENTICATED);
            done_in_callback.set(true);
        }),
    );
    f.queue.run_until_idle();
    assert!(done.get());
}

#[test]
fn test_start_receiving_messages_stream_started() {
    let f = Fixture::new();
    let done = flag();
    f.set_scripts(
        vec![script(|attempt| {
            attempt.incoming(channel_open_message());
            attempt.ready();
        })],
        false,
    );
    let done_in_callback = done.clone();
    f.channel.start_receiving_messages(
        Box::new(move || done_in_callback.set(true)),
        not_reached_closed(),
    );
    f.queue.run_until_idle();
    assert!(done.get());
    assert_eq!(f.tracker_calls.get(), 1);
}

#[test]
fn test_start_receiving_messages_recoverable_stream_error() {
    let f = Fixture::new();
    let queue = f.queue.clone();
    let channel = f.channel.clone();
    let channel_for_second = f.channel.clone();
    let opener_for_second = f.opener.clone();
    let done = flag();
    let done_in_second = done.clone();
    f.set_scripts(
        vec![
            script(move |attempt| {
                // The first open attempt fails with UNAVAILABLE.
                assert_eq!(retry_failure_count(&channel), 0);
                attempt.closed(&HttpStatus::new(Code::UNAVAILABLE, String::new()));
                assert_eq!(retry_failure_count(&channel), 1);
                assert_near_seconds(backoff_initial_delay(), time_until_retry(&channel));
                // This makes the channel reopen the stream.
                queue.fast_forward_by(time_until_retry(&channel));
            }),
            script(move |attempt| {
                // The second attempt succeeds, and the old stream is gone.
                assert!(opener_for_second.streams.borrow()[0].get());
                attempt.incoming(channel_open_message());
                attempt.ready();
                assert_eq!(retry_failure_count(&channel_for_second), 0);
                done_in_second.set(true);
            }),
        ],
        false,
    );
    let ready_flag = flag();
    let ready_in_callback = ready_flag.clone();
    f.channel.start_receiving_messages(
        Box::new(move || ready_in_callback.set(true)),
        not_reached_closed(),
    );
    f.queue.run_until_idle();
    assert!(ready_flag.get());
    assert!(done.get());
}

#[test]
fn test_start_receiving_messages_multiple_calls() {
    let f = Fixture::new();
    let ready_count = Rc::new(Cell::new(0));
    f.set_scripts(
        vec![script(|attempt| {
            attempt.incoming(channel_open_message());
            attempt.ready();
        })],
        false,
    );
    for _ in 0..3 {
        let ready_count = ready_count.clone();
        f.channel.start_receiving_messages(
            Box::new(move || ready_count.set(ready_count.get() + 1)),
            not_reached_closed(),
        );
    }
    f.queue.run_until_idle();
    assert_eq!(ready_count.get(), 3);
    assert_eq!(f.tracker_calls.get(), 1);
}

#[test]
fn streams_two_messages() {
    let f = Fixture::new();
    let done = flag();
    f.set_scripts(
        vec![script(|attempt| {
            attempt.incoming(channel_open_message());
            attempt.ready();
            attempt.incoming(peer_message("msg_1_payload"));
            attempt.incoming(peer_message("msg_2_payload"));
            attempt.closed(&HttpStatus::new(Code::CANCELLED, "Cancelled".to_string()));
        })],
        false,
    );
    let done_in_callback = done.clone();
    f.channel.start_receiving_messages(
        Box::new(|| {}),
        Box::new(move |status: &HttpStatus| {
            assert_eq!(status.error_code(), Code::CANCELLED);
            done_in_callback.set(true);
        }),
    );
    f.queue.run_until_idle();
    assert!(done.get());
    assert_eq!(f.tracker_calls.get(), 1);
    assert_eq!(
        *f.incoming_payloads.borrow(),
        vec!["msg_1_payload".to_string(), "msg_2_payload".to_string()]
    );
}

#[test]
fn received_one_keep_alive_on_signaling_active_twice() {
    let f = Fixture::new();
    f.set_scripts(
        vec![script(|attempt| {
            attempt.incoming(channel_open_message());
            attempt.ready();
            attempt.incoming(channel_active_message());
        })],
        false,
    );
    f.channel
        .start_receiving_messages(Box::new(|| {}), not_reached_closed());
    f.queue.run_until_idle();
    assert_eq!(f.tracker_calls.get(), 2);
}

#[test]
fn no_keep_alive_within_timeout_resets_stream() {
    let f = Fixture::new();
    let queue = f.queue.clone();
    let channel = f.channel.clone();
    let channel_for_second = f.channel.clone();
    let opener_for_second = f.opener.clone();
    let done = flag();
    let done_in_second = done.clone();
    f.set_scripts(
        vec![
            script(move |attempt| {
                attempt.incoming(channel_open_message());
                attempt.ready();
                // No message arrives within the inactivity timeout.
                queue.fast_forward_by(inactivity_timeout());
                assert_eq!(retry_failure_count(&channel), 1);
                assert_near_seconds(backoff_initial_delay(), time_until_retry(&channel));
                // This makes the channel reopen the stream.
                queue.fast_forward_by(time_until_retry(&channel));
            }),
            script(move |attempt| {
                // The stream is reopened, and the old one is gone.
                assert!(opener_for_second.streams.borrow()[0].get());
                attempt.incoming(channel_open_message());
                attempt.ready();
                assert_eq!(retry_failure_count(&channel_for_second), 0);
                done_in_second.set(true);
            }),
        ],
        false,
    );
    f.channel
        .start_receiving_messages(Box::new(|| {}), not_reached_closed());
    f.queue.run_until_idle();
    assert!(done.get());
    assert_eq!(f.tracker_calls.get(), 2);
}

#[test]
fn server_closes_stream_resets_stream() {
    let f = Fixture::new();
    let channel_for_second = f.channel.clone();
    let opener_for_second = f.opener.clone();
    let done = flag();
    let done_in_second = done.clone();
    f.set_scripts(
        vec![
            script(|attempt| {
                attempt.incoming(channel_open_message());
                attempt.ready();
                // The server closes the stream with OK.
                attempt.closed(HttpStatus::ok_instance());
            }),
            script(move |attempt| {
                // The stream is reopened, and the old one is gone.
                assert!(opener_for_second.streams.borrow()[0].get());
                attempt.ready();
                assert_eq!(retry_failure_count(&channel_for_second), 0);
                done_in_second.set(true);
            }),
        ],
        false,
    );
    f.channel
        .start_receiving_messages(Box::new(|| {}), not_reached_closed());
    f.queue.run_until_idle();
    assert!(done.get());
    assert_eq!(f.tracker_calls.get(), 2);
}

#[test]
fn timeout_increases_to_maximum() {
    let f = Fixture::new();
    let queue = f.queue.clone();
    let channel = f.channel.clone();
    let failure_count = Rc::new(Cell::new(0));
    let hitting_max_delay_count = Rc::new(Cell::new(0));
    let failure_count_in_script = failure_count.clone();
    let hitting_in_script = hitting_max_delay_count.clone();
    let done = flag();
    let done_in_script = done.clone();
    f.set_scripts(
        vec![script(move |attempt| {
            // Stop once the delay has been near the maximum three times.
            if hitting_in_script.get() == 3 {
                attempt.incoming(channel_open_message());
                attempt.ready();
                assert_eq!(retry_failure_count(&channel), 0);
                done_in_script.set(true);
                return;
            }
            // Otherwise send UNAVAILABLE to reset the stream.
            attempt.closed(&HttpStatus::new(Code::UNAVAILABLE, String::new()));
            let new_failure_count = retry_failure_count(&channel);
            assert!(failure_count_in_script.get() < new_failure_count);
            failure_count_in_script.set(new_failure_count);
            let retry_delay = time_until_retry(&channel);
            let max_delay_diff = retry_delay - backoff_max_delay();
            // Adjust for the jitter of the backoff.
            if max_delay_diff.in_micros().abs() < 500_000 {
                hitting_in_script.set(hitting_in_script.get() + 1);
            }
            // This tail-recursively calls the stream opener.
            queue.fast_forward_by(retry_delay);
        })],
        true,
    );
    f.channel
        .start_receiving_messages(Box::new(|| {}), not_reached_closed());
    f.queue.run_until_idle();
    assert!(done.get());
}

#[test]
fn start_stream_fails_with_unrecoverable_error_and_retry_timeout_applied() {
    let f = Fixture::new();
    let channel = f.channel.clone();
    let channel_for_second = f.channel.clone();
    let channel_for_closed = f.channel.clone();
    let done = flag();
    let done_in_closed = done.clone();
    let done_in_second = done.clone();
    f.set_scripts(
        vec![
            script(move |attempt| {
                // The first open attempt fails with UNAUTHENTICATED.
                assert_eq!(retry_failure_count(&channel), 0);
                attempt.closed(&HttpStatus::new(Code::UNAUTHENTICATED, String::new()));
                assert_eq!(retry_failure_count(&channel), 1);
                assert_near_seconds(backoff_initial_delay(), time_until_retry(&channel));
            }),
            script(move |attempt| {
                // The second attempt succeeds, after the backoff of the first.
                assert_eq!(retry_failure_count(&channel_for_second), 1);
                attempt.incoming(channel_open_message());
                attempt.ready();
                assert_eq!(retry_failure_count(&channel_for_second), 0);
                done_in_second.set(true);
            }),
        ],
        false,
    );
    f.channel.start_receiving_messages(
        Box::new(|| {}),
        Box::new(move |status: &HttpStatus| {
            assert_eq!(status.error_code(), Code::UNAUTHENTICATED);
            // Start again from the closed callback, as the C++ test does.
            channel_for_closed.start_receiving_messages(
                Box::new(move || done_in_closed.set(true)),
                not_reached_closed(),
            );
        }),
    );
    f.queue.run_until_idle();
    // The restart in the closed callback waits for the backoff, which is at
    // most the initial delay. The inactivity timeout must not fire yet.
    f.queue.fast_forward_by(TimeDelta::from_millis(1500));
    assert!(done.get());
}

#[test]
fn signaling_address_changed_called_once_for_same_address() {
    let f = Fixture::new();
    let address = "user@corp.google.com/chromoting_123";
    f.set_scripts(
        vec![script(move |attempt| {
            attempt.incoming(channel_open_message_with_address(address));
            attempt.incoming(channel_open_message_with_address(address));
            attempt.ready();
        })],
        false,
    );
    f.channel
        .start_receiving_messages(Box::new(|| {}), not_reached_closed());
    f.queue.run_until_idle();
    assert_eq!(*f.address_changes.borrow(), vec![address.to_string()]);
}

#[test]
fn signaling_address_changed_called_when_address_changes() {
    let f = Fixture::new();
    let address1 = "user@corp.google.com/chromoting_123";
    let address2 = "user@corp.google.com/chromoting_456";
    f.set_scripts(
        vec![script(move |attempt| {
            attempt.incoming(channel_open_message_with_address(address1));
            attempt.incoming(channel_open_message_with_address(address2));
            attempt.incoming(channel_open_message_with_address(address2));
            attempt.incoming(channel_open_message_with_address(address1));
            attempt.ready();
        })],
        false,
    );
    f.channel
        .start_receiving_messages(Box::new(|| {}), not_reached_closed());
    f.queue.run_until_idle();
    assert_eq!(
        *f.address_changes.borrow(),
        vec![
            address1.to_string(),
            address2.to_string(),
            address1.to_string(),
        ]
    );
}
