// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/compositor/compositor_lock.h` and `ui/compositor/compositor_lock.cc`.
//!
//! A [`CompositorLock`] prevents commits to the compositor tree while an
//! asynchronous event is awaited. The [`CompositorLockManager`] keeps track of
//! the locks that are held, and times them out.
//!
//! The C++ manager and the locks point at each other: the manager keeps raw
//! pointers to the locks, and each lock keeps a weak pointer to the manager.
//! Here the state that both share is an `Rc` of [`LockState`], held by the
//! lock and weakly by the manager, and an `Rc<RefCell<ManagerState>>` held by
//! the manager and weakly by the locks. Nothing borrows the manager's state
//! while a release callback or a client is called.
//!
//! The client is held weakly, so a lock does not keep its client alive. The
//! C++ lock holds a raw pointer that the caller must keep valid, and the
//! Rust lock does not call a client that has been dropped.
//!
//! The timeout task is posted to the [`TaskQueue`]. The C++ invalidates the
//! weak pointer of that task, which then does nothing when it runs. Here the
//! task is cancelled instead, which has the same effect.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// Implemented by clients which take compositor lock (`CompositorLockClient`).
/// Used to notify the client when their lock times out.
pub trait CompositorLockClient {
    /// Called if the CompositorLock ends before being destroyed due to timeout.
    fn compositor_lock_timed_out(&self);
}

/// The state that a lock shares with the manager.
struct LockState {
    // `client_`. The client is not owned.
    client: Option<Weak<dyn CompositorLockClient>>,
    // `release_callback_`. It runs once: when the lock is destroyed or times
    // out.
    release_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    // `manager_`. It is cleared when the lock times out.
    manager: RefCell<Option<Weak<RefCell<ManagerState>>>>,
}

/// The state of a manager (`CompositorLockManager`).
struct ManagerState {
    // `task_runner_`: the queue on which timeouts run.
    task_runner: TaskQueue,
    // `scheduled_timeout_`: the estimated time that the locks will time out.
    // The zero value stands for the null `base::TimeTicks`.
    scheduled_timeout: TimeTicks,
    // `allow_locks_to_extend_timeout_`: if true, the `scheduled_timeout` might
    // be recalculated and extended.
    allow_locks_to_extend_timeout: bool,
    // `active_locks_`: the locks that are held externally.
    active_locks: Vec<Weak<LockState>>,
    // The timeout task posted by the last extension of the timeout. It is
    // cancelled when the timeout is extended again or all locks have ended.
    lock_timeout_task: Option<TaskId>,
}

/// A helper class used to manage compositor locks. Should be created and used
/// by classes which want to provide compositor locking.
pub struct CompositorLockManager {
    state: Rc<RefCell<ManagerState>>,
}

/// A lock on the compositor (`CompositorLock`). Don't create it directly: use
/// [`CompositorLockManager::get_compositor_lock`].
pub struct CompositorLock {
    state: Rc<LockState>,
}

impl CompositorLockManager {
    /// `CompositorLockManager(scoped_refptr<SingleThreadTaskRunner>)`.
    pub fn new(task_runner: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(ManagerState {
                task_runner,
                scheduled_timeout: TimeTicks::default(),
                allow_locks_to_extend_timeout: false,
                active_locks: Vec::new(),
                lock_timeout_task: None,
            })),
        }
    }

    /// Creates a compositor lock. If the timeout is zero, then no timeout is
    /// used. Runs `release_callback` on timeout or when the returned
    /// [`CompositorLock`] is destroyed. `client`, if any, is told of the
    /// timeout.
    pub fn get_compositor_lock(
        &self,
        client: Option<&Rc<dyn CompositorLockClient>>,
        timeout: TimeDelta,
        release_callback: impl FnOnce() + 'static,
    ) -> Box<CompositorLock> {
        let lock = Rc::new(LockState {
            client: client.map(Rc::downgrade),
            release_callback: RefCell::new(Some(Box::new(release_callback))),
            manager: RefCell::new(Some(Rc::downgrade(&self.state))),
        });

        let mut state = self.state.borrow_mut();
        let was_empty = state.active_locks.is_empty();
        state.active_locks.push(Rc::downgrade(&lock));

        let mut should_extend_timeout = false;
        if (was_empty || state.allow_locks_to_extend_timeout) && timeout != TimeDelta::ZERO {
            let time_to_timeout = state.task_runner.now_ticks() + timeout;
            // For the first lock, `scheduled_timeout_` is null, so
            // `time_to_timeout` is always larger. It is ok to invalidate the
            // timeout task of the earlier lock.
            if time_to_timeout > state.scheduled_timeout {
                state.scheduled_timeout = time_to_timeout;
                should_extend_timeout = true;
                if let Some(task) = state.lock_timeout_task.take() {
                    state.task_runner.cancel(task);
                }
            }
        }

        if should_extend_timeout {
            // The timeout task holds a weak pointer to the manager, so it does
            // nothing once the manager is gone.
            let weak_state = Rc::downgrade(&self.state);
            let task = state.task_runner.post_delayed(timeout, move || {
                if let Some(state) = weak_state.upgrade() {
                    timeout_locks(&state);
                }
            });
            state.lock_timeout_task = Some(task);
        }
        drop(state);

        Box::new(CompositorLock { state: lock })
    }

    /// `set_allow_locks_to_extend_timeout`.
    pub fn set_allow_locks_to_extend_timeout(&self, allowed: bool) {
        self.state.borrow_mut().allow_locks_to_extend_timeout = allowed;
    }

    /// `IsLocked()`: true while a lock is held.
    pub fn is_locked(&self) -> bool {
        !self.state.borrow().active_locks.is_empty()
    }

    /// `TimeoutLocksForTesting()`.
    pub fn timeout_locks_for_testing(&self) {
        timeout_locks(&self.state);
    }
}

/// `CompositorLockManager::TimeoutLocks()`: causes all active locks to be timed
/// out.
fn timeout_locks(state: &Rc<RefCell<ManagerState>>) {
    // Make a copy, we're going to cause `active_locks` to become empty. The
    // borrow of the state ends before any lock is timed out.
    let locks: Vec<Rc<LockState>> = state
        .borrow()
        .active_locks
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for lock in &locks {
        timeout_lock(lock, state);
    }
    assert!(
        state.borrow().active_locks.is_empty(),
        "CHECK(active_locks_.empty())"
    );
}

/// `CompositorLockManager::RemoveCompositorLock()`: removes the lock from the
/// active locks, and cancels the timeout when no lock is left.
fn remove_compositor_lock(state: &Rc<RefCell<ManagerState>>, lock: &Rc<LockState>) {
    let target = Rc::downgrade(lock);
    let cancelled = {
        let mut state = state.borrow_mut();
        state
            .active_locks
            .retain(|active| active.strong_count() > 0 && !active.ptr_eq(&target));
        if state.active_locks.is_empty() {
            state.scheduled_timeout = TimeTicks::default();
            state
                .lock_timeout_task
                .take()
                .map(|task| (state.task_runner.clone(), task))
        } else {
            None
        }
    };
    // The task is cancelled once the borrow has ended.
    if let Some((task_runner, task)) = cancelled {
        task_runner.cancel(task);
    }
}

/// `CompositorLock::TimeoutLock()`: ends the lock because of a timeout.
///
/// `manager` is the manager that holds the lock in its active locks.
fn timeout_lock(lock: &Rc<LockState>, manager: &Rc<RefCell<ManagerState>>) {
    let release = lock.release_callback.borrow_mut().take();
    if let Some(release) = release {
        release();
    }
    remove_compositor_lock(manager, lock);
    *lock.manager.borrow_mut() = None;
    let client = lock.client.as_ref().and_then(Weak::upgrade);
    if let Some(client) = client {
        client.compositor_lock_timed_out();
    }
}

impl Drop for CompositorLock {
    /// `CompositorLock::~CompositorLock()`: runs the release callback, and
    /// removes the lock from its manager if the manager is still alive.
    fn drop(&mut self) {
        let release = self.state.release_callback.borrow_mut().take();
        if let Some(release) = release {
            release();
        }
        let manager = self.state.manager.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(manager) = manager {
            remove_compositor_lock(&manager, &self.state);
        }
    }
}

#[cfg(test)]
mod tests;
