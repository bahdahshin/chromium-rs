// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/bandwidth_throttle.h` and
//! `net/socket/bandwidth_throttle.cc`.
//!
//! The throttle is a token bucket. Its drain timer is a posted task of the
//! [`TaskQueue`] that it was made with, and the queue is also its clock. A
//! [`CancellationHandle`] refers to the throttle through a `Weak`, so it does
//! not keep the throttle alive.
//!
//! The throttle is used from one thread, which the types enforce: it is
//! `Rc`-based and not `Send`. The C++ checks the sequence on each call, and
//! that check has no counterpart here.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// A callback that runs when a request has been admitted. It runs with no
/// arguments.
pub type ThrottleCallback = Box<dyn FnOnce()>;

/// A pending request, as the C++ `PendingRequest`. `canceled_flag` is shared
/// with the consumer's [`CancellationHandle`]. When it is set, the throttle
/// skips the request without charging tokens.
struct PendingRequest {
    bytes: i32,
    callback: ThrottleCallback,
    canceled_flag: Rc<Cell<bool>>,
}

/// A movable handle to a pending request. Dropping it, or calling
/// [`CancellationHandle::cancel`], removes the request from the throttle's
/// queue and stops it from charging tokens.
///
/// A default-constructed handle does nothing. A handle that has been moved
/// from is a default handle.
#[derive(Default)]
pub struct CancellationHandle {
    canceled_flag: Option<Rc<Cell<bool>>>,
    /// Told when the handle is cancelled. It is a `Weak`, so the throttle can
    /// be gone when the handle is cancelled: then nothing happens.
    throttle: Option<Weak<BandwidthThrottle>>,
}

impl CancellationHandle {
    fn new(canceled_flag: Rc<Cell<bool>>, throttle: Weak<BandwidthThrottle>) -> Self {
        Self {
            canceled_flag: Some(canceled_flag),
            throttle: Some(throttle),
        }
    }

    /// Cancels the associated request. Idempotent. Does nothing if the request
    /// already completed (the entry is already popped) or this handle is
    /// default-constructed / moved-from. Triggers the throttle to re-evaluate
    /// its drain timer so a small successor isn't starved by the cancelled
    /// head's now-stale wait.
    pub fn cancel(&mut self) {
        let Some(canceled_flag) = self.canceled_flag.take() else {
            return;
        };
        canceled_flag.set(true);
        let throttle = self.throttle.take();
        // The throttle is not borrowed here, so the notification may run.
        if let Some(throttle) = throttle.and_then(|throttle| throttle.upgrade()) {
            throttle.on_cancellation_handle_cancelled();
        }
    }
}

impl Drop for CancellationHandle {
    /// Cancels the request, as the C++ destructor does.
    fn drop(&mut self) {
        self.cancel();
    }
}

/// The state that `RequestBytes`, `ProcessQueue` and the timer change.
struct State {
    available_tokens: f64,
    last_refill_time: TimeTicks,
    pending_requests: VecDeque<PendingRequest>,
    /// The id of the drain timer, which is a posted task.
    drain_timer: Option<TaskId>,
    /// True while `process_queue` is iterating the queue. A re-entrant
    /// `request_bytes` from inside a callback enqueues normally but skips
    /// scheduling a fresh drain timer.
    processing_queue: bool,
}

/// What the queue does next: run an admitted request, wait for tokens, or stop
/// because the queue is empty. Each carries the cancelled requests that were
/// skipped on the way.
enum Step {
    Run(ThrottleCallback, Vec<PendingRequest>),
    Wait(Vec<PendingRequest>),
    Done(Vec<PendingRequest>),
}

/// A token bucket that limits the bytes per second of a link.
pub struct BandwidthThrottle {
    queue: Rc<TaskQueue>,
    throughput_bytes_per_sec: u64,
    burst_size: f64,
    state: RefCell<State>,
}

impl BandwidthThrottle {
    /// Creates a throttle that passes `throughput_bytes_per_sec` on average.
    /// The burst size is `throughput_bytes_per_sec * burst_duration`.
    ///
    /// # Panics
    ///
    /// Panics if the throughput is zero or the burst duration is not positive.
    /// The C++ `CHECK`s both. The consumers that take no throttle pass `None`
    /// instead.
    pub fn new(
        queue: Rc<TaskQueue>,
        throughput_bytes_per_sec: u64,
        burst_duration: TimeDelta,
    ) -> Rc<Self> {
        assert!(throughput_bytes_per_sec > 0);
        assert!(burst_duration > TimeDelta::default());
        let burst_size = throughput_bytes_per_sec as f64 * burst_duration.in_secs_f64();
        Rc::new(Self {
            queue,
            throughput_bytes_per_sec,
            burst_size,
            // Start the bucket full: the link is always at its configured rate,
            // so a freshly-constructed throttle's first request can claim up to
            // burst_size for free.
            state: RefCell::new(State {
                available_tokens: burst_size,
                last_refill_time: TimeTicks::default(),
                pending_requests: VecDeque::new(),
                drain_timer: None,
                processing_queue: false,
            }),
        })
    }

    /// Creates a throttle with a burst of 100 milliseconds, the default of the
    /// C++ constructor.
    ///
    /// # Panics
    ///
    /// Panics as [`BandwidthThrottle::new`] does.
    pub fn with_default_burst(queue: Rc<TaskQueue>, throughput_bytes_per_sec: u64) -> Rc<Self> {
        Self::new(queue, throughput_bytes_per_sec, TimeDelta::from_millis(100))
    }

    /// Returns the configured throughput in bytes/sec.
    pub fn throughput_bytes_per_sec(&self) -> u64 {
        self.throughput_bytes_per_sec
    }

    /// Requests `bytes` from the throttle. `callback` runs when the requested
    /// bytes have been admitted by the token bucket. Completion is always
    /// delivered on a separate task, so `callback` never runs before this
    /// returns.
    ///
    /// The returned handle cancels the request when it is dropped.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not positive. The C++ `CHECK`s it.
    #[must_use]
    pub fn request_bytes(
        self: &Rc<Self>,
        bytes: i32,
        callback: ThrottleCallback,
    ) -> CancellationHandle {
        assert!(bytes > 0);
        // Refill *before* enqueuing this request.
        //
        // `available_tokens` has two physical meanings depending on whether the
        // queue is empty:
        //   - Empty queue: tokens are "idle credit" — unused link capacity that
        //     can fuel a future burst. Capped at burst_size so an unused throttle
        //     doesn't store unbounded burst potential.
        //   - Non-empty queue: tokens are "transmission progress" toward the
        //     front request. Tokens are allowed to grow past burst_size so a
        //     request larger than burst_size can eventually complete.
        //
        // RefillTokens() picks which interpretation to use by reading the queue
        // state when it's called, so it must run before the enqueue.
        self.refill_tokens();

        let canceled_flag = Rc::new(Cell::new(false));
        // Always queue and complete via the drain timer callback on a separate
        // task, even when tokens are immediately available.
        {
            let mut state = self.state.borrow_mut();
            state.pending_requests.push_back(PendingRequest {
                bytes,
                callback,
                canceled_flag: Rc::clone(&canceled_flag),
            });
        }
        // Re-entrant calls (RequestBytes from inside a fired callback) are
        // handled by ProcessQueue's loop continuation; don't post a redundant
        // zero-delay timer task that would fire on an empty queue.
        let (processing, running) = {
            let state = self.state.borrow();
            (state.processing_queue, self.drain_timer_running(&state))
        };
        if !processing && !running {
            self.schedule_drain_timer();
        }
        CancellationHandle::new(canceled_flag, Rc::downgrade(self))
    }

    /// Whether the drain timer is a task that has not run yet.
    fn drain_timer_running(&self, state: &State) -> bool {
        state
            .drain_timer
            .is_some_and(|id| self.queue.is_pending(id))
    }

    /// Stops the drain timer, if it runs, and starts it again with `delay`.
    fn start_drain_timer(self: &Rc<Self>, delay: TimeDelta) {
        let weak = Rc::downgrade(self);
        let old = self.state.borrow_mut().drain_timer.take();
        if let Some(id) = old {
            self.queue.cancel(id);
        }
        let id = self.queue.post_delayed(delay, move || {
            if let Some(throttle) = weak.upgrade() {
                throttle.on_drain_timer();
            }
        });
        self.state.borrow_mut().drain_timer = Some(id);
    }

    /// Stops the drain timer.
    fn stop_drain_timer(&self) {
        let old = self.state.borrow_mut().drain_timer.take();
        if let Some(id) = old {
            self.queue.cancel(id);
        }
    }

    /// Called by a cancelled [`CancellationHandle`]. Re-evaluates the drain
    /// timer so a small successor isn't delayed by the wait that was sized for
    /// the now-cancelled head.
    fn on_cancellation_handle_cancelled(self: &Rc<Self>) {
        // A sibling cancellation from inside a fired ThrottleCallback would
        // have us tear down the very timer that's about to be re-armed by
        // ProcessQueue's loop continuation. Skip and let ProcessQueue handle
        // it when it returns.
        if self.state.borrow().processing_queue {
            return;
        }
        // The drain timer was sized for the request that just got cancelled.
        // Stop it and reschedule so a smaller successor isn't blocked behind
        // the now-irrelevant wait.
        self.stop_drain_timer();
        self.schedule_drain_timer();
    }

    /// Refills the bucket from the time since the last refill.
    fn refill_tokens(&self) {
        let now = self.queue.now_ticks();
        let mut state = self.state.borrow_mut();
        if state.last_refill_time.is_null() {
            state.last_refill_time = now;
            return;
        }

        let elapsed = now - state.last_refill_time;
        if elapsed > TimeDelta::default() {
            let new_tokens = self.throughput_bytes_per_sec as f64 * elapsed.in_secs_f64();
            state.available_tokens += new_tokens;
            // Cap only when the queue is empty ("idle credit" mode): an unused
            // throttle must not bank arbitrary future burst. When the queue is
            // non-empty ("transmission progress" mode) tokens may grow past
            // burst_size.
            if state.pending_requests.is_empty() && state.available_tokens > self.burst_size {
                state.available_tokens = self.burst_size;
            }
            state.last_refill_time = now;
        }
    }

    /// Pops the cancelled entries from the front of the queue. Cancelled
    /// entries don't consume tokens, so they are dropped before the timing of
    /// the subsequent live requests is computed.
    fn drop_cancelled_front_requests(state: &mut State) -> Vec<PendingRequest> {
        let mut dropped = Vec::new();
        while state
            .pending_requests
            .front()
            .is_some_and(|front| front.canceled_flag.get())
        {
            if let Some(request) = state.pending_requests.pop_front() {
                dropped.push(request);
            }
        }
        dropped
    }

    /// Attempts to serve queued requests. Called when the drain timer fires.
    fn process_queue(self: &Rc<Self>) {
        self.refill_tokens();

        self.state.borrow_mut().processing_queue = true;
        loop {
            match self.next_admitted() {
                Step::Run(callback, skipped) => {
                    // The skipped requests are dropped outside the borrow, since
                    // their callbacks may run code.
                    drop(skipped);
                    // The callback runs with no borrow held, so it may call back
                    // into the throttle.
                    callback();
                }
                Step::Wait(skipped) => {
                    drop(skipped);
                    // Not enough tokens. Schedule timer for when we'll have enough.
                    self.state.borrow_mut().processing_queue = false;
                    self.schedule_drain_timer();
                    return;
                }
                Step::Done(skipped) => {
                    drop(skipped);
                    break;
                }
            }
        }
        self.state.borrow_mut().processing_queue = false;
    }

    /// Takes the next request that can be admitted, skipping the cancelled ones
    /// without charging tokens. The requests that were skipped are returned, so
    /// the caller drops them.
    fn next_admitted(&self) -> Step {
        let mut state = self.state.borrow_mut();
        let mut skipped = Vec::new();
        loop {
            let Some(front) = state.pending_requests.front() else {
                return Step::Done(skipped);
            };
            if front.canceled_flag.get() {
                if let Some(request) = state.pending_requests.pop_front() {
                    skipped.push(request);
                }
                continue;
            }
            if state.available_tokens < f64::from(front.bytes) {
                return Step::Wait(skipped);
            }
            let bytes = front.bytes;
            let Some(request) = state.pending_requests.pop_front() else {
                return Step::Done(skipped);
            };
            // Pop before the callback runs, so that a re-entrant call sees a
            // consistent queue.
            state.available_tokens -= f64::from(bytes);
            return Step::Run(request.callback, skipped);
        }
    }

    /// Schedules the drain timer for the next pending request.
    fn schedule_drain_timer(self: &Rc<Self>) {
        // Drop cancelled head entries so we don't waste timer time waiting for
        // tokens that no live request will consume.
        let dropped = {
            let mut state = self.state.borrow_mut();
            Self::drop_cancelled_front_requests(&mut state)
        };
        drop(dropped);

        let deficit = {
            let state = self.state.borrow();
            if state.pending_requests.is_empty() || self.drain_timer_running(&state) {
                return;
            }
            state
                .pending_requests
                .front()
                .map(|front| f64::from(front.bytes))
        };
        let Some(bytes) = deficit else {
            return;
        };
        self.refill_tokens();
        let deficit = bytes - self.state.borrow().available_tokens;

        // If we already have enough tokens, post a zero-delay timer so the
        // completion still fires on a separate task. Otherwise wait long enough
        // to accumulate the remaining tokens. Clamp positive wait durations to a
        // minimum of 1 µs so a tiny float deficit at gigabit-class rates doesn't
        // truncate to a zero-delay task and spin the message loop.
        let mut wait_time = TimeDelta::default();
        if deficit > 0.0 {
            let seconds = deficit / self.throughput_bytes_per_sec as f64;
            let wait = TimeDelta::from_secs_f64(seconds);
            let minimum = TimeDelta::from_micros(1);
            wait_time = if wait > minimum { wait } else { minimum };
        }
        self.start_drain_timer(wait_time);
    }

    /// The timer callback. Runs the queue.
    fn on_drain_timer(self: &Rc<Self>) {
        self.process_queue();
    }
}

impl Drop for BandwidthThrottle {
    /// Stops the drain timer, as the C++ `OneShotTimer` does when it is
    /// destroyed. The pending requests are dropped, as the C++ queue is.
    fn drop(&mut self) {
        let state = self.state.get_mut();
        let id = state.drain_timer.take();
        let pending = std::mem::take(&mut state.pending_requests);
        if let Some(id) = id {
            self.queue.cancel(id);
        }
        drop(pending);
    }
}

#[cfg(test)]
#[path = "bandwidth_throttle_tests.rs"]
mod tests;
