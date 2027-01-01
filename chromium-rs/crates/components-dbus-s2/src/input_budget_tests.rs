// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/input_budget_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

use crate::input_budget::{InputBudget, Reservation, ReserveCallback, DEFAULT_MAX_WAITERS};

/// What the callbacks of the reservations record.
#[derive(Default)]
struct Log {
    order: Vec<i32>,
    rejected: Vec<i32>,
    reservations: BTreeMap<i32, Reservation>,
}

struct Fixture {
    queue: TaskQueue,
    log: Rc<RefCell<Log>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            log: Rc::new(RefCell::new(Log::default())),
        }
    }

    fn budget(&self, max_bytes: usize, max_queued_bytes: usize) -> Rc<InputBudget> {
        InputBudget::new(
            max_bytes,
            max_queued_bytes,
            0,
            DEFAULT_MAX_WAITERS,
            self.queue.clone(),
        )
    }

    /// Reserves `bytes` for `id`. The callback records the result.
    fn reserve(&self, budget: &Rc<InputBudget>, bytes: usize, id: i32) {
        let log = Rc::clone(&self.log);
        budget.reserve(
            bytes,
            ReserveCallback::new(move |reservation| match reservation {
                None => log.borrow_mut().rejected.push(id),
                Some(reservation) => {
                    let mut log = log.borrow_mut();
                    log.order.push(id);
                    log.reservations.insert(id, reservation);
                }
            }),
        );
    }

    /// Gives back the reservation of `id`, and runs the posted tasks.
    fn release(&self, id: i32) {
        let reservation = self.log.borrow_mut().reservations.remove(&id);
        drop(reservation);
        self.queue.run_until_idle();
    }

    fn order(&self) -> Vec<i32> {
        self.log.borrow().order.clone()
    }

    fn rejected(&self) -> Vec<i32> {
        self.log.borrow().rejected.clone()
    }
}

/// A target whose callback is cancelled when the target is dropped, as a weak
/// pointer is in the C++ test.
fn cancellable_callback(ran: &Rc<Cell<bool>>) -> (ReserveCallback, Rc<()>) {
    let target = Rc::new(());
    let weak: Weak<()> = Rc::downgrade(&target);
    let ran = Rc::clone(ran);
    let callback =
        ReserveCallback::cancellable(move |_| ran.set(true), move || weak.strong_count() == 0);
    (callback, target)
}

#[test]
fn reserves_at_once_when_it_fits() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 6, 1);
    fixture.reserve(&budget, 4, 2);
    assert_eq!(fixture.order(), vec![1, 2]);
    assert_eq!(budget.reserved_bytes(), 10);
    assert_eq!(budget.queued_bytes(), 0);
}

#[test]
fn waits_in_order_and_runs_when_budget_comes_back() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 6, 1);
    fixture.reserve(&budget, 6, 2);
    fixture.reserve(&budget, 1, 3);
    assert_eq!(fixture.order(), vec![1]);
    assert_eq!(budget.queued_bytes(), 7);
    fixture.release(1);
    assert_eq!(fixture.order(), vec![1, 2, 3]);
    assert_eq!(budget.reserved_bytes(), 7);
    assert_eq!(budget.queued_bytes(), 0);
}

#[test]
fn rejects_when_the_queue_is_full() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 10, 1);
    fixture.reserve(&budget, 6, 2);
    fixture.reserve(&budget, 6, 3);
    fixture.reserve(&budget, 1, 4);
    assert_eq!(fixture.rejected(), vec![4]);
    assert_eq!(budget.queued_bytes(), 12);
}

#[test]
fn large_input_runs_alone() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 4, 1);
    fixture.reserve(&budget, 11, 2);
    assert_eq!(fixture.order(), vec![1]);
    fixture.release(1);
    assert_eq!(fixture.order(), vec![1, 2]);
    assert_eq!(budget.reserved_bytes(), 11);
    fixture.reserve(&budget, 4, 3);
    assert_eq!(fixture.order(), vec![1, 2]);
    assert_eq!(budget.queued_bytes(), 4);
    fixture.release(2);
    assert_eq!(fixture.order(), vec![1, 2, 3]);
    assert_eq!(budget.reserved_bytes(), 4);
    assert_eq!(budget.queued_bytes(), 0);
}

#[test]
fn cancelled_waiter_gives_up_its_place() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 10, 1);
    let ran = Rc::new(Cell::new(false));
    let (callback, target) = cancellable_callback(&ran);
    budget.reserve(6, callback);
    drop(target);
    fixture.reserve(&budget, 4, 2);
    fixture.release(1);
    assert!(!ran.get());
    assert_eq!(fixture.order(), vec![1, 2]);
}

#[test]
fn reserve_prunes_cancelled_waiters_before_capacity_check() {
    let fixture = Fixture::new();
    let budget = InputBudget::new(10, 12, 0, 2, fixture.queue.clone());
    fixture.reserve(&budget, 10, 1);
    fixture.reserve(&budget, 6, 2);
    let ran = Rc::new(Cell::new(false));
    let (callback, target) = cancellable_callback(&ran);
    budget.reserve(6, callback);
    assert_eq!(budget.queued_bytes(), 12);
    drop(target);
    fixture.reserve(&budget, 6, 3);
    assert!(fixture.rejected().is_empty());
    assert_eq!(budget.queued_bytes(), 12);
    fixture.release(1);
    assert!(!ran.get());
    assert_eq!(fixture.order(), vec![1, 2]);
    fixture.release(2);
    assert_eq!(fixture.order(), vec![1, 2, 3]);
    assert_eq!(budget.queued_bytes(), 0);
}

#[test]
fn reserve_runs_immediately_after_cancelled_front_waiter() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 4, 1);
    let ran = Rc::new(Cell::new(false));
    let (callback, target) = cancellable_callback(&ran);
    budget.reserve(8, callback);
    assert_eq!(budget.queued_bytes(), 8);
    drop(target);
    fixture.reserve(&budget, 4, 2);
    assert!(!ran.get());
    assert_eq!(fixture.order(), vec![1, 2]);
    assert_eq!(budget.reserved_bytes(), 8);
    assert_eq!(budget.queued_bytes(), 0);
}

#[test]
fn moved_reservation_gives_the_budget_back_once() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    fixture.reserve(&budget, 4, 1);
    fixture.reserve(&budget, 3, 2);
    let first = fixture.log.borrow_mut().reservations.remove(&1);
    let Some(mut moved) = first else {
        panic!("reservation 1 is missing");
    };
    assert_eq!(budget.reserved_bytes(), 7);
    let second = fixture.log.borrow_mut().reservations.remove(&2);
    let Some(second) = second else {
        panic!("reservation 2 is missing");
    };
    // Replacing the reservation drops the old one, which gives its bytes back.
    let old = std::mem::replace(&mut moved, second);
    drop(old);
    assert_eq!(budget.reserved_bytes(), 3);
    drop(moved);
    assert_eq!(budget.reserved_bytes(), 0);
}

#[test]
fn reservation_keeps_the_budget_alive() {
    let fixture = Fixture::new();
    let budget = fixture.budget(10, 12);
    let weak_budget = budget.get_weak_ptr();
    fixture.reserve(&budget, 5, 1);
    drop(budget);
    assert!(weak_budget.upgrade().is_some());
    fixture.log.borrow_mut().reservations.clear();
    assert!(weak_budget.upgrade().is_none());
}

#[test]
fn charges_at_least_min_charge_bytes() {
    let fixture = Fixture::new();
    let budget = InputBudget::new(2048, 2048, 1024, DEFAULT_MAX_WAITERS, fixture.queue.clone());
    fixture.reserve(&budget, 1, 1);
    fixture.reserve(&budget, 1, 2);
    assert_eq!(fixture.order(), vec![1, 2]);
    assert_eq!(budget.reserved_bytes(), 2048);
    fixture.reserve(&budget, 1, 3);
    fixture.reserve(&budget, 1, 4);
    fixture.reserve(&budget, 1, 5);
    assert_eq!(budget.queued_bytes(), 2048);
    assert_eq!(fixture.rejected(), vec![5]);
    fixture.release(1);
    assert_eq!(fixture.order(), vec![1, 2, 3]);
    assert_eq!(budget.reserved_bytes(), 2048);
    assert_eq!(budget.queued_bytes(), 1024);
    fixture.release(2);
    fixture.release(3);
    fixture.release(4);
    assert_eq!(budget.reserved_bytes(), 0);
    assert_eq!(budget.queued_bytes(), 0);
}

#[test]
fn rejects_when_waiter_cap_is_reached() {
    let fixture = Fixture::new();
    let budget = InputBudget::new(10, 1000, 0, 2, fixture.queue.clone());
    fixture.reserve(&budget, 10, 1);
    fixture.reserve(&budget, 1, 2);
    fixture.reserve(&budget, 1, 3);
    fixture.reserve(&budget, 1, 4);
    assert_eq!(fixture.order(), vec![1]);
    assert_eq!(fixture.rejected(), vec![4]);
    assert_eq!(budget.queued_bytes(), 2);
    fixture.release(1);
    assert_eq!(fixture.order(), vec![1, 2, 3]);
    assert_eq!(budget.reserved_bytes(), 2);
    assert_eq!(budget.queued_bytes(), 0);
}
