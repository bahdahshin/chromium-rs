// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/internal/background_service/navigation_monitor_impl.{h,cc}`.
//!
//! The C++ class posts its delayed work to the current default task runner,
//! and cancels it with `CancelableOnceClosure`. Here the work is posted to a
//! [`TaskQueue`], and it is cancelled with the [`TaskId`] that `post_delayed`
//! returns. The callbacks hold a `Weak` to the monitor, as the C++ callbacks
//! hold a `WeakPtr`.
//!
//! The C++ `GetWeakPtr()` gives a `WeakPtr` that `Shutdown()` invalidates. Here
//! the monitor keeps an anchor object, which implements the trait, and hands
//! out a `Weak` to that anchor. `Shutdown()` drops the anchor, so the `Weak`
//! stops upgrading. A later `get_weak_ptr()` makes a new anchor, as in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_download_s1::config::{
    DEFAULT_NAVIGATION_COMPLETION_DELAY, DEFAULT_NAVIGATION_TIMEOUT_DELAY,
};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_signin_s13::navigation_monitor::{
    NavigationEvent, NavigationMonitor, NavigationMonitorObserver,
};

/// The state of a monitor, which the C++ class keeps in its members.
struct State {
    /// `observer_`. Held weakly: the observer may be gone.
    observer: Option<Weak<dyn NavigationMonitorObserver>>,
    /// `current_navigation_count_`.
    current_navigation_count: i32,
    /// `navigation_finished_callback_`: the pending task, if any.
    navigation_finished_task: Option<TaskId>,
    /// `backup_navigation_finished_callback_`: the pending task, if any.
    backup_navigation_finished_task: Option<TaskId>,
    navigation_completion_delay: TimeDelta,
    navigation_timeout_delay: TimeDelta,
}

/// The object that `get_weak_ptr()` hands out. It forwards the calls to the
/// monitor while the monitor is alive.
pub struct NavigationMonitorAnchor {
    target: Weak<NavigationMonitorImpl>,
    weak_self: Weak<NavigationMonitorAnchor>,
}

/// `NavigationMonitorImpl`. Create it with [`NavigationMonitorImpl::new`].
///
/// The tasks that it posts hold a `Weak` to the monitor, so the monitor is
/// released when its owner drops it.
pub struct NavigationMonitorImpl {
    queue: TaskQueue,
    weak_self: Weak<NavigationMonitorImpl>,
    state: RefCell<State>,
    anchor: RefCell<Option<Rc<NavigationMonitorAnchor>>>,
}

impl NavigationMonitorImpl {
    /// `NavigationMonitorImpl()`. The delays are the defaults until
    /// [`NavigationMonitor::configure`] is called. The work runs on `queue`.
    pub fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            queue,
            weak_self: weak_self.clone(),
            state: RefCell::new(State {
                observer: None,
                current_navigation_count: 0,
                navigation_finished_task: None,
                backup_navigation_finished_task: None,
                navigation_completion_delay: DEFAULT_NAVIGATION_COMPLETION_DELAY,
                navigation_timeout_delay: DEFAULT_NAVIGATION_TIMEOUT_DELAY,
            }),
            anchor: RefCell::new(None),
        })
    }

    /// `Shutdown()`: drops the observer, cancels the pending work and
    /// invalidates the weak pointers that `get_weak_ptr` gave out.
    pub fn shutdown(&self) {
        let (finished, backup) = {
            let mut state = self.state.borrow_mut();
            state.observer = None;
            (
                state.navigation_finished_task.take(),
                state.backup_navigation_finished_task.take(),
            )
        };
        self.cancel(finished);
        self.cancel(backup);
        *self.anchor.borrow_mut() = None;
    }

    /// `SetObserver(observer)`. The observer is told of the current state at once.
    pub fn set_observer(&self, observer: Option<Weak<dyn NavigationMonitorObserver>>) {
        let current = {
            let mut state = self.state.borrow_mut();
            state.observer = observer;
            state.observer.as_ref().and_then(Weak::upgrade)
        };
        if let Some(observer) = current {
            observer.on_navigation_event();
        }
    }

    /// `OnNavigationEvent(event)`.
    pub fn on_navigation_event(&self, event: NavigationEvent) {
        if event == NavigationEvent::StartNavigation {
            {
                let mut state = self.state.borrow_mut();
                state.current_navigation_count = state.current_navigation_count.saturating_add(1);
            }
            if let Some(observer) = self.observer() {
                observer.on_navigation_event();
            }
            let finished = self.state.borrow_mut().navigation_finished_task.take();
            self.cancel(finished);
            self.schedule_backup_task();
            return;
        }

        let count = self.state.borrow().current_navigation_count;
        if count == 0 {
            // Somehow we didn't record the beginning of the navigation. No need to
            // take any action.
            let (backup, finished) = {
                let mut state = self.state.borrow_mut();
                (
                    state.backup_navigation_finished_task.take(),
                    state.navigation_finished_task.take(),
                )
            };
            self.cancel(backup);
            self.cancel(finished);
            return;
        }

        let remaining = {
            let mut state = self.state.borrow_mut();
            state.current_navigation_count -= 1;
            state.current_navigation_count
        };
        if remaining == 0 {
            self.notify_navigation_finished();
        }
    }

    /// `IsNavigationInProgress()`.
    pub fn is_navigation_in_progress(&self) -> bool {
        self.state.borrow().current_navigation_count > 0
    }

    /// `Configure(completion_delay, timeout_delay)`.
    pub fn configure(
        &self,
        navigation_completion_delay: TimeDelta,
        navigation_timeout_delay: TimeDelta,
    ) {
        let mut state = self.state.borrow_mut();
        state.navigation_completion_delay = navigation_completion_delay;
        state.navigation_timeout_delay = navigation_timeout_delay;
    }

    /// The weak pointer of the monitor, as a `NavigationMonitor`.
    pub fn weak_anchor(&self) -> Weak<dyn NavigationMonitor> {
        let mut anchor = self.anchor.borrow_mut();
        let anchor =
            anchor.get_or_insert_with(|| NavigationMonitorAnchor::new(self.weak_self.clone()));
        let weak: Weak<NavigationMonitorAnchor> = Rc::downgrade(anchor);
        weak
    }

    /// The observer, if it is set and alive. The borrow of the state ends
    /// before the caller calls it.
    fn observer(&self) -> Option<Rc<dyn NavigationMonitorObserver>> {
        self.state
            .borrow()
            .observer
            .as_ref()
            .and_then(Weak::upgrade)
    }

    /// `NotifyNavigationFinished()`.
    fn notify_navigation_finished(&self) {
        let (backup, delay) = {
            let mut state = self.state.borrow_mut();
            (
                state.backup_navigation_finished_task.take(),
                state.navigation_completion_delay,
            )
        };
        self.cancel(backup);
        self.reset_finished_task(delay, |state| &mut state.navigation_finished_task);

        if let Some(observer) = self.observer() {
            observer.on_navigation_completed();
        }
    }

    /// `OnNavigationFinished()`: the timeout or the completion delay has passed.
    fn on_navigation_finished(&self) {
        // Reset the counter to handle timeout.
        self.state.borrow_mut().current_navigation_count = 0;
        if let Some(observer) = self.observer() {
            observer.on_navigation_event();
        }
    }

    /// `ScheduleBackupTask()`.
    fn schedule_backup_task(&self) {
        let delay = self.state.borrow().navigation_timeout_delay;
        self.reset_finished_task(delay, |state| &mut state.backup_navigation_finished_task);
    }

    /// `CancelableOnceClosure::Reset` of one of the two slots: cancels the
    /// pending task, then posts `on_navigation_finished` after `delay`.
    fn reset_finished_task(&self, delay: TimeDelta, slot: fn(&mut State) -> &mut Option<TaskId>) {
        let previous = {
            let mut state = self.state.borrow_mut();
            slot(&mut state).take()
        };
        self.cancel(previous);

        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(delay, move || {
            if let Some(monitor) = weak.upgrade() {
                monitor.on_navigation_finished();
            }
        });
        *slot(&mut self.state.borrow_mut()) = Some(id);
    }

    fn cancel(&self, task: Option<TaskId>) {
        if let Some(task) = task {
            self.queue.cancel(task);
        }
    }
}

impl NavigationMonitorAnchor {
    fn new(target: Weak<NavigationMonitorImpl>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            target,
            weak_self: weak_self.clone(),
        })
    }
}

impl KeyedService for NavigationMonitorImpl {}

impl KeyedService for NavigationMonitorAnchor {}

impl NavigationMonitor for NavigationMonitorImpl {
    fn set_observer(&mut self, observer: Option<Weak<dyn NavigationMonitorObserver>>) {
        NavigationMonitorImpl::set_observer(self, observer);
    }

    fn on_navigation_event(&mut self, event: NavigationEvent) {
        NavigationMonitorImpl::on_navigation_event(self, event);
    }

    fn is_navigation_in_progress(&self) -> bool {
        NavigationMonitorImpl::is_navigation_in_progress(self)
    }

    fn configure(
        &mut self,
        navigation_completion_delay: TimeDelta,
        navigation_timeout_delay: TimeDelta,
    ) {
        NavigationMonitorImpl::configure(
            self,
            navigation_completion_delay,
            navigation_timeout_delay,
        );
    }

    fn get_weak_ptr(&self) -> Weak<dyn NavigationMonitor> {
        self.weak_anchor()
    }
}

impl NavigationMonitor for NavigationMonitorAnchor {
    fn set_observer(&mut self, observer: Option<Weak<dyn NavigationMonitorObserver>>) {
        if let Some(target) = self.target.upgrade() {
            NavigationMonitorImpl::set_observer(&target, observer);
        }
    }

    fn on_navigation_event(&mut self, event: NavigationEvent) {
        if let Some(target) = self.target.upgrade() {
            NavigationMonitorImpl::on_navigation_event(&target, event);
        }
    }

    fn is_navigation_in_progress(&self) -> bool {
        self.target
            .upgrade()
            .is_some_and(|target| NavigationMonitorImpl::is_navigation_in_progress(&target))
    }

    fn configure(
        &mut self,
        navigation_completion_delay: TimeDelta,
        navigation_timeout_delay: TimeDelta,
    ) {
        if let Some(target) = self.target.upgrade() {
            NavigationMonitorImpl::configure(
                &target,
                navigation_completion_delay,
                navigation_timeout_delay,
            );
        }
    }

    fn get_weak_ptr(&self) -> Weak<dyn NavigationMonitor> {
        self.weak_self.clone()
    }
}

#[cfg(test)]
#[path = "navigation_monitor_impl_tests.rs"]
mod tests;
