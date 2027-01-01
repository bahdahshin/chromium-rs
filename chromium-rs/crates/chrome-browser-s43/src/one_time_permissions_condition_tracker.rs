// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/permissions/one_time_permissions_condition_tracker.{h,cc}`.
//!
//! A reference-counted tracker for a permission condition, such as active
//! origin pages or backgrounded tabs. When the last reference is released, the
//! factory waits for a delay and then calls a callback, unless a new reference
//! is taken first.
//!
//! Differences from the C++:
//! - `base::RefCounted` is `Rc`. The tracker runs its destruction callback in
//!   `Drop`.
//! - The C++ `scoped_refptr` to a tracker is `Rc<OneTimePermissionsConditionTracker>`.
//!   The map keeps a `Weak`, which is the same as the raw pointer of the C++
//!   map, because the destruction callback erases the map entry first.
//! - `base::OneShotTimer` is a delayed task of a [`TaskQueue`], and the timer
//!   is "running" while that task is pending. `SetTaskRunnerForTesting` is
//!   [`Factory::set_task_runner_for_testing`], and without it the timers run on
//!   the queue that the factory was given, which is the current sequence.
//! - The callbacks that the C++ binds with a `WeakPtr` to the factory hold a
//!   `Weak` of the factory's state. When the factory is dropped, its timers are
//!   cancelled, and a tracker released later does nothing.
//! - A timer that is replaced or erased is cancelled. In C++ destroying the
//!   `OneShotTimer` stops it.

// The maps are keyed by `Origin`, as the C++ `std::map<url::Origin, ...>` is.
// The origin's lazily made nonce takes part in the ordering there too, so the
// keys order the same way.
#![allow(clippy::mutable_key_type)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use url_s3::origin::Origin;

/// `OneTimePermissionsConditionTracker`: calls `on_destruction` when dropped.
pub struct OneTimePermissionsConditionTracker {
    /// `on_destruction_`. Taken and run once, when the tracker is dropped.
    on_destruction: Option<Box<dyn FnOnce()>>,
}

impl OneTimePermissionsConditionTracker {
    /// `explicit OneTimePermissionsConditionTracker(base::OnceClosure)`,
    /// made by `base::MakeRefCounted`.
    pub fn new(on_destruction: Option<Box<dyn FnOnce()>>) -> Rc<Self> {
        Rc::new(Self { on_destruction })
    }
}

impl Drop for OneTimePermissionsConditionTracker {
    /// `~OneTimePermissionsConditionTracker`.
    fn drop(&mut self) {
        if let Some(on_destruction) = self.on_destruction.take() {
            on_destruction();
        }
    }
}

/// `base::RepeatingCallback<void(const url::Origin&)>`.
pub type OnAllReferencesReleased = Rc<dyn Fn(&Origin)>;

/// The state of a [`Factory`]. It is shared with the callbacks by a `Weak`.
pub struct FactoryState {
    on_all_references_released: OnAllReferencesReleased,
    delay: TimeDelta,
    /// The queue of the current sequence, used when no task runner is set.
    queue: TaskQueue,
    /// `task_runner_`, set by `set_task_runner_for_testing`.
    task_runner: Option<TaskQueue>,
    /// `map_`: the trackers that are alive, by origin.
    map: BTreeMap<Origin, Weak<OneTimePermissionsConditionTracker>>,
    /// `timers_map_`: the timers that are waiting, by origin, with the queue
    /// they run on.
    timers: BTreeMap<Origin, (TaskQueue, TaskId)>,
}

/// `OneTimePermissionsConditionTracker::Factory`: makes the trackers of each
/// origin and calls `on_all_references_released` after the delay.
pub struct Factory {
    state: Rc<RefCell<FactoryState>>,
}

/// A `WeakPtr` of a [`Factory`], for the callbacks that it is given.
#[derive(Clone)]
pub struct FactoryHandle {
    state: Weak<RefCell<FactoryState>>,
}

impl FactoryHandle {
    /// `New(origin)` of the factory, or `None` if the factory is gone.
    pub fn new_tracker(&self, origin: &Origin) -> Option<Rc<OneTimePermissionsConditionTracker>> {
        let state = self.state.upgrade()?;
        Some(new_tracker_in(&state, origin))
    }
}

impl Factory {
    /// `Factory(RepeatingCallback, base::TimeDelta)`. `queue` is the queue of
    /// the current sequence, which runs the timers.
    pub fn new(
        on_all_references_released: OnAllReferencesReleased,
        delay: TimeDelta,
        queue: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(FactoryState {
                on_all_references_released,
                delay,
                queue,
                task_runner: None,
                map: BTreeMap::new(),
                timers: BTreeMap::new(),
            })),
        }
    }

    /// `New(origin)`: the tracker of `origin`, which is made if there is none.
    /// A timer that waits for `origin` is cancelled.
    pub fn new_tracker(&self, origin: &Origin) -> Rc<OneTimePermissionsConditionTracker> {
        new_tracker_in(&self.state, origin)
    }

    /// `SetTaskRunnerForTesting`: the timers made from now on run on `queue`.
    pub fn set_task_runner_for_testing(&self, queue: TaskQueue) {
        self.state.borrow_mut().task_runner = Some(queue);
    }

    /// A `WeakPtr` of this factory.
    pub fn handle(&self) -> FactoryHandle {
        FactoryHandle {
            state: Rc::downgrade(&self.state),
        }
    }
}

impl Drop for Factory {
    /// `~Factory() = default`: destroying the timers stops them.
    fn drop(&mut self) {
        let timers = std::mem::take(&mut self.state.borrow_mut().timers);
        for (queue, id) in timers.into_values() {
            queue.cancel(id);
        }
    }
}

/// `Factory::New`, on the shared state.
fn new_tracker_in(
    state: &Rc<RefCell<FactoryState>>,
    origin: &Origin,
) -> Rc<OneTimePermissionsConditionTracker> {
    let existing = state.borrow().map.get(origin).and_then(Weak::upgrade);
    if let Some(existing) = existing {
        return existing;
    }

    // `timers_map_.erase(origin)`: destroying the timer stops it.
    let removed = state.borrow_mut().timers.remove(origin);
    if let Some((queue, id)) = removed {
        queue.cancel(id);
    }

    let weak_state = Rc::downgrade(state);
    let destroyed_origin = origin.clone();
    let tracker = OneTimePermissionsConditionTracker::new(Some(Box::new(move || {
        // The C++ binds this with a `WeakPtr` to the factory.
        if let Some(state) = weak_state.upgrade() {
            on_tracker_destroyed(&state, destroyed_origin);
        }
    })));
    state
        .borrow_mut()
        .map
        .insert(origin.clone(), Rc::downgrade(&tracker));
    tracker
}

/// `Factory::OnTrackerDestroyed`: starts the timer for `origin`.
fn on_tracker_destroyed(state: &Rc<RefCell<FactoryState>>, origin: Origin) {
    let (on_all_references_released, queue, delay) = {
        let mut st = state.borrow_mut();
        // Erase the map entry first, so that no entry points to a dead tracker.
        st.map.remove(&origin);
        let queue = st.task_runner.clone().unwrap_or_else(|| st.queue.clone());
        (Rc::clone(&st.on_all_references_released), queue, st.delay)
    };

    let weak_state = Rc::downgrade(state);
    let timer_origin = origin.clone();
    let id = queue.post_delayed(delay, move || {
        // The timer is destroyed with the factory, so the callback is not run then.
        let Some(state) = weak_state.upgrade() else {
            return;
        };
        on_all_references_released(&timer_origin);
        erase_timer(&state, &timer_origin);
    });

    // `timers_map_[origin] = std::move(timer)`: the old timer is destroyed.
    let old = state
        .borrow_mut()
        .timers
        .insert(origin, (queue.clone(), id));
    if let Some((old_queue, old_id)) = old {
        old_queue.cancel(old_id);
    }
}

/// `Factory::EraseTimer`: erases the timer of `origin` unless it is running again.
fn erase_timer(state: &Rc<RefCell<FactoryState>>, origin: &Origin) {
    let mut st = state.borrow_mut();
    let still_running = match st.timers.get(origin) {
        Some((queue, id)) => queue.is_pending(*id),
        None => return,
    };
    if !still_running {
        st.timers.remove(origin);
    }
}
