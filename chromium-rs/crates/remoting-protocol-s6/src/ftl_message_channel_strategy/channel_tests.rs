// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `TEST_F` cases of
//! `remoting/signaling/ftl_message_channel_strategy_unittest.cc`.
//!
//! Each test drives a [`MessageChannel`] with an [`FtlMessageChannelStrategy`].
//! The stream opener is a fake, which posts each open to the mock-time queue, as
//! the C++ `StartStream` posts its callback. The fake stream is alive until the
//! channel drops it, as the C++ `WeakPtr` to the fake stream is.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{RunLoop, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
    InboxMessage, ReceiveMessagesResponse, ReceiveMessagesResponse_BodyOneof,
    ReceiveMessagesResponse_Pong,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_host_s12::message_channel_strategy::ChannelClosedCallback;
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_signaling_4::signaling_tracker::SignalingTracker;

use super::{
    FtlMessageChannelStrategy, MessageCallback, MessageReceivedCallback, StreamOpener,
    K_PONG_TIMEOUT,
};
use crate::message_channel::MessageChannel;

/// `FtlServicesContext::kBackoffInitialDelay` and `kBackoffMaxDelay`.
const BACKOFF_INITIAL_DELAY_MS: i64 = 1000;
const BACKOFF_MAX_DELAY_MS: i64 = 60_000;

/// `FtlServicesContext::kBackoffInitialDelay`, in seconds.
const BACKOFF_INITIAL_DELAY_SECS: f64 = BACKOFF_INITIAL_DELAY_MS as f64 / 1000.0;

/// What a scripted open does with its callbacks: the index of the open, and
/// the callbacks. The script runs as a posted task.
type OpenScript = Rc<dyn Fn(&Ctx, usize, Opened)>;

/// The callbacks that the channel gave to one call of the stream opener.
struct Opened {
    on_ready: Box<dyn FnOnce()>,
    on_message: MessageReceivedCallback,
    on_closed: ChannelClosedCallback,
}

/// What the scripted stream openers can reach: the queue, the channel, and the
/// liveness flag of each fake stream, in the order that they were opened.
#[derive(Clone)]
struct Ctx {
    queue: TaskQueue,
    channel: Rc<RefCell<Weak<MessageChannel>>>,
    alive: Rc<RefCell<Vec<Rc<Cell<bool>>>>>,
}

impl Ctx {
    fn channel(&self) -> Rc<MessageChannel> {
        self.channel
            .borrow()
            .upgrade()
            .expect("the channel is alive during the test")
    }

    /// `GetRetryFailureCount()`.
    fn failure_count(&self) -> i32 {
        self.channel()
            .with_reconnect_retry_backoff_for_testing(|backoff| backoff.failure_count())
    }

    /// `GetTimeUntilRetry()`.
    fn time_until_retry(&self) -> TimeDelta {
        self.channel()
            .with_reconnect_retry_backoff_for_testing(|backoff| backoff.get_time_until_release())
    }

    /// The number of times that the stream opener was called.
    fn opened_count(&self) -> usize {
        self.alive.borrow().len()
    }

    /// `ASSERT_FALSE(old_stream)`: true when the stream at `index` is destroyed.
    fn stream_closed(&self, index: usize) -> bool {
        !self.alive.borrow()[index].get()
    }

    /// `task_environment_.FastForwardBy()`.
    fn fast_forward_by(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }
}

/// `MockSignalingTracker`: counts the calls, and runs `on_active` with the count.
struct CountingTracker {
    calls: Rc<Cell<u32>>,
    on_active: Rc<dyn Fn(u32)>,
}

impl SignalingTracker for CountingTracker {
    fn on_signaling_active(&mut self) {
        let count = self.calls.get() + 1;
        self.calls.set(count);
        (self.on_active)(count);
    }
}

/// `NotReachedClosure()`.
fn not_reached() -> Box<dyn FnOnce()> {
    Box::new(|| panic!("NOTREACHED: the stream ready callback ran"))
}

/// `NotReachedStatusCallback()`.
fn not_reached_status() -> ChannelClosedCallback {
    Box::new(|status: &HttpStatus| {
        panic!(
            "NOTREACHED: the stream closed with status code {}",
            status.error_code().0
        )
    })
}

/// `CheckStatusThenQuitRunLoopCallback()`.
fn check_status_then_quit(expected: Code, quit: impl Fn() + 'static) -> ChannelClosedCallback {
    Box::new(move |status: &HttpStatus| {
        assert_eq!(status.error_code(), expected, "incorrect status code");
        quit();
    })
}

fn inbox_response(message_id: &str) -> Box<ReceiveMessagesResponse> {
    Box::new(ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::InboxMessage(
            InboxMessage {
                message_id: message_id.to_string(),
                ..Default::default()
            },
        )),
        ..Default::default()
    })
}

fn pong_response() -> Box<ReceiveMessagesResponse> {
    Box::new(ReceiveMessagesResponse {
        body: Some(ReceiveMessagesResponse_BodyOneof::Pong(
            ReceiveMessagesResponse_Pong::default(),
        )),
        ..Default::default()
    })
}

/// `StartStream()`: the stream opener of the tests. Each open gets the index
/// of the open, and the callbacks. The script runs as a posted task.
fn fake_opener(ctx: Ctx, script: OpenScript) -> StreamOpener {
    let opens = Rc::new(Cell::new(0usize));
    Rc::new(move |on_ready, on_message, on_closed| {
        let index = opens.get();
        opens.set(index + 1);
        let alive = Rc::new(Cell::new(true));
        ctx.alive.borrow_mut().push(alive.clone());
        let script = script.clone();
        let task_ctx = ctx.clone();
        let opened = Opened {
            on_ready,
            on_message,
            on_closed,
        };
        ctx.queue.post(move || script(&task_ctx, index, opened));
        Box::new(ScopedProtobufHttpRequest::new(Box::new(move || {
            alive.set(false)
        })))
    })
}

/// The test fixture: a channel with the fake opener and the fake tracker.
struct Harness {
    ctx: Ctx,
    channel: Rc<MessageChannel>,
    tracker_calls: Rc<Cell<u32>>,
}

/// `FtlMessageChannelStrategyTest::SetUp()`. `on_active` runs with the count
/// of the signaling-active calls, and `on_incoming` with each inbox message.
fn setup(
    script: impl Fn(&Ctx, usize, Opened) + 'static,
    on_incoming: MessageCallback,
    on_active: Rc<dyn Fn(u32)>,
) -> Harness {
    let queue = TaskQueue::default();
    let ctx = Ctx {
        queue: queue.clone(),
        channel: Rc::new(RefCell::new(Weak::new())),
        alive: Rc::new(RefCell::new(Vec::new())),
    };
    let mut strategy = FtlMessageChannelStrategy::new();
    strategy.initialize(fake_opener(ctx.clone(), Rc::new(script)), on_incoming);
    let tracker_calls = Rc::new(Cell::new(0));
    let tracker: Rc<RefCell<dyn SignalingTracker>> = Rc::new(RefCell::new(CountingTracker {
        calls: tracker_calls.clone(),
        on_active,
    }));
    let channel = Rc::new(MessageChannel::new(
        Box::new(strategy),
        Some(tracker),
        queue,
    ));
    *ctx.channel.borrow_mut() = Rc::downgrade(&channel);
    Harness {
        ctx,
        channel,
        tracker_calls,
    }
}

/// A callback for the incoming messages that does nothing.
fn ignore_messages() -> MessageCallback {
    Rc::new(|_: &InboxMessage| {})
}

/// An `on_active` that does nothing.
fn ignore_active() -> Rc<dyn Fn(u32)> {
    Rc::new(|_: u32| {})
}

/// `TestStartReceivingMessages_StoppedImmediately`.
#[test]
fn test_start_receiving_messages_stopped_immediately() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        move |ctx, _index, _opened| {
            ctx.channel().stop_receiving_messages();
            quit();
        },
        ignore_messages(),
        ignore_active(),
    );

    harness
        .channel
        .start_receiving_messages(not_reached(), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 1);
    assert_eq!(harness.tracker_calls.get(), 0);
}

/// `TestStartReceivingMessages_NotAuthenticated`.
#[test]
fn test_start_receiving_messages_not_authenticated() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        |_ctx, _index, opened| {
            let status = HttpStatus::new(Code::UNAUTHENTICATED, String::new());
            (opened.on_closed)(&status);
        },
        ignore_messages(),
        ignore_active(),
    );

    harness.channel.start_receiving_messages(
        not_reached(),
        check_status_then_quit(Code::UNAUTHENTICATED, quit),
    );

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 1);
    assert_eq!(harness.tracker_calls.get(), 0);
}

/// `TestStartReceivingMessages_StreamStarted`.
#[test]
fn test_start_receiving_messages_stream_started() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        |_ctx, _index, opened| (opened.on_ready)(),
        ignore_messages(),
        ignore_active(),
    );

    harness
        .channel
        .start_receiving_messages(Box::new(quit), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 1);
    assert_eq!(harness.tracker_calls.get(), 1);
}

/// `TestStartReceivingMessages_RecoverableStreamError`.
#[test]
fn test_start_receiving_messages_recoverable_stream_error() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        move |ctx, index, opened| {
            if index == 0 {
                // The first open attempt fails with UNAVAILABLE.
                assert_eq!(ctx.failure_count(), 0);
                let status = HttpStatus::new(Code::UNAVAILABLE, String::new());
                (opened.on_closed)(&status);
                assert_eq!(ctx.failure_count(), 1);
                assert!(
                    (BACKOFF_INITIAL_DELAY_SECS - ctx.time_until_retry().in_secs_f64()).abs()
                        <= 0.5
                );
                // This makes the channel reopen the stream.
                ctx.fast_forward_by(ctx.time_until_retry());
            } else {
                // The second open attempt succeeds. The old stream is closed.
                assert!(ctx.stream_closed(0));
                (opened.on_ready)();
                assert_eq!(ctx.failure_count(), 0);
            }
        },
        ignore_messages(),
        ignore_active(),
    );

    harness
        .channel
        .start_receiving_messages(Box::new(quit), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 2);
    assert_eq!(harness.tracker_calls.get(), 1);
}

/// `TestStartReceivingMessages_MultipleCalls`: the ready callback of each of
/// the three calls runs once, and the stream starts once.
#[test]
fn test_start_receiving_messages_multiple_calls() {
    let run_loop = RunLoop::default();
    let quit: Rc<dyn Fn()> = Rc::new(run_loop.quit_closure());
    let harness = setup(
        |_ctx, _index, opened| (opened.on_ready)(),
        ignore_messages(),
        ignore_active(),
    );
    let ready_count = Rc::new(Cell::new(0));
    let make_ready = || {
        let count = ready_count.clone();
        let quit = quit.clone();
        Box::new(move || {
            count.set(count.get() + 1);
            if count.get() == 3 {
                quit();
            }
        }) as Box<dyn FnOnce()>
    };

    harness
        .channel
        .start_receiving_messages(make_ready(), not_reached_status());
    harness
        .channel
        .start_receiving_messages(make_ready(), not_reached_status());
    harness
        .channel
        .start_receiving_messages(make_ready(), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 1);
    assert_eq!(harness.tracker_calls.get(), 1);
    assert_eq!(ready_count.get(), 3);
}

/// `StreamsTwoMessages`: both messages reach the callback in order, and the
/// stream then closes with CANCELLED.
#[test]
fn streams_two_messages() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let received = Rc::new(RefCell::new(Vec::<String>::new()));
    let sink = received.clone();
    let on_incoming: MessageCallback = Rc::new(move |message: &InboxMessage| {
        sink.borrow_mut().push(message.message_id.clone());
    });

    let harness = setup(
        move |_ctx, _index, opened| {
            let Opened {
                on_ready,
                on_message,
                on_closed,
            } = opened;
            on_ready();
            on_message(inbox_response("msg_1"));
            on_message(inbox_response("msg_2"));
            let cancel = HttpStatus::new(Code::CANCELLED, "Cancelled".to_string());
            on_closed(&cancel);
        },
        on_incoming,
        ignore_active(),
    );

    harness.channel.start_receiving_messages(
        Box::new(|| {}),
        check_status_then_quit(Code::CANCELLED, quit),
    );

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 1);
    assert_eq!(harness.tracker_calls.get(), 1);
    assert_eq!(
        received.borrow().as_slice(),
        &["msg_1".to_string(), "msg_2".to_string()]
    );
}

/// `ReceivedOnePong_OnSignalingActiveTwice`: the tracker is told that the
/// signaling is active once for the stream, and once for the pong.
#[test]
fn received_one_pong_on_signaling_active_twice() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let on_active: Rc<dyn Fn(u32)> = Rc::new(move |count: u32| {
        if count == 2 {
            quit();
        }
    });
    let harness = setup(
        |_ctx, _index, opened| {
            (opened.on_ready)();
            (opened.on_message)(pong_response());
        },
        ignore_messages(),
        on_active,
    );

    harness
        .channel
        .start_receiving_messages(Box::new(|| {}), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 1);
    assert_eq!(harness.tracker_calls.get(), 2);
}

/// `NoPongWithinTimeout_ResetsStream`.
#[test]
fn no_pong_within_timeout_resets_stream() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        move |ctx, index, opened| {
            if index == 0 {
                (opened.on_ready)();
                ctx.fast_forward_by(K_PONG_TIMEOUT);

                assert_eq!(ctx.failure_count(), 1);
                assert!(
                    (BACKOFF_INITIAL_DELAY_SECS - ctx.time_until_retry().in_secs_f64()).abs()
                        <= 0.5
                );
                // This makes the channel reopen the stream.
                ctx.fast_forward_by(ctx.time_until_retry());
            } else {
                // The stream is reopened. The old stream is closed.
                assert!(ctx.stream_closed(0));
                (opened.on_ready)();
                assert_eq!(ctx.failure_count(), 0);
                quit();
            }
        },
        ignore_messages(),
        ignore_active(),
    );

    harness
        .channel
        .start_receiving_messages(Box::new(|| {}), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 2);
    assert_eq!(harness.tracker_calls.get(), 2);
}

/// `ServerClosesStream_ResetsStream`.
#[test]
fn server_closes_stream_resets_stream() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        move |ctx, index, opened| {
            if index == 0 {
                (opened.on_ready)();
                // Close the stream with OK.
                (opened.on_closed)(HttpStatus::ok_instance());
            } else {
                assert!(ctx.stream_closed(0));
                (opened.on_ready)();
                assert_eq!(ctx.failure_count(), 0);
                quit();
            }
        },
        ignore_messages(),
        ignore_active(),
    );

    harness
        .channel
        .start_receiving_messages(Box::new(|| {}), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 2);
    assert_eq!(harness.tracker_calls.get(), 2);
}

/// `TimeoutIncreasesToMaximum`: each failure waits longer, until the delay is
/// about the maximum three times, then the stream opens.
#[test]
fn timeout_increases_to_maximum() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let last_failure_count = Rc::new(Cell::new(0));
    let hitting_max_delay_count = Rc::new(Cell::new(0));
    let harness = setup(
        move |ctx, _index, opened| {
            // Quit if the delay is about the maximum three times.
            if hitting_max_delay_count.get() == 3 {
                (opened.on_ready)();
                assert_eq!(ctx.failure_count(), 0);
                quit();
                return;
            }

            // Otherwise send UNAVAILABLE to reset the stream.
            let unavailable = HttpStatus::new(Code::UNAVAILABLE, String::new());
            (opened.on_closed)(&unavailable);

            let new_failure_count = ctx.failure_count();
            assert!(last_failure_count.get() < new_failure_count);
            last_failure_count.set(new_failure_count);

            let time_until_retry = ctx.time_until_retry();
            let max_delay_diff_ms = time_until_retry.in_millis() - BACKOFF_MAX_DELAY_MS;

            // Adjust for fuzziness.
            if max_delay_diff_ms.abs() < 500 {
                hitting_max_delay_count.set(hitting_max_delay_count.get() + 1);
            }

            // This tail-recursively calls the stream opener.
            ctx.fast_forward_by(time_until_retry);
        },
        ignore_messages(),
        ignore_active(),
    );

    harness
        .channel
        .start_receiving_messages(Box::new(|| {}), not_reached_status());

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.tracker_calls.get(), 1);
}

/// `StartStreamFailsWithUnRecoverableErrorAndRetry_TimeoutApplied`: after an
/// UNAUTHENTICATED error the caller starts again, and the retry waits for the
/// backoff.
#[test]
fn start_stream_fails_with_unrecoverable_error_and_retry_timeout_applied() {
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let harness = setup(
        move |ctx, index, opened| {
            if index == 0 {
                // The first open attempt fails with UNAUTHENTICATED.
                assert_eq!(ctx.failure_count(), 0);
                let unauthenticated = HttpStatus::new(Code::UNAUTHENTICATED, String::new());
                (opened.on_closed)(&unauthenticated);

                assert_eq!(ctx.failure_count(), 1);
                assert!(
                    (BACKOFF_INITIAL_DELAY_SECS - ctx.time_until_retry().in_secs_f64()).abs()
                        <= 0.5
                );
            } else {
                // The second open attempt succeeds. The old stream is closed.
                assert!(ctx.stream_closed(0));
                assert_eq!(ctx.failure_count(), 1);
                (opened.on_ready)();
                assert_eq!(ctx.failure_count(), 0);
            }
        },
        ignore_messages(),
        ignore_active(),
    );

    // The caller starts the channel again from its closed callback, with the
    // same ready callback that the test quits on.
    let weak = Rc::downgrade(&harness.channel);
    let on_closed: ChannelClosedCallback = Box::new(move |status: &HttpStatus| {
        assert_eq!(status.error_code(), Code::UNAUTHENTICATED);
        let channel = weak.upgrade().expect("the channel is alive");
        channel.start_receiving_messages(Box::new(quit), not_reached_status());
    });
    harness
        .channel
        .start_receiving_messages(Box::new(|| {}), on_closed);

    assert!(run_loop.run(&harness.ctx.queue));
    assert_eq!(harness.ctx.opened_count(), 2);
    assert_eq!(harness.tracker_calls.get(), 1);
}
