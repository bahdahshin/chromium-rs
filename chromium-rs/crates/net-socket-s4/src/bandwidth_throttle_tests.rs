// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `bandwidth_throttle.rs`, the port of
//! `net/socket/bandwidth_throttle_unittest.cc`.
//!
//! The C++ fixture runs the throttle on a mock-time task environment. Here the
//! [`TaskQueue`] is the clock, and `fast_forward_by` moves it forward.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::bandwidth_throttle::{BandwidthThrottle, CancellationHandle};

/// 1000 bytes/sec for easy math.
const THROUGHPUT: u64 = 1000;

/// 100ms burst = 100 bytes max burst.
fn burst_duration() -> TimeDelta {
    TimeDelta::from_millis(100)
}

fn new_throttle(queue: &Rc<TaskQueue>) -> Rc<BandwidthThrottle> {
    BandwidthThrottle::new(Rc::clone(queue), THROUGHPUT, burst_duration())
}

fn flag() -> Rc<Cell<bool>> {
    Rc::new(Cell::new(false))
}

fn setter(flag: &Rc<Cell<bool>>) -> Box<dyn FnOnce()> {
    let flag = Rc::clone(flag);
    Box::new(move || flag.set(true))
}

fn ms(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

#[test]
fn small_request_served_immediately() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Burst size is 100 bytes. A 50-byte request should be ready without
    // waiting, but completion is always delivered on a separate task so it
    // does not fire before request_bytes returns.
    let called = flag();
    let _handle = throttle.request_bytes(50, setter(&called));
    assert!(!called.get());
    queue.fast_forward_by(TimeDelta::default());
    assert!(called.get());
}

#[test]
fn burst_exhausted_then_queued() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust the burst (100 bytes).
    let first_called = flag();
    let _handle1 = throttle.request_bytes(100, setter(&first_called));
    // Completion is always async; drain the zero-delay task.
    queue.fast_forward_by(TimeDelta::default());
    assert!(first_called.get());

    // Next request should be queued — need to wait for tokens.
    let second_called = flag();
    let _handle2 = throttle.request_bytes(50, setter(&second_called));
    assert!(!second_called.get());

    // 50 bytes at 1000 bytes/sec = 50ms.
    queue.fast_forward_by(ms(49));
    assert!(!second_called.get());
    queue.fast_forward_by(ms(1));
    assert!(second_called.get());
}

#[test]
fn multiple_requests_fifo() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust burst.
    let _initial = throttle.request_bytes(100, Box::new(|| {}));

    // Queue three 50-byte requests.
    let completion_order = Rc::new(RefCell::new(Vec::new()));
    let mut handles = Vec::new();
    for i in 0..3 {
        let order = Rc::clone(&completion_order);
        handles.push(throttle.request_bytes(50, Box::new(move || order.borrow_mut().push(i))));
    }
    assert!(completion_order.borrow().is_empty());

    // First request: 50ms.
    queue.fast_forward_by(ms(50));
    assert_eq!(completion_order.borrow().len(), 1);
    assert_eq!(completion_order.borrow()[0], 0);

    // Second request: another 50ms.
    queue.fast_forward_by(ms(50));
    assert_eq!(completion_order.borrow().len(), 2);
    assert_eq!(completion_order.borrow()[1], 1);

    // Third request: another 50ms.
    queue.fast_forward_by(ms(50));
    assert_eq!(completion_order.borrow().len(), 3);
    assert_eq!(completion_order.borrow()[2], 2);
}

#[test]
fn tokens_refill_during_idle() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust burst.
    let _handle1 = throttle.request_bytes(100, Box::new(|| {}));

    // Wait 100ms — tokens refill to burst_size (100).
    queue.fast_forward_by(ms(100));

    // A 100-byte request should be ready without waiting, modulo the mandatory
    // async hop.
    let called = flag();
    let _handle2 = throttle.request_bytes(100, setter(&called));
    assert!(!called.get());
    queue.fast_forward_by(TimeDelta::default());
    assert!(called.get());
}

#[test]
fn tokens_capped_at_burst_size() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Wait a very long time — tokens should cap at burst_size (100).
    queue.fast_forward_by(TimeDelta::from_secs(10));

    // First 100 bytes are immediate (burst), next 50 bytes queued.
    let _handle1 = throttle.request_bytes(100, Box::new(|| {}));
    let called = flag();
    let _handle2 = throttle.request_bytes(50, setter(&called));
    assert!(!called.get());
    queue.fast_forward_by(ms(50));
    assert!(called.get());
}

#[test]
fn idle_tokens_capped_at_burst_size_after_prior_request() {
    // Regression coverage for the "idle credit" cap in RefillTokens(). The
    // first request primes last_refill_time and partially drains the bucket,
    // leaving the queue empty. A long idle period then accumulates far more
    // than burst_size worth of tokens, which must be capped because the queue
    // is empty.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Prime: drains 50 tokens (100 -> 50) and sets last_refill_time. The queue
    // is empty again once this completes.
    let primed = flag();
    let _handle1 = throttle.request_bytes(50, setter(&primed));
    queue.fast_forward_by(TimeDelta::default());
    assert!(primed.get());

    // Idle far longer than burst_duration. With the queue empty this is idle
    // credit: it must cap at burst_size (100), not 50 + 10s * 1000 B/s.
    queue.fast_forward_by(TimeDelta::from_secs(10));

    // Claim the whole (capped) burst.
    let _handle2 = throttle.request_bytes(100, Box::new(|| {}));

    // If the idle credit had accumulated uncapped, this 50-byte request would
    // fire immediately. Because it was capped at burst_size and handle2 spent
    // it, this request must wait ~50ms for fresh tokens.
    let capped = flag();
    let _handle3 = throttle.request_bytes(50, setter(&capped));
    queue.fast_forward_by(TimeDelta::default());
    assert!(!capped.get());
    queue.fast_forward_by(ms(49));
    assert!(!capped.get());
    queue.fast_forward_by(ms(1));
    assert!(capped.get());
}

#[test]
fn destroy_with_pending_requests() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust burst and queue a request.
    let _handle1 = throttle.request_bytes(100, Box::new(|| {}));
    let called = flag();
    let handle2 = throttle.request_bytes(50, setter(&called));
    assert!(!called.get());

    // Destroying the throttle should not crash. The pending callback is
    // abandoned.
    drop(throttle);
    // The handle outlives the throttle, and cancelling it must do nothing.
    drop(handle2);
    queue.fast_forward_by(TimeDelta::from_secs(1));
    assert!(!called.get());
}

#[test]
fn large_request_exceeding_burst() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Request 200 bytes. Burst is 100, so the request cannot be served
    // immediately. While the request is queued, tokens are allowed to
    // accumulate beyond burst_size so the request can eventually be served
    // atomically. Starting with 100 tokens available, the 100-byte deficit
    // takes 100ms at 1000 bytes/sec.
    let called = flag();
    let _handle = throttle.request_bytes(200, setter(&called));
    assert!(!called.get());
    queue.fast_forward_by(ms(99));
    assert!(!called.get());
    queue.fast_forward_by(ms(1));
    assert!(called.get());
}

#[test]
fn multiple_large_requests_exceeding_burst() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    let completion_order = Rc::new(RefCell::new(Vec::new()));
    let order1 = Rc::clone(&completion_order);
    let _handle1 = throttle.request_bytes(200, Box::new(move || order1.borrow_mut().push(1)));
    let order2 = Rc::clone(&completion_order);
    let _handle2 = throttle.request_bytes(200, Box::new(move || order2.borrow_mut().push(2)));

    // The first 200-byte request starts with 100 burst tokens available, so it
    // needs 100ms to accumulate the remaining 100 tokens.
    assert!(completion_order.borrow().is_empty());
    queue.fast_forward_by(ms(99));
    assert!(completion_order.borrow().is_empty());
    queue.fast_forward_by(ms(1));
    assert_eq!(completion_order.borrow().len(), 1);
    assert_eq!(completion_order.borrow()[0], 1);

    // The first request consumes all 200 available tokens. The second request
    // is also larger than the burst size, so queued tokens must accumulate
    // beyond burst_size again. It needs the full 200ms at 1000 bytes/sec.
    queue.fast_forward_by(ms(199));
    assert_eq!(completion_order.borrow().len(), 1);
    queue.fast_forward_by(ms(1));
    assert_eq!(completion_order.borrow().len(), 2);
    assert_eq!(completion_order.borrow()[1], 2);
}

#[test]
fn throughput_getter_returns_configured_rate() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);
    assert_eq!(throttle.throughput_bytes_per_sec(), THROUGHPUT);
}

#[test]
fn multiple_queued_requests_are_served_fifo() {
    // Issue several requests back-to-back while the burst is exhausted. Each
    // must complete in submission order, evenly spaced at
    // |request_size / throughput|.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust the burst so the first request alone is enough to start the timer.
    let _initial = throttle.request_bytes(100, Box::new(|| {}));
    queue.fast_forward_by(TimeDelta::default());

    let order = Rc::new(RefCell::new(Vec::new()));
    let mut handles = Vec::new();
    for i in 0..3 {
        let order = Rc::clone(&order);
        handles.push(throttle.request_bytes(30, Box::new(move || order.borrow_mut().push(i))));
    }

    // 30 bytes at 1000 B/s = 30 ms per request, FIFO.
    queue.fast_forward_by(ms(30));
    assert_eq!(order.borrow().len(), 1);
    queue.fast_forward_by(ms(30));
    assert_eq!(order.borrow().len(), 2);
    queue.fast_forward_by(ms(30));
    assert_eq!(order.borrow().len(), 3);
    assert_eq!(*order.borrow(), vec![0, 1, 2]);
}

// --- Re-entrant RequestBytes from inside a throttle callback ---

#[test]
fn reentrant_request_from_callback_does_not_crash() {
    // The throttle keeps itself alive while it runs its queue, so a callback
    // that drops the last external reference and re-enters the throttle does
    // not pull it out from under the loop.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    let first_done = flag();
    let second_done = flag();
    let nested_handle: Rc<RefCell<CancellationHandle>> = Rc::default();
    // The first callback drops the external reference (the holder is emptied),
    // then re-enters the throttle through a reference it still has.
    let holder = Rc::new(RefCell::new(Some(throttle)));
    let first_flag = Rc::clone(&first_done);
    let holder_for_callback = Rc::clone(&holder);
    let nested_for_callback = Rc::clone(&nested_handle);
    let second_flag = Rc::clone(&second_done);
    let handle = holder.borrow().as_ref().map(|throttle| {
        throttle.request_bytes(
            50,
            Box::new(move || {
                first_flag.set(true);
                let raw = holder_for_callback.borrow_mut().take();
                if let Some(raw) = raw {
                    let second_flag = Rc::clone(&second_flag);
                    *nested_for_callback.borrow_mut() =
                        raw.request_bytes(50, Box::new(move || second_flag.set(true)));
                }
            }),
        )
    });
    let _handle = handle;

    // Drain everything. The first callback fires, and the request it makes
    // from inside must deliver the second callback.
    queue.fast_forward_by(ms(100));
    assert!(first_done.get());
    assert!(second_done.get());
}

// --- Cancellation ---

#[test]
fn cancelled_request_does_not_consume_tokens() {
    // A cancelled request must NOT charge tokens. Exhaust the burst, queue a
    // large cancelled request, then a small live request; the small one should
    // be served at the same rate it would have been served without the
    // cancelled request in front of it.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust burst.
    let _initial_handle = throttle.request_bytes(100, Box::new(|| {}));
    queue.fast_forward_by(TimeDelta::default());

    let large_called = flag();
    let mut large_handle = throttle.request_bytes(500, setter(&large_called));
    let small_called = flag();
    let _small_handle = throttle.request_bytes(30, setter(&small_called));

    // Cancel the large one before any tokens accumulate.
    large_handle.cancel();

    // 30 bytes at 1000 B/s = 30 ms.
    queue.fast_forward_by(ms(29));
    assert!(!small_called.get());
    queue.fast_forward_by(ms(1));
    assert!(small_called.get());
    assert!(!large_called.get());
}

#[test]
fn cancellation_handle_destructor_cancels() {
    // Implicit cancellation via CancellationHandle destruction — the common
    // case when a socket goes away while a request is pending.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    let _initial_handle = throttle.request_bytes(100, Box::new(|| {}));
    queue.fast_forward_by(TimeDelta::default());

    let large_called = flag();
    {
        let _large_handle = throttle.request_bytes(500, setter(&large_called));
        // `_large_handle` goes out of scope here, auto-cancelling.
    }

    let small_called = flag();
    let _small_handle = throttle.request_bytes(30, setter(&small_called));
    queue.fast_forward_by(ms(30));
    assert!(small_called.get());
    assert!(!large_called.get());
}

#[test]
fn cancel_of_completed_request_is_no_op() {
    // Cancel() after the callback has already fired is a harmless no-op.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    let called = flag();
    let mut handle = throttle.request_bytes(50, setter(&called));
    queue.fast_forward_by(TimeDelta::default());
    assert!(called.get());

    // Should not crash and should not retroactively un-fire the callback.
    handle.cancel();
    handle.cancel(); // Idempotent.
    assert!(called.get());
}

#[test]
fn cancellation_handle_move_cancels_prior_on_assignment() {
    // Assignment over a held handle cancels the previously-held handle so it
    // doesn't leak in the queue.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    let _initial_handle = throttle.request_bytes(100, Box::new(|| {}));
    queue.fast_forward_by(TimeDelta::default());

    let first_called = flag();
    let mut slot = Some(throttle.request_bytes(500, setter(&first_called)));

    // Assign a NEW request into the slot; the previous 500-byte request is
    // cancelled when it is overwritten, freeing tokens for the second.
    let second_called = flag();
    // The old handle is the value that `replace` returns. Dropping it cancels.
    drop(slot.replace(throttle.request_bytes(30, setter(&second_called))));
    queue.fast_forward_by(ms(30));
    assert!(second_called.get());
    assert!(!first_called.get());
    drop(slot);
}

#[test]
fn cancel_eagerly_reschedules_drain_timer() {
    // Regression for the "stale wait" hazard: when the head of the queue is
    // cancelled, the drain timer that was sized for it must be re-evaluated so
    // a small successor isn't starved by the cancelled request's wait.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    let _initial_handle = throttle.request_bytes(100, Box::new(|| {}));
    queue.fast_forward_by(TimeDelta::default());

    // Big cancelled request at the head (10000 bytes / 1000 B/s = 10 s of stale
    // wait if we didn't reschedule on cancel).
    let mut large_handle = throttle.request_bytes(10000, Box::new(|| {}));

    // Live request behind it.
    let small_called = flag();
    let _small_handle = throttle.request_bytes(30, setter(&small_called));

    large_handle.cancel();

    // 30 bytes at 1000 B/s = 30 ms — not 10 s.
    queue.fast_forward_by(ms(29));
    assert!(!small_called.get());
    queue.fast_forward_by(ms(1));
    assert!(small_called.get());
}

#[test]
fn sibling_cancellation_from_callback_does_not_crash() {
    // A fired callback may legitimately cancel a sibling pending request. The
    // throttle must survive that, and the queue state must remain consistent so
    // subsequent live requests fire in their expected order.
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);

    // Exhaust burst so all subsequent requests queue.
    let _initial_handle = throttle.request_bytes(100, Box::new(|| {}));
    queue.fast_forward_by(TimeDelta::default());

    let handle_b: Rc<RefCell<CancellationHandle>> = Rc::default();
    let a_done = flag();
    let b_done = flag();
    let c_done = flag();

    // A's callback cancels B mid-loop. C should still be served.
    let a_flag = Rc::clone(&a_done);
    let b_for_a = Rc::clone(&handle_b);
    let _handle_a = throttle.request_bytes(
        30,
        Box::new(move || {
            a_flag.set(true);
            b_for_a.borrow_mut().cancel();
        }),
    );
    *handle_b.borrow_mut() = throttle.request_bytes(30, setter(&b_done));
    let _handle_c = throttle.request_bytes(30, setter(&c_done));

    // A serves at 30 ms, then B is skipped (cancelled), then C serves at 60 ms.
    queue.fast_forward_by(ms(60));
    assert!(a_done.get());
    assert!(!b_done.get());
    assert!(c_done.get());
}

// --- Negative / null input is CHECKed ---
//
// The C++ death tests run the CHECKs in a child process. Here they are panics,
// which `should_panic` observes. The C++ null-callback CHECK has no counterpart:
// a `Box<dyn FnOnce()>` cannot be null.

#[test]
#[should_panic]
fn zero_burst_duration_checks() {
    let queue = Rc::new(TaskQueue::default());
    let _ = BandwidthThrottle::new(queue, THROUGHPUT, TimeDelta::default());
}

#[test]
#[should_panic]
fn negative_burst_duration_checks() {
    let queue = Rc::new(TaskQueue::default());
    let _ = BandwidthThrottle::new(queue, THROUGHPUT, ms(-1));
}

#[test]
#[should_panic]
fn zero_throughput_checks() {
    // Callers that want an unconstrained link must not construct a throttle at
    // all — passing 0 here would silently produce a 1 B/s link.
    let queue = Rc::new(TaskQueue::default());
    let _ = BandwidthThrottle::new(queue, 0, burst_duration());
}

#[test]
#[should_panic]
fn zero_bytes_request_checks() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);
    let _ = throttle.request_bytes(0, Box::new(|| {}));
}

#[test]
#[should_panic]
fn negative_bytes_request_checks() {
    let queue = Rc::new(TaskQueue::default());
    let throttle = new_throttle(&queue);
    let _ = throttle.request_bytes(-50, Box::new(|| {}));
}
