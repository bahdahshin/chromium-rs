// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/websocket_endpoint_lock_manager.{h,cc}`.
//!
//! The C++ `EndpointLock` objects are linked into the waiter lists of the
//! manager with raw pointers. Here each `EndpointLock` has an id, and the
//! manager keeps the holder id and the waiters (with their callbacks). The
//! `EndpointLock` refers to the manager through a weak reference, so a lock
//! that outlives the manager does nothing when it is dropped.
//!
//! The delayed unlock is a posted task, through [`TaskRunner`]. The task holds
//! a weak reference to the manager, as the C++ task holds a weak pointer.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;

/// `ERR_IO_PENDING`.
const ERR_IO_PENDING: i32 = net_base_s2::net_error_list::ERR_IO_PENDING;

/// `OK`.
const OK: i32 = 0;

/// `kUnlockDelayInMs`.
const UNLOCK_DELAY_IN_MS: i64 = 10;

/// The key of a lock: the endpoint and the network anonymization key.
type LockKey = (IPEndPoint, NetworkAnonymizationKey);

/// An id of an `EndpointLock`. The ids are unique in one manager.
pub type EndpointLockId = u64;

/// `base::SingleThreadTaskRunner` with a delay: the posted tasks run after the
/// delay on the thread of the manager.
pub trait TaskRunner {
    /// `PostDelayedTask`. It must not run or drop the task before it returns.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
}

/// A waiter of a locked endpoint, with the callback for when it gets the lock.
struct Waiter {
    id: EndpointLockId,
    lock_callback: Box<dyn FnOnce()>,
}

/// `WebSocketEndpointLockManager::LockInfo`.
#[derive(Default)]
struct LockInfo {
    /// The waiters, in the order they were added.
    queue: VecDeque<Waiter>,
    /// The holder of the lock, or `None` if the lock is not held.
    endpoint_lock: Option<EndpointLockId>,
}

struct Inner {
    lock_info_map: BTreeMap<LockKey, LockInfo>,
    unlock_delay: TimeDelta,
    pending_unlock_count: usize,
    task_runner: Rc<dyn TaskRunner>,
    /// `kPartitionWebSocketEndpointLocksByNetworkAnonymizationKey`. When it is
    /// off, the network anonymization key is not part of the lock key.
    partition_by_network_anonymization_key: bool,
    next_id: EndpointLockId,
    /// A weak reference to the manager, for the posted tasks.
    self_weak: Option<Weak<RefCell<Inner>>>,
}

impl Inner {
    /// `SanitizeNak()`.
    fn sanitize_nak(&self, nak: &NetworkAnonymizationKey) -> NetworkAnonymizationKey {
        if self.partition_by_network_anonymization_key {
            nak.clone()
        } else {
            NetworkAnonymizationKey::default()
        }
    }

    /// `LockEndpoint(key, endpoint_lock)`. Returns `OK` if the lock is taken
    /// now, and `ERR_IO_PENDING` if the waiter is queued. An unused callback is
    /// returned too, so that it is dropped after the borrow of the manager.
    fn lock_endpoint(
        &mut self,
        key: &LockKey,
        id: EndpointLockId,
        lock_callback: Box<dyn FnOnce()>,
    ) -> (i32, Option<Box<dyn FnOnce()>>) {
        if let Some(lock_info) = self.lock_info_map.get_mut(key) {
            // The endpoint has an entry, so the caller waits in the queue.
            lock_info.queue.push_back(Waiter { id, lock_callback });
            return (ERR_IO_PENDING, None);
        }
        // The endpoint is not locked: this caller holds the lock.
        self.lock_info_map.insert(
            key.clone(),
            LockInfo {
                queue: VecDeque::new(),
                endpoint_lock: Some(id),
            },
        );
        (OK, Some(lock_callback))
    }

    /// `UnlockEndpointInternal()`: clears the holder and posts the delayed
    /// unlock.
    fn unlock_endpoint_internal(&mut self, key: &LockKey) {
        if let Some(lock_info) = self.lock_info_map.get_mut(key) {
            lock_info.endpoint_lock = None;
        }
        self.unlock_endpoint_after_delay(key);
    }

    /// `UnlockEndpointAfterDelay()`. The delayed task calls
    /// `delayed_unlock_endpoint` on the manager, if it is still alive.
    fn unlock_endpoint_after_delay(&mut self, key: &LockKey) {
        self.pending_unlock_count += 1;
        let weak: Weak<RefCell<Inner>> = match self.self_weak.clone() {
            Some(weak) => weak,
            None => return,
        };
        let key = key.clone();
        let task: Box<dyn FnOnce()> = Box::new(move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            // Run the callback of the next waiter after the borrow ends, so that
            // the callback can use the manager again.
            let callback = inner.borrow_mut().delayed_unlock_endpoint(&key);
            if let Some(callback) = callback {
                callback();
            }
        });
        let task_runner = Rc::clone(&self.task_runner);
        let delay = self.unlock_delay;
        task_runner.post_delayed_task(delay, task);
    }

    /// `DelayedUnlockEndpoint()`. Removes the entry, or gives the lock to the
    /// next waiter. Returns the callback of that waiter, which the caller runs
    /// after the borrow of the manager ends.
    fn delayed_unlock_endpoint(&mut self, key: &LockKey) -> Option<Box<dyn FnOnce()>> {
        self.pending_unlock_count = self.pending_unlock_count.saturating_sub(1);
        let lock_info = self.lock_info_map.get_mut(key)?;
        if lock_info.queue.is_empty() {
            self.lock_info_map.remove(key);
            return None;
        }
        // The next waiter gets the lock, and its callback runs.
        let waiter = lock_info.queue.pop_front()?;
        lock_info.endpoint_lock = Some(waiter.id);
        Some(waiter.lock_callback)
    }

    /// The release of an `EndpointLock` that is dropped. A holder unlocks the
    /// endpoint, and a waiter leaves the queue. The caller drops the returned
    /// waiter after the borrow of the manager, because its callback may own
    /// another `EndpointLock`.
    fn drop_endpoint_lock(&mut self, key: &LockKey, id: EndpointLockId) -> Option<Waiter> {
        let lock_info = self.lock_info_map.get_mut(key)?;
        if lock_info.endpoint_lock == Some(id) {
            self.unlock_endpoint_internal(key);
            return None;
        }
        let index = lock_info.queue.iter().position(|w| w.id == id)?;
        lock_info.queue.remove(index)
    }
}

/// `WebSocketEndpointLockManager`: serializes the WebSocket connections to one
/// endpoint. A lock is released a short delay after the holder lets go, and
/// the next waiter gets it then.
pub struct WebSocketEndpointLockManager {
    inner: Rc<RefCell<Inner>>,
}

impl WebSocketEndpointLockManager {
    /// `WebSocketEndpointLockManager()`. The delayed tasks go through
    /// `task_runner`. `partition_by_network_anonymization_key` is the state of
    /// `kPartitionWebSocketEndpointLocksByNetworkAnonymizationKey`.
    pub fn new(
        task_runner: Rc<dyn TaskRunner>,
        partition_by_network_anonymization_key: bool,
    ) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            lock_info_map: BTreeMap::new(),
            unlock_delay: TimeDelta::from_millis(UNLOCK_DELAY_IN_MS),
            pending_unlock_count: 0,
            task_runner,
            partition_by_network_anonymization_key,
            next_id: 1,
            self_weak: None,
        }));
        inner.borrow_mut().self_weak = Some(Rc::downgrade(&inner));
        Self { inner }
    }

    /// `UnlockEndpoint()`. Releases the lock of the endpoint, if it is held.
    pub fn unlock_endpoint(
        &self,
        endpoint: &IPEndPoint,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        let mut inner = self.inner.borrow_mut();
        let key = (
            endpoint.clone(),
            inner.sanitize_nak(network_anonymization_key),
        );
        let held = inner
            .lock_info_map
            .get(&key)
            .is_some_and(|lock_info| lock_info.endpoint_lock.is_some());
        if held {
            inner.unlock_endpoint_internal(&key);
        }
    }

    /// `IsEmpty()`: true if no endpoint is locked or waiting.
    pub fn is_empty(&self) -> bool {
        self.inner.borrow().lock_info_map.is_empty()
    }

    /// `SetUnlockDelayForTesting()`. Returns the old delay.
    pub fn set_unlock_delay_for_testing(&self, new_delay: TimeDelta) -> TimeDelta {
        let mut inner = self.inner.borrow_mut();
        std::mem::replace(&mut inner.unlock_delay, new_delay)
    }

    /// The number of delayed unlocks that are posted and have not run.
    pub fn pending_unlock_count(&self) -> usize {
        self.inner.borrow().pending_unlock_count
    }
}

impl Drop for WebSocketEndpointLockManager {
    /// `~WebSocketEndpointLockManager()`: every lock map entry has a pending
    /// unlock.
    fn drop(&mut self) {
        let inner = self.inner.borrow();
        debug_assert_eq!(inner.lock_info_map.len(), inner.pending_unlock_count);
    }
}

/// `WebSocketEndpointLockManager::EndpointLock`: a request for the lock of an
/// endpoint. A held lock is released when the object is dropped.
pub struct EndpointLock {
    manager: Weak<RefCell<Inner>>,
    id: EndpointLockId,
    endpoint: IPEndPoint,
    network_anonymization_key: NetworkAnonymizationKey,
}

impl EndpointLock {
    /// `EndpointLock(manager, endpoint, nak)`.
    pub fn new(
        manager: &WebSocketEndpointLockManager,
        endpoint: IPEndPoint,
        network_anonymization_key: NetworkAnonymizationKey,
    ) -> Self {
        let (id, sanitized) = {
            let mut inner = manager.inner.borrow_mut();
            let id = inner.next_id;
            inner.next_id += 1;
            (id, inner.sanitize_nak(&network_anonymization_key))
        };
        Self {
            manager: Rc::downgrade(&manager.inner),
            id,
            endpoint,
            network_anonymization_key: sanitized,
        }
    }

    /// `LockEndpoint(lock_callback)`. Returns `OK` if the lock is taken now.
    /// Otherwise the callback runs when the lock is given to this object, and
    /// the result is `ERR_IO_PENDING`.
    ///
    /// The manager must still exist. Without it there is nothing to lock, and
    /// the result is `OK`. In C++ this would use a dangling pointer.
    pub fn lock_endpoint(&mut self, lock_callback: Box<dyn FnOnce()>) -> i32 {
        let Some(manager) = self.manager.upgrade() else {
            return OK;
        };
        let key: LockKey = (
            self.endpoint.clone(),
            self.network_anonymization_key.clone(),
        );
        // The callback is kept only if the caller waits.
        let (result, unused_callback) =
            manager
                .borrow_mut()
                .lock_endpoint(&key, self.id, lock_callback);
        drop(unused_callback);
        result
    }
}

impl Drop for EndpointLock {
    /// `~EndpointLock()`: a waiter leaves the queue, and a holder unlocks.
    fn drop(&mut self) {
        let Some(manager) = self.manager.upgrade() else {
            return;
        };
        let key: LockKey = (
            self.endpoint.clone(),
            self.network_anonymization_key.clone(),
        );
        let waiter = manager.borrow_mut().drop_endpoint_lock(&key, self.id);
        drop(waiter);
    }
}
