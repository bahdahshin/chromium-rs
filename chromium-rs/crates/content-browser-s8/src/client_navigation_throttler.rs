// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/renderer/client_navigation_throttler.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// Manages client-side navigations by dispatching them at once, or by deferring
/// them for as long as a handle from `defer_navigations()` is alive.
pub struct ClientNavigationThrottler {
    inner: Rc<RefCell<Inner>>,
}

#[derive(Default)]
struct Inner {
    /// The navigations that are waiting, in order.
    deferred_navigations: Vec<Box<dyn FnOnce()>>,
    defer_counter: i32,
}

/// The handle of `defer_navigations()`: a `base::ScopedClosureRunner`. Dropping
/// it, or replacing it, undefers the navigations. A handle outlives nothing: if
/// the throttler is gone, it does nothing.
#[derive(Default)]
pub struct DeferNavigationsHandle {
    inner: Option<Weak<RefCell<Inner>>>,
}

impl Drop for DeferNavigationsHandle {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.take().and_then(|weak| weak.upgrade()) {
            undefer_navigations(&inner);
        }
    }
}

/// `UndeferNavigations()`.
fn undefer_navigations(inner: &Rc<RefCell<Inner>>) {
    let dispatch = {
        let mut state = inner.borrow_mut();
        assert!(state.defer_counter > 0);
        state.defer_counter -= 1;
        state.defer_counter == 0
    };
    if dispatch {
        dispatch_pending_callbacks(inner);
        inner.borrow_mut().deferred_navigations.clear();
    }
}

/// `DispatchPendingCallbacks()`. The navigations run with no borrow held, so
/// that they may call back into the throttler.
fn dispatch_pending_callbacks(inner: &Rc<RefCell<Inner>>) {
    let pending = std::mem::take(&mut inner.borrow_mut().deferred_navigations);
    for navigation in pending {
        navigation();
    }
}

impl ClientNavigationThrottler {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner::default())),
        }
    }

    /// Navigations are deferred until the returned handle is dropped.
    pub fn defer_navigations(&self) -> DeferNavigationsHandle {
        self.inner.borrow_mut().defer_counter += 1;
        DeferNavigationsHandle {
            inner: Some(Rc::downgrade(&self.inner)),
        }
    }

    /// Runs `navigation_start` now, or, while navigations are deferred, once
    /// there are no handles left.
    pub fn dispatch_or_schedule_navigation(&self, navigation_start: Box<dyn FnOnce()>) {
        if self.inner.borrow().defer_counter == 0 {
            navigation_start();
            return;
        }
        self.inner
            .borrow_mut()
            .deferred_navigations
            .push(navigation_start);
    }
}

impl Default for ClientNavigationThrottler {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ClientNavigationThrottler {
    fn drop(&mut self) {
        dispatch_pending_callbacks(&self.inner);
    }
}

#[cfg(test)]
mod tests;
