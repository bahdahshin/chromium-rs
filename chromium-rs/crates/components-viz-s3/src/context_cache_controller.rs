// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/gpu/context_cache_controller.{h,cc}`.
//!
//! The controller runs on one thread. Idle callbacks are posted to the
//! [`TaskQueue`] that it is given, and hold only a `Weak` reference to it.

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use gpu_command_buffer_s1::context_support::ContextSupport;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `kIdleCleanupDelaySeconds`.
const IDLE_CLEANUP_DELAY_SECONDS: i64 = 1;

/// The `base::Lock` that the owning ContextProvider holds while it uses its
/// context. The controller asserts that it is held, and when an idle callback
/// runs it tries to take it.
pub trait ContextLock {
    /// `AssertAcquired()`.
    fn assert_acquired(&self);

    /// `Try()`: takes the lock if it is free, and returns whether it was taken.
    fn try_lock(&self) -> bool;

    /// `Release()`.
    fn release(&self);
}

/// `ContextCacheController::ScopedToken`: a client's claim on visibility or on
/// being busy. It must be handed back with `client_became_not_visible` or
/// `client_became_not_busy`. Dropping an unreleased token is a debug assertion
/// failure, as the `DCHECK` in the C++ destructor.
#[derive(Debug)]
pub struct ScopedToken {
    released: bool,
}

/// `ContextCacheController::ScopedVisibility`.
pub type ScopedVisibility = ScopedToken;

/// `ContextCacheController::ScopedBusy`.
pub type ScopedBusy = ScopedToken;

impl ScopedToken {
    fn new() -> Self {
        Self { released: false }
    }

    /// `Release()`.
    fn release(&mut self) {
        debug_assert!(!self.released);
        self.released = true;
    }
}

impl Drop for ScopedToken {
    fn drop(&mut self) {
        debug_assert!(self.released);
    }
}

#[derive(Default)]
struct State {
    /// The visibility that a client gave back during shutdown.
    held_visibility: Option<Box<ScopedToken>>,
    /// Set with [`ContextCacheController::set_lock`].
    context_lock: Option<Rc<dyn ContextLock>>,
    num_clients_visible: u32,
    num_clients_busy: u32,
    callback_pending: bool,
    /// Called when the visibility of all clients changes.
    on_clients_visibility_changed_cb: Option<Rc<dyn Fn(bool)>>,
}

struct Inner {
    context_support: Rc<dyn ContextSupport>,
    /// `task_runner_`. Without one, no idle callbacks are posted.
    task_runner: Option<TaskQueue>,
    /// The generation of the pending idle callbacks. A callback that finds
    /// another generation does nothing.
    current_idle_generation: Cell<u32>,
    state: RefCell<State>,
}

/// `viz::ContextCacheController`: clears cached data on a context when its
/// clients become invisible, or when they become idle.
///
/// Visibility and busy state are counted over all clients. Cleanup is
/// triggered when the last visible client goes away, and after one second
/// with no busy client.
pub struct ContextCacheController {
    inner: Rc<Inner>,
}

impl ContextCacheController {
    /// `ContextCacheController(context_support, task_runner)`.
    pub fn new(context_support: Rc<dyn ContextSupport>, task_runner: Option<TaskQueue>) -> Self {
        Self {
            inner: Rc::new(Inner {
                context_support,
                task_runner,
                current_idle_generation: Cell::new(0),
                state: RefCell::new(State::default()),
            }),
        }
    }

    /// `SetLock(lock)`. Pass `None` to use no lock.
    pub fn set_lock(&self, lock: Option<Rc<dyn ContextLock>>) {
        self.inner.state.borrow_mut().context_lock = lock;
    }

    /// `ClientBecameVisible()`. The returned token must be passed back to
    /// [`ContextCacheController::client_became_not_visible`].
    pub fn client_became_visible(&self) -> Box<ScopedVisibility> {
        if let Some(lock) = self.lock() {
            lock.assert_acquired();
        }
        let became_visible = {
            let mut state = self.inner.state.borrow_mut();
            let became_visible = state.num_clients_visible == 0;
            state.num_clients_visible = state.num_clients_visible.wrapping_add(1);
            became_visible
        };
        if became_visible {
            self.inner
                .context_support
                .set_aggressively_free_resources(false);
            if let Some(cb) = self.visibility_cb() {
                cb(became_visible);
            }
        }
        Box::new(ScopedToken::new())
    }

    /// `ClientBecameNotVisible(scoped_visibility)`: a client gives back its
    /// visibility token, either because it is no longer visible or because it
    /// is being deleted.
    // The box mirrors the `std::unique_ptr` of the C++, which is given back here.
    #[allow(clippy::boxed_local)]
    pub fn client_became_not_visible(&self, mut scoped_visibility: Box<ScopedVisibility>) {
        scoped_visibility.release();
        if let Some(lock) = self.lock() {
            lock.assert_acquired();
        }
        let last_visible = {
            let mut state = self.inner.state.borrow_mut();
            debug_assert!(state.num_clients_visible > 0);
            state.num_clients_visible = state.num_clients_visible.wrapping_sub(1);
            state.num_clients_visible == 0
        };
        if last_visible {
            // Called before the context is cleared. The client frees its image
            // decode resources here, so that they are released before the
            // context asks to free its own.
            if let Some(cb) = self.visibility_cb() {
                cb(false);
            }
            // We are freeing resources now, so cancel any pending idle callbacks.
            self.invalidate_pending_idle_callbacks();
            self.inner
                .context_support
                .set_aggressively_free_resources(true);
            self.inner.context_support.flush_pending_work();
        }
    }

    /// `ClientBecameNotVisibleDuringShutdown(scoped_visibility)`: keeps one
    /// visibility token until the controller is dropped, so that resources
    /// still in use are not freed. Other tokens are given back at once.
    pub fn client_became_not_visible_during_shutdown(
        &self,
        scoped_visibility: Box<ScopedVisibility>,
    ) {
        let extra = {
            let mut state = self.inner.state.borrow_mut();
            if state.held_visibility.is_none() {
                state.held_visibility = Some(scoped_visibility);
                None
            } else {
                Some(scoped_visibility)
            }
        };
        if let Some(extra) = extra {
            self.client_became_not_visible(extra);
        }
    }

    /// `ClientBecameBusy()`. The returned token must be passed back to
    /// [`ContextCacheController::client_became_not_busy`].
    pub fn client_became_busy(&self) -> Box<ScopedBusy> {
        if let Some(lock) = self.lock() {
            lock.assert_acquired();
        }
        {
            let mut state = self.inner.state.borrow_mut();
            state.num_clients_busy = state.num_clients_busy.wrapping_add(1);
        }
        // We are busy, so cancel any pending idle callbacks.
        self.invalidate_pending_idle_callbacks();
        Box::new(ScopedToken::new())
    }

    /// `ClientBecameNotBusy(scoped_busy)`.
    // The box mirrors the `std::unique_ptr` of the C++, which is given back here.
    #[allow(clippy::boxed_local)]
    pub fn client_became_not_busy(&self, mut scoped_busy: Box<ScopedBusy>) {
        scoped_busy.release();
        if let Some(lock) = self.lock() {
            lock.assert_acquired();
        }
        let idle_and_visible = {
            let mut state = self.inner.state.borrow_mut();
            debug_assert!(state.num_clients_busy > 0);
            state.num_clients_busy = state.num_clients_busy.wrapping_sub(1);
            state.num_clients_busy == 0 && state.num_clients_visible > 0
        };
        // If we have become idle and are visible, queue a task that drops the
        // resources after a delay. If we are not visible, they are already
        // dropped.
        if idle_and_visible && self.inner.task_runner.is_some() {
            // If a callback is already pending, do not post another one. The
            // pending callback posts a new one itself, so tasks do not pile up.
            let pending = self.inner.state.borrow().callback_pending;
            if !pending {
                post_idle_callback(&self.inner, self.inner.current_idle_generation.get());
                self.inner.state.borrow_mut().callback_pending = true;
            }
        }
    }

    /// `SetNotifyAllClientsVisibilityChangedCb(cb)`. May be set only once.
    pub fn set_notify_all_clients_visibility_changed_cb(&self, cb: Rc<dyn Fn(bool)>) {
        let mut state = self.inner.state.borrow_mut();
        debug_assert!(state.on_clients_visibility_changed_cb.is_none());
        state.on_clients_visibility_changed_cb = Some(cb);
    }

    fn lock(&self) -> Option<Rc<dyn ContextLock>> {
        self.inner.state.borrow().context_lock.clone()
    }

    /// The callback is cloned out, so that it runs without the state borrowed.
    fn visibility_cb(&self) -> Option<Rc<dyn Fn(bool)>> {
        self.inner
            .state
            .borrow()
            .on_clients_visibility_changed_cb
            .clone()
    }

    /// `InvalidatePendingIdleCallbacks()`.
    fn invalidate_pending_idle_callbacks(&self) {
        let generation = self.inner.current_idle_generation.get();
        self.inner
            .current_idle_generation
            .set(generation.wrapping_add(1));
    }
}

impl Drop for ContextCacheController {
    fn drop(&mut self) {
        let held = self.inner.state.borrow_mut().held_visibility.take();
        if let Some(held) = held {
            self.client_became_not_visible(held);
        }
    }
}

/// `PostIdleCallback(current_idle_generation)`. The task holds a `Weak`
/// reference, so it does nothing once the controller is gone.
fn post_idle_callback(inner: &Rc<Inner>, idle_generation: u32) {
    let Some(task_runner) = &inner.task_runner else {
        return;
    };
    let weak: Weak<Inner> = Rc::downgrade(inner);
    task_runner.post_delayed(
        TimeDelta::from_secs(IDLE_CLEANUP_DELAY_SECONDS),
        move || {
            if let Some(inner) = weak.upgrade() {
                on_idle(&inner, idle_generation);
            }
        },
    );
}

/// `OnIdle(idle_generation)`.
fn on_idle(inner: &Rc<Inner>, idle_generation: u32) {
    // If the client became busy since this was posted, post again and stop.
    let current = inner.current_idle_generation.get();
    if current != idle_generation {
        post_idle_callback(inner, current);
        return;
    }

    // If the lock is taken, the client became busy since the check above.
    // Post again and stop.
    let lock = inner.state.borrow().context_lock.clone();
    if let Some(lock) = &lock {
        if !lock.try_lock() {
            post_idle_callback(inner, inner.current_idle_generation.get());
            return;
        }
    }

    // Toggle aggressively freeing resources to drop the command buffer data.
    inner.context_support.set_aggressively_free_resources(true);
    inner.context_support.flush_pending_work();
    inner.context_support.set_aggressively_free_resources(false);

    inner.state.borrow_mut().callback_pending = false;
    if let Some(lock) = &lock {
        lock.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu_command_buffer_client_s1::sync_token::{SyncPointClientId, SyncToken};
    use gpu_command_buffer_s1::context_support::ErrorMessageCallback;
    use ui_gfx_s2::gpu_fence::GpuFence;

    /// A context that records `SetAggressivelyFreeResources` calls. Any other
    /// call fails, as in the StrictMock of the C++ test. `FlushPendingWork` is
    /// allowed, since the C++ base class does not mock it.
    #[derive(Default)]
    struct FakeContextSupport {
        free_calls: RefCell<Vec<bool>>,
    }

    impl FakeContextSupport {
        fn take_free_calls(&self) -> Vec<bool> {
            std::mem::take(&mut *self.free_calls.borrow_mut())
        }
    }

    impl ContextSupport for FakeContextSupport {
        fn flush_pending_work(&self) {}

        fn signal_sync_token(&self, _: &SyncToken, _: Box<dyn FnOnce()>) {
            panic!("not expected by the controller");
        }

        fn is_sync_token_signaled(&self, _: &SyncToken) -> bool {
            panic!("not expected by the controller");
        }

        fn get_sync_point_client_id(&self) -> SyncPointClientId {
            panic!("not expected by the controller");
        }

        fn signal_query(&self, _: u32, _: Box<dyn FnOnce()>) {
            panic!("not expected by the controller");
        }

        fn get_gpu_fence(&self, _: u32, _: Box<dyn FnOnce(Option<Box<GpuFence>>)>) {
            panic!("not expected by the controller");
        }

        fn set_aggressively_free_resources(&self, aggressively_free_resources: bool) {
            self.free_calls
                .borrow_mut()
                .push(aggressively_free_resources);
        }

        fn set_error_message_callback(&self, _: ErrorMessageCallback) {
            panic!("not expected by the controller");
        }

        fn map_transfer_cache_entry(&mut self, _: u32) -> &mut [u8] {
            panic!("not expected by the controller");
        }

        fn unmap_and_create_transfer_cache_entry(&self, _: u32, _: u32) {
            panic!("not expected by the controller");
        }

        fn threadsafe_lock_transfer_cache_entry(&self, _: u32, _: u32) -> bool {
            panic!("not expected by the controller");
        }

        fn unlock_transfer_cache_entries(&self, _: &[(u32, u32)]) {
            panic!("not expected by the controller");
        }

        fn delete_transfer_cache_entry(&self, _: u32, _: u32) {
            panic!("not expected by the controller");
        }

        fn get_transfer_buffer_free_size(&self) -> u32 {
            panic!("not expected by the controller");
        }
    }

    fn setup() -> (Rc<FakeContextSupport>, TaskQueue, ContextCacheController) {
        let fake = Rc::new(FakeContextSupport::default());
        let queue = TaskQueue::default();
        let controller = ContextCacheController::new(fake.clone(), Some(queue.clone()));
        (fake, queue, controller)
    }

    #[test]
    fn scoped_visibility_basic() {
        let (fake, _queue, controller) = setup();
        let visibility = controller.client_became_visible();
        assert_eq!(fake.take_free_calls(), [false]);
        controller.client_became_not_visible(visibility);
        assert_eq!(fake.take_free_calls(), [true]);
    }

    #[test]
    fn scoped_visibility_multi() {
        let (fake, _queue, controller) = setup();
        let visibility_1 = controller.client_became_visible();
        assert_eq!(fake.take_free_calls(), [false]);
        let visibility_2 = controller.client_became_visible();
        controller.client_became_not_visible(visibility_1);
        assert!(fake.take_free_calls().is_empty());
        controller.client_became_not_visible(visibility_2);
        assert_eq!(fake.take_free_calls(), [true]);
    }

    /// Resources are not freed during shutdown, until the controller is also
    /// deleted.
    #[test]
    fn scoped_visibility_during_shutdown() {
        let (fake, _queue, controller) = setup();
        let visibility = controller.client_became_visible();
        assert_eq!(fake.take_free_calls(), [false]);
        controller.client_became_not_visible_during_shutdown(visibility);
        assert!(fake.take_free_calls().is_empty());
        drop(controller);
        assert_eq!(fake.take_free_calls(), [true]);
    }

    /// Multiple clients can shut down.
    #[test]
    fn scoped_visibility_during_shutdown_multi() {
        let (fake, _queue, controller) = setup();
        let visibility_1 = controller.client_became_visible();
        assert_eq!(fake.take_free_calls(), [false]);
        let visibility_2 = controller.client_became_visible();
        controller.client_became_not_visible_during_shutdown(visibility_1);
        controller.client_became_not_visible_during_shutdown(visibility_2);
        assert!(fake.take_free_calls().is_empty());
        drop(controller);
        assert_eq!(fake.take_free_calls(), [true]);
    }

    #[test]
    fn scoped_busy_while_visible() {
        let (fake, queue, controller) = setup();
        let visibility = controller.client_became_visible();
        assert_eq!(fake.take_free_calls(), [false]);

        // Now that we are visible, going idle triggers a delayed cleanup.
        let busy = controller.client_became_busy();
        controller.client_became_not_busy(busy);
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(fake.take_free_calls(), [true, false]);

        controller.client_became_not_visible(visibility);
        assert_eq!(fake.take_free_calls(), [true]);
    }

    #[test]
    fn scoped_busy_while_not_visible() {
        let (fake, queue, controller) = setup();
        let busy = controller.client_became_busy();
        // We are not visible, so becoming idle must not post an idle callback.
        controller.client_became_not_busy(busy);
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert!(fake.take_free_calls().is_empty());
    }

    #[test]
    fn scoped_busy_multiple_while_visible() {
        let (fake, queue, controller) = setup();
        let visible = controller.client_became_visible();
        assert_eq!(fake.take_free_calls(), [false]);

        let busy_1 = controller.client_became_busy();
        controller.client_became_not_busy(busy_1);
        let busy_2 = controller.client_became_busy();
        controller.client_became_not_busy(busy_2);

        // When we fast forward, only one cleanup happens.
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(fake.take_free_calls(), [true, false]);

        controller.client_became_not_visible(visible);
        assert_eq!(fake.take_free_calls(), [true]);
    }
}
