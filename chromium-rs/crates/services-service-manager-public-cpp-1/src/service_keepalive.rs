// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/service_keepalive.{h,cc}.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

use crate::service_receiver::ServiceReceiver;

/// Observes the idle state of a ServiceKeepalive.
pub trait ServiceKeepaliveObserver {
    /// The service has been idle for the idle time.
    fn on_idle_timeout(&self) {}

    /// The service became active again after being idle.
    fn on_idle_timeout_cancelled(&self) {}
}

struct KeepaliveState {
    receiver: Option<Weak<ServiceReceiver>>,
    idle_timeout: Option<TimeDelta>,
    idle_timer: Option<TaskId>,
    observers: Vec<Weak<dyn ServiceKeepaliveObserver>>,
    ref_count: i32,
    task_queue: TaskQueue,
}

type SharedState = Rc<RefCell<KeepaliveState>>;

/// Counts the refs of a service, and asks the receiver to close once there are
/// none for the idle timeout.
pub struct ServiceKeepalive {
    state: SharedState,
}

/// A ref that keeps a ServiceKeepalive active.
pub trait ServiceKeepaliveRef {
    /// A new ref on the same keepalive.
    fn clone_ref(&self) -> Box<dyn ServiceKeepaliveRef>;
}

struct ServiceKeepaliveRefImpl {
    keepalive: Weak<RefCell<KeepaliveState>>,
}

impl ServiceKeepaliveRefImpl {
    fn new(keepalive: Weak<RefCell<KeepaliveState>>) -> Self {
        Self { keepalive }
    }
}

impl ServiceKeepaliveRef for ServiceKeepaliveRefImpl {
    fn clone_ref(&self) -> Box<dyn ServiceKeepaliveRef> {
        if let Some(state) = self.keepalive.upgrade() {
            add_ref(&state);
        }
        Box::new(ServiceKeepaliveRefImpl::new(self.keepalive.clone()))
    }
}

impl Drop for ServiceKeepaliveRefImpl {
    fn drop(&mut self) {
        if let Some(state) = self.keepalive.upgrade() {
            release_ref(&state);
        }
    }
}

/// Calls `f` on each observer that is still alive. The state is not borrowed
/// while `f` runs, so an observer may make refs.
fn notify(state: &SharedState, f: impl Fn(&dyn ServiceKeepaliveObserver)) {
    let observers: Vec<Rc<dyn ServiceKeepaliveObserver>> = state
        .borrow()
        .observers
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for observer in observers {
        f(observer.as_ref());
    }
}

fn add_ref(state: &SharedState) {
    let cancelled = {
        let mut state = state.borrow_mut();
        state.ref_count += 1;
        match state.idle_timer.take() {
            Some(timer) => {
                state.task_queue.cancel(timer);
                true
            }
            None => false,
        }
    };
    if cancelled {
        notify(state, |observer| observer.on_idle_timeout_cancelled());
    }
}

fn release_ref(state: &SharedState) {
    let (timeout, queue) = {
        let mut inner = state.borrow_mut();
        inner.ref_count -= 1;
        if inner.ref_count > 0 {
            return;
        }
        let Some(timeout) = inner.idle_timeout else {
            return;
        };
        (timeout, inner.task_queue.clone())
    };
    // The count hit zero and there is an idle timeout. Start the countdown.
    let weak = Rc::downgrade(state);
    let timer = queue.post_delayed(timeout, move || {
        if let Some(state) = weak.upgrade() {
            on_timer_expired(&state);
        }
    });
    let previous = state.borrow_mut().idle_timer.replace(timer);
    if let Some(previous) = previous {
        queue.cancel(previous);
    }
}

fn on_timer_expired(state: &SharedState) {
    notify(state, |observer| observer.on_idle_timeout());
    let receiver = state.borrow().receiver.as_ref().and_then(Weak::upgrade);
    if let Some(receiver) = receiver {
        receiver.request_close();
    }
}

impl ServiceKeepalive {
    /// Keeps `receiver` active. Without a receiver, or without an idle timeout,
    /// it only counts refs.
    pub fn new(
        receiver: Option<Weak<ServiceReceiver>>,
        idle_timeout: Option<TimeDelta>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(KeepaliveState {
                receiver,
                idle_timeout,
                idle_timer: None,
                observers: Vec::new(),
                ref_count: 0,
                task_queue,
            })),
        }
    }

    /// A new ref on this keepalive.
    pub fn create_ref(&self) -> Box<dyn ServiceKeepaliveRef> {
        add_ref(&self.state);
        Box::new(ServiceKeepaliveRefImpl::new(Rc::downgrade(&self.state)))
    }

    /// Whether there are no refs.
    pub fn has_no_refs(&self) -> bool {
        self.state.borrow().ref_count == 0
    }

    pub fn add_observer(&self, observer: &Rc<dyn ServiceKeepaliveObserver>) {
        self.state
            .borrow_mut()
            .observers
            .push(Rc::downgrade(observer));
    }

    pub fn remove_observer(&self, observer: &Rc<dyn ServiceKeepaliveObserver>) {
        let target = Rc::downgrade(observer);
        self.state
            .borrow_mut()
            .observers
            .retain(|entry| !Weak::ptr_eq(entry, &target));
    }
}
