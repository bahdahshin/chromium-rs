// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/call_to_action/call_to_action_lock.{h,cc}`.
//!
//! The lock is registered as user data in the host of a browser window. The
//! C++ constructor takes the window, and here it takes the host itself, as an
//! `Rc`, since `ScopedUnownedUserData` keeps the host alive and
//! `BrowserWindowInterface` hands out only a reference to it.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use ui_base_s3::scoped_unowned_user_data::ScopedUnownedUserData;
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;

/// `ScopedCallToActionLock`: keeps a window-level call to action lock while it
/// lives. Dropping it releases the lock.
pub trait ScopedCallToActionLock {}

/// `ScopedCallToActionLockImpl`.
struct ScopedCallToActionLockImpl {
    call_to_action: Weak<CallToActionLock>,
}

impl ScopedCallToActionLock for ScopedCallToActionLockImpl {}

impl Drop for ScopedCallToActionLockImpl {
    fn drop(&mut self) {
        if let Some(call_to_action) = self.call_to_action.upgrade() {
            call_to_action.on_scoped_call_to_action_lock_destroyed();
        }
    }
}

/// `CallToActionLock`: features that want to show a window level call to action
/// UI can be mutually exclusive. Before gating on call to action UI first check
/// `can_acquire_lock()`. Then call `acquire_lock()` and keep the
/// `ScopedCallToActionLock` alive to prevent other features from showing window
/// level call to action UIs.
pub struct CallToActionLock {
    showing_call_to_action: Cell<bool>,
    scoped_user_data: ScopedUnownedUserData<CallToActionLock>,
}

ui_base_s3::user_data!(CallToActionLock);

impl CallToActionLock {
    /// `CallToActionLock(BrowserWindowInterface*)`: registers the lock in `host`.
    pub fn new(host: Rc<UnownedUserDataHost>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            showing_call_to_action: Cell::new(false),
            scoped_user_data: ScopedUnownedUserData::new(host, weak.clone()),
        })
    }

    /// `CallToActionLock::From(browser_window)`: the lock of the window whose
    /// host is `host`, or `None` when there is no window.
    pub fn from_host(host: Option<&UnownedUserDataHost>) -> Option<Rc<Self>> {
        host.and_then(ScopedUnownedUserData::<Self>::get)
    }

    /// `CanAcquireLock()`.
    pub fn can_acquire_lock(&self) -> bool {
        !self.showing_call_to_action.get()
    }

    /// `AcquireLock()`.
    ///
    /// # Panics
    ///
    /// Panics if the lock is already held (a C++ `CHECK`).
    pub fn acquire_lock(self: &Rc<Self>) -> Box<dyn ScopedCallToActionLock> {
        assert!(
            !self.showing_call_to_action.get(),
            "the call to action lock is already held"
        );
        self.showing_call_to_action.set(true);
        Box::new(ScopedCallToActionLockImpl {
            call_to_action: Rc::downgrade(self),
        })
    }

    /// `OnScopedCallToActionLockDestroyed()`.
    pub fn on_scoped_call_to_action_lock_destroyed(&self) {
        self.showing_call_to_action.set(false);
    }

    /// The registration of this lock in its host.
    pub fn scoped_user_data(&self) -> &ScopedUnownedUserData<CallToActionLock> {
        &self.scoped_user_data
    }
}
