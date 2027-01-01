// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/input_budget.h` and `.cc`.
//!
//! An [`InputBudget`] limits how many bytes of input are being processed at
//! once. A caller reserves bytes and gets a [`Reservation`] back, which gives
//! the bytes back when it is dropped. A reservation that does not fit waits in
//! a queue, in order, until the budget comes back. A queue that is full rejects
//! the reservation.
//!
//! The C++ code posts `RunWaiters` to the current sequenced task runner. Here
//! the caller gives the [`TaskQueue`] at construction.
//!
//! The C++ `base::OnceCallback::IsCancelled` is [`ReserveCallback::is_cancelled`].
//! A C++ callback that is bound to a weak pointer is cancelled when the weak
//! pointer is invalidated. A Rust callback gives its own cancellation check,
//! see [`ReserveCallback::cancellable`].

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// The default number of waiters, as `kDefaultMaxWaiters`.
pub const DEFAULT_MAX_WAITERS: usize = 1024;

/// Receives a reservation, or `None` if the reservation was rejected.
pub struct ReserveCallback {
    run: Box<dyn FnOnce(Option<Reservation>)>,
    is_cancelled: Box<dyn Fn() -> bool>,
}

impl ReserveCallback {
    /// Creates a callback that is never cancelled.
    pub fn new(run: impl FnOnce(Option<Reservation>) + 'static) -> Self {
        Self {
            run: Box::new(run),
            is_cancelled: Box::new(|| false),
        }
    }

    /// Creates a callback that is cancelled once `is_cancelled` returns true. A
    /// cancelled waiter is dropped from the queue without running. The budget
    /// calls `is_cancelled` without a borrow held, but it must not reserve or
    /// release on the budget itself.
    pub fn cancellable(
        run: impl FnOnce(Option<Reservation>) + 'static,
        is_cancelled: impl Fn() -> bool + 'static,
    ) -> Self {
        Self {
            run: Box::new(run),
            is_cancelled: Box::new(is_cancelled),
        }
    }

    /// Returns true if the callback has been cancelled.
    pub fn is_cancelled(&self) -> bool {
        (self.is_cancelled)()
    }

    fn run(self, reservation: Option<Reservation>) {
        (self.run)(reservation);
    }
}

/// Bytes reserved from an [`InputBudget`]. They go back to the budget when the
/// reservation is dropped, or is replaced by another reservation.
pub struct Reservation {
    budget: Option<Rc<InputBudget>>,
    bytes: usize,
}

impl Reservation {
    fn new(budget: Rc<InputBudget>, bytes: usize) -> Self {
        Self {
            budget: Some(budget),
            bytes,
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(budget) = self.budget.take() {
            budget.give_back(self.bytes);
        }
    }
}

struct Waiter {
    bytes: usize,
    callback: ReserveCallback,
}

#[derive(Default)]
struct State {
    reserved_bytes: usize,
    queued_bytes: usize,
    waiters: VecDeque<Waiter>,
    run_waiters_posted: bool,
}

/// Limits the bytes reserved at once. Shared with `Rc`.
pub struct InputBudget {
    max_bytes: usize,
    max_queued_bytes: usize,
    min_charge_bytes: usize,
    max_waiters: usize,
    state: RefCell<State>,
    task_queue: TaskQueue,
    weak_self: Weak<InputBudget>,
}

/// Returns true if `bytes` fits next to `reserved` bytes.
fn fits(reserved: usize, max_bytes: usize, bytes: usize) -> bool {
    reserved == 0 || (reserved < max_bytes && bytes <= max_bytes - reserved)
}

impl InputBudget {
    /// Creates a budget. Every reservation is charged at least
    /// `min_charge_bytes`. At most `max_waiters` reservations wait, and they
    /// wait for at most `max_queued_bytes` in all. `task_queue` runs the
    /// waiters when the budget comes back.
    pub fn new(
        max_bytes: usize,
        max_queued_bytes: usize,
        min_charge_bytes: usize,
        max_waiters: usize,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            max_bytes,
            max_queued_bytes,
            min_charge_bytes,
            max_waiters,
            state: RefCell::new(State::default()),
            task_queue,
            weak_self: weak_self.clone(),
        })
    }

    /// Returns the bytes that are reserved.
    pub fn reserved_bytes(&self) -> usize {
        self.state.borrow().reserved_bytes
    }

    /// Returns the bytes that wait in the queue.
    pub fn queued_bytes(&self) -> usize {
        self.state.borrow().queued_bytes
    }

    /// Returns a weak pointer to the budget.
    pub fn get_weak_ptr(&self) -> Weak<InputBudget> {
        self.weak_self.clone()
    }

    /// Reserves `bytes`. `callback` runs at once if the bytes fit and no other
    /// reservation is waiting, and otherwise when they fit later. It gets
    /// `None` if the queue is full.
    pub fn reserve(self: &Rc<Self>, bytes: usize, callback: ReserveCallback) {
        let charge = bytes.max(self.min_charge_bytes);
        self.prune_cancelled_front();
        if self.try_reserve_now(charge) {
            // The callback runs without the borrow, as it may reserve or release.
            callback.run(Some(Reservation::new(Rc::clone(self), charge)));
            return;
        }
        if self.queue_is_full(charge) {
            self.prune_cancelled();
        }
        if self.queue_is_full(charge) {
            callback.run(None);
            return;
        }
        let mut state = self.state.borrow_mut();
        state.queued_bytes += charge;
        state.waiters.push_back(Waiter {
            bytes: charge,
            callback,
        });
    }

    /// Reserves `charge` at once, if nothing waits and it fits.
    fn try_reserve_now(&self, charge: usize) -> bool {
        let mut state = self.state.borrow_mut();
        if state.waiters.is_empty() && fits(state.reserved_bytes, self.max_bytes, charge) {
            state.reserved_bytes += charge;
            true
        } else {
            false
        }
    }

    /// Returns true if no more waiter fits in the queue.
    fn queue_is_full(&self, charge: usize) -> bool {
        let state = self.state.borrow();
        state.waiters.len() >= self.max_waiters
            || charge > self.max_queued_bytes.saturating_sub(state.queued_bytes)
    }

    /// Takes the front waiter out of the queue, without the borrow held.
    fn pop_front_waiter(&self) -> Option<Waiter> {
        self.state.borrow_mut().waiters.pop_front()
    }

    /// Drops the cancelled waiters at the front of the queue. The cancel check
    /// of the caller runs without the borrow held, and the front waiter is out
    /// of the queue while it runs. A check must not use the budget.
    fn prune_cancelled_front(&self) {
        while let Some(waiter) = self.pop_front_waiter() {
            if !waiter.callback.is_cancelled() {
                self.state.borrow_mut().waiters.push_front(waiter);
                return;
            }
            self.state.borrow_mut().queued_bytes -= waiter.bytes;
            // The callback may run code when it is dropped, so it is dropped
            // after the borrow has ended.
            drop(waiter);
        }
    }

    /// Drops every cancelled waiter, and counts the queued bytes again. The
    /// waiters are taken out while their cancel checks run, so that no borrow
    /// is held during them.
    fn prune_cancelled(&self) {
        let taken: VecDeque<Waiter> = std::mem::take(&mut self.state.borrow_mut().waiters);
        let mut live = VecDeque::with_capacity(taken.len());
        let mut cancelled = Vec::new();
        for waiter in taken {
            if waiter.callback.is_cancelled() {
                cancelled.push(waiter);
            } else {
                live.push_back(waiter);
            }
        }
        let mut state = self.state.borrow_mut();
        // Waiters that were queued while the checks ran come after the live ones.
        live.append(&mut state.waiters);
        state.waiters = live;
        state.queued_bytes = state.waiters.iter().map(|waiter| waiter.bytes).sum();
        drop(state);
        drop(cancelled);
    }

    /// Returns `bytes` to the budget, and posts the waiters to run.
    fn give_back(&self, bytes: usize) {
        {
            let mut state = self.state.borrow_mut();
            assert!(
                bytes <= state.reserved_bytes,
                "returned more bytes than reserved"
            );
            state.reserved_bytes -= bytes;
            if state.waiters.is_empty() || state.run_waiters_posted {
                return;
            }
            state.run_waiters_posted = true;
        }
        let weak = self.weak_self.clone();
        self.task_queue.post(move || {
            if let Some(budget) = weak.upgrade() {
                budget.run_waiters();
            }
        });
    }

    /// Runs the waiters in order while they fit.
    fn run_waiters(self: &Rc<Self>) {
        self.state.borrow_mut().run_waiters_posted = false;
        loop {
            let Some(waiter) = self.pop_front_waiter() else {
                return;
            };
            if waiter.callback.is_cancelled() {
                self.state.borrow_mut().queued_bytes -= waiter.bytes;
                drop(waiter);
                continue;
            }
            let fits_now = {
                let state = self.state.borrow();
                fits(state.reserved_bytes, self.max_bytes, waiter.bytes)
            };
            if !fits_now {
                self.state.borrow_mut().waiters.push_front(waiter);
                return;
            }
            let bytes = waiter.bytes;
            {
                let mut state = self.state.borrow_mut();
                state.queued_bytes -= bytes;
                state.reserved_bytes += bytes;
            }
            waiter
                .callback
                .run(Some(Reservation::new(Rc::clone(self), bytes)));
        }
    }
}

impl Drop for InputBudget {
    /// The C++ destructor checks that nothing is reserved.
    ///
    /// # Panics
    ///
    /// Panics if bytes are still reserved, as the C++ `CHECK_EQ` does.
    fn drop(&mut self) {
        assert_eq!(self.state.borrow().reserved_bytes, 0);
    }
}
