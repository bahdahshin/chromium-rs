// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_active_state_manager/browser_active_state_manager.{h,cc}`.
//!
//! The manager is generic over the window type `B`, which stands for
//! `BrowserWindowInterface`, and it borrows the window, as the C++ holds a
//! `raw_ref`. The C++ finds the manager of a window through the user data of
//! the window's host. Here the manager is generic, so its type cannot be the
//! key. Instead each registered manager shares an [`ActiveStateHandle`], which
//! holds no window and is `'static`. The handle is stored in a per-thread table
//! under the address of the host, as a `Weak` reference, and the manager removes
//! its entry when it is dropped. [`ActiveStateHandle::from_host`] is the `From`
//! of the C++, and it returns the handle rather than the manager.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::time::{Clock, TimeTicks};
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;

const ACTIVE_CHANGED_IS_ACTIVE: &str = "Browser.Window.ListenerObservation.ActiveChanged.IsActive";
const ACTIVE_CHANGED_DISPATCH_DURATION: &str =
    "Browser.Window.ListenerObservation.DispatchDuration.ActiveChanged";

thread_local! {
    /// The registered handles, by the address of their host. The C++ keeps the
    /// manager in the host, and the manager is used only on the UI thread, so
    /// the table is per thread. Each entry is a `Weak` reference.
    static REGISTERED: RefCell<BTreeMap<usize, Weak<ActiveStateHandle>>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// `base::RecordAction`: records a user action by its name.
pub trait UserActionRecorder {
    fn record_action(&self, action: &str);
}

/// The part of a [`BrowserActiveStateManager`] that does not depend on the
/// window. It is what [`ActiveStateHandle::from_host`] returns.
pub struct ActiveStateHandle {
    /// The active state of this browser window.
    is_active: Cell<bool>,
}

impl ActiveStateHandle {
    /// `BrowserActiveStateManager::From(browser)`: the handle of the manager that
    /// is registered in `host`, or none. A handle whose manager was dropped is
    /// not returned.
    pub fn from_host(host: &UnownedUserDataHost) -> Option<Rc<ActiveStateHandle>> {
        let key = host_key(host);
        REGISTERED.with(|registered| registered.borrow().get(&key).and_then(Weak::upgrade))
    }

    /// `IsActive()`: returns true if the browser window is active.
    pub fn is_active(&self) -> bool {
        self.is_active.get()
    }
}

/// The address of a host, which is its key in the table.
fn host_key(host: &UnownedUserDataHost) -> usize {
    host as *const UnownedUserDataHost as usize
}

/// `BrowserActiveStateManager`: a feature controller responsible for managing
/// the active state of a browser window and notifying registered observers when
/// the active state changes. Instances must be accessed and destroyed on the
/// thread on which they are created (the UI thread).
pub struct BrowserActiveStateManager<'a, B: ?Sized + 'static> {
    /// `browser_`.
    browser: &'a B,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    user_actions: Rc<dyn UserActionRecorder>,
    /// The state that is shared with the registry; it holds `is_active_`.
    handle: Rc<ActiveStateHandle>,
    /// The key of the host in which this manager is registered, if any.
    host_key: Cell<Option<usize>>,
    did_become_active_callback_list: CallbackList<B>,
    did_become_inactive_callback_list: CallbackList<B>,
}

impl<'a, B: ?Sized + 'static> BrowserActiveStateManager<'a, B> {
    /// `BrowserActiveStateManager(BrowserWindowInterface& browser)`. The clock
    /// times the observers, and the histograms and user actions receive the
    /// samples and actions that the C++ records. The manager is not registered
    /// in a host; see [`Self::new_registered`].
    pub fn new(
        browser: &'a B,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        user_actions: Rc<dyn UserActionRecorder>,
    ) -> Self {
        Self {
            browser,
            clock,
            histograms,
            user_actions,
            handle: Rc::new(ActiveStateHandle {
                is_active: Cell::new(false),
            }),
            host_key: Cell::new(None),
            did_become_active_callback_list: CallbackList::default(),
            did_become_inactive_callback_list: CallbackList::default(),
        }
    }

    /// `BrowserActiveStateManager(browser)` with `ScopedUnownedUserData`: the
    /// manager is also registered in `host`, the host of the window, so that
    /// [`ActiveStateHandle::from_host`] finds it until the manager is dropped.
    ///
    /// # Panics
    ///
    /// Panics if another live manager is registered in `host` (`CHECK`).
    pub fn new_registered(
        browser: &'a B,
        host: &UnownedUserDataHost,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        user_actions: Rc<dyn UserActionRecorder>,
    ) -> Self {
        let manager = Self::new(browser, clock, histograms, user_actions);
        let key = host_key(host);
        REGISTERED.with(|registered| {
            let mut registered = registered.borrow_mut();
            let live = registered.get(&key).and_then(Weak::upgrade).is_some();
            assert!(!live, "A BrowserActiveStateManager is already registered");
            registered.insert(key, Rc::downgrade(&manager.handle));
        });
        manager.host_key.set(Some(key));
        manager
    }

    /// The handle that the registry holds for this manager.
    pub fn handle(&self) -> Rc<ActiveStateHandle> {
        Rc::clone(&self.handle)
    }

    /// `IsActive()`: returns true if the browser window is active.
    pub fn is_active(&self) -> bool {
        self.handle.is_active()
    }

    /// `DidBecomeActive()`: called when the browser window becomes active.
    pub fn did_become_active(&self) {
        if self.handle.is_active.get() {
            return;
        }
        self.handle.is_active.set(true);
        self.histograms.record(ACTIVE_CHANGED_IS_ACTIVE, 1);
        let start = self.clock.now_ticks();
        self.did_become_active_callback_list.notify(self.browser);
        self.record_dispatch_duration(start);
        self.user_actions.record_action("ActiveBrowserChanged");
    }

    /// `DidBecomeInactive()`: called when the browser window becomes inactive.
    pub fn did_become_inactive(&self) {
        if !self.handle.is_active.get() {
            return;
        }
        self.handle.is_active.set(false);
        self.histograms.record(ACTIVE_CHANGED_IS_ACTIVE, 0);
        let start = self.clock.now_ticks();
        self.did_become_inactive_callback_list.notify(self.browser);
        self.record_dispatch_duration(start);
    }

    /// `RegisterDidBecomeActive(callback)`.
    pub fn register_did_become_active(&self, callback: impl Fn(&B) + 'static) -> Subscription {
        self.did_become_active_callback_list.add(callback)
    }

    /// `RegisterDidBecomeInactive(callback)`.
    pub fn register_did_become_inactive(&self, callback: impl Fn(&B) + 'static) -> Subscription {
        self.did_become_inactive_callback_list.add(callback)
    }

    /// Records how long the observers took, in microseconds, since `start`.
    fn record_dispatch_duration(&self, start: TimeTicks) {
        let elapsed = self.clock.now_ticks() - start;
        self.histograms
            .record(ACTIVE_CHANGED_DISPATCH_DURATION, elapsed.in_micros());
    }
}

impl<'a, B: ?Sized + 'static> Drop for BrowserActiveStateManager<'a, B> {
    /// `~ScopedUnownedUserData`: removes the entry, if it is still this manager's.
    fn drop(&mut self) {
        let Some(key) = self.host_key.take() else {
            return;
        };
        REGISTERED.with(|registered| {
            let mut registered = registered.borrow_mut();
            let ours = registered
                .get(&key)
                .is_some_and(|weak| std::ptr::eq(Weak::as_ptr(weak), Rc::as_ptr(&self.handle)));
            if ours {
                registered.remove(&key);
            }
        });
    }
}
