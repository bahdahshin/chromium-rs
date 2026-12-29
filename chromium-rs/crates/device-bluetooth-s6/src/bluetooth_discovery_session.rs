// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_discovery_session.{h,cc}`.
//!
//! A discovery session keeps device discovery running while it is active. The
//! C++ class holds a `scoped_refptr<BluetoothAdapter>`. Here the adapter is the
//! [`DiscoveryAdapter`] trait, held as an `Rc`. The C++ passes `this` to
//! `RemoveDiscoverySession`. Here the session is named by its key, which is the
//! address of its shared state, see [`BluetoothDiscoverySession::session_key`].
//!
//! The C++ weak pointer is [`WeakBluetoothDiscoverySession`]. The callbacks
//! that run after the adapter has finished check it before they touch the
//! session, as the C++ does.

use std::cell::{Ref, RefCell};
use std::rc::{Rc, Weak};

use device_bluetooth_s1::bluetooth_discovery_session_outcome::UmaBluetoothDiscoverySessionOutcome;
use device_bluetooth_s2::bluetooth_discovery_filter::BluetoothDiscoveryFilter;

/// `BluetoothDiscoverySession::SessionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Just added to the adapter.
    PendingStart,
    /// Request sent to OS.
    Starting,
    /// Actively scanning.
    Scanning,
    /// Finished scanning, should be deleted soon.
    Inactive,
}

/// The part of `BluetoothAdapter` that a discovery session calls.
pub trait DiscoveryAdapter {
    /// `BluetoothAdapter::RemoveDiscoverySession(session, success, error)`.
    ///
    /// `session_key` is the key of the session, see
    /// [`BluetoothDiscoverySession::session_key`]. The adapter calls exactly one
    /// of the two callbacks, later on, as the C++ does.
    fn remove_discovery_session(
        &self,
        session_key: usize,
        success_callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(UmaBluetoothDiscoverySessionOutcome)>,
    );
}

/// The state of a session. A weak pointer to it is what the C++ calls a
/// `base::WeakPtr<BluetoothDiscoverySession>`.
pub struct SessionState {
    /// `status_`.
    status: SessionStatus,
    /// `is_stop_in_progress_`: whether a `Stop()` is in progress.
    is_stop_in_progress: bool,
    /// `adapter_`: the adapter that created this instance.
    adapter: Rc<dyn DiscoveryAdapter>,
    /// `discovery_filter_`: the filter assigned to this session, if any.
    discovery_filter: Option<Box<BluetoothDiscoveryFilter>>,
}

/// `base::WeakPtr<BluetoothDiscoverySession>`.
pub type WeakBluetoothDiscoverySession = Weak<RefCell<SessionState>>;

/// `device::BluetoothDiscoverySession`.
pub struct BluetoothDiscoverySession {
    state: Rc<RefCell<SessionState>>,
}

impl BluetoothDiscoverySession {
    /// The protected constructor. `discovery_filter` is taken over, as the
    /// C++ does with `release()`.
    pub fn new(
        adapter: Rc<dyn DiscoveryAdapter>,
        discovery_filter: Option<Box<BluetoothDiscoveryFilter>>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(SessionState {
                status: SessionStatus::PendingStart,
                is_stop_in_progress: false,
                adapter,
                discovery_filter,
            })),
        }
    }

    /// The key that the adapter uses to name this session. It is the address
    /// of the shared state, which is fixed while the session lives.
    pub fn session_key(&self) -> usize {
        Rc::as_ptr(&self.state) as *const () as usize
    }

    /// `IsActive()`: whether the session is active. If it is not, the adapter
    /// may still be discovering because other sessions are active.
    pub fn is_active(&self) -> bool {
        self.state.borrow().status != SessionStatus::Inactive
    }

    /// `Stop(success_callback, error_callback)`. If this is the last active
    /// session, the adapter is asked to stop the scan. `error_callback` runs if
    /// the session was not active, a stop is in progress, or the adapter fails.
    /// `success_callback` runs after the session has been removed.
    pub fn stop(&self, success_callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>) {
        if !self.is_active() {
            // DVLOG(1): "Discovery session not active. Cannot stop."
            error_callback();
            return;
        }

        if self.state.borrow().is_stop_in_progress {
            // LOG(WARNING): "Discovery session Stop in progress."
            error_callback();
            return;
        }

        self.state.borrow_mut().is_stop_in_progress = true;

        let deactivate_discovery_session: Box<dyn FnOnce()> = {
            let weak = Rc::downgrade(&self.state);
            Box::new(move || deactivate_discovery_session_weak(&weak))
        };

        mark_as_inactive(&self.state);

        // The removed callback runs DeactivateDiscoverySession if the session
        // still exists, and always runs success_callback.
        let weak = Rc::downgrade(&self.state);
        let discovery_session_removed_callback: Box<dyn FnOnce()> = Box::new(move || {
            on_discovery_session_removed(weak, deactivate_discovery_session, success_callback);
        });

        let adapter = self.state.borrow().adapter.clone();
        let weak = Rc::downgrade(&self.state);
        adapter.remove_discovery_session(
            self.session_key(),
            discovery_session_removed_callback,
            Box::new(move |outcome| {
                on_discovery_session_removal_failed(weak, error_callback, outcome)
            }),
        );
    }

    /// `Stop()` with the default callbacks, `base::DoNothing()`.
    pub fn stop_default(&self) {
        self.stop(Box::new(|| {}), Box::new(|| {}));
    }

    /// `status()`.
    pub fn status(&self) -> SessionStatus {
        self.state.borrow().status
    }

    /// `PendingSessionsStarting()`: updates the status from PendingStart to
    /// Starting.
    pub fn pending_sessions_starting(&self) {
        let mut state = self.state.borrow_mut();
        if state.status == SessionStatus::PendingStart {
            state.status = SessionStatus::Starting;
        }
    }

    /// `StartingSessionsScanning()`: updates the status from Starting to
    /// Scanning.
    pub fn starting_sessions_scanning(&self) {
        let mut state = self.state.borrow_mut();
        if state.status == SessionStatus::Starting {
            state.status = SessionStatus::Scanning;
        }
    }

    /// `GetDiscoveryFilter()`: the filter of the session, if it has one.
    pub fn get_discovery_filter(&self) -> Option<Ref<'_, BluetoothDiscoveryFilter>> {
        Ref::filter_map(self.state.borrow(), |state| {
            state.discovery_filter.as_deref()
        })
        .ok()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakBluetoothDiscoverySession {
        Rc::downgrade(&self.state)
    }
}

impl Drop for BluetoothDiscoverySession {
    /// `~BluetoothDiscoverySession()`: if the session is active, it is stopped
    /// with the default callbacks. The C++ weak pointers are still valid in
    /// the destructor body, and so are the Rust weak pointers, since the
    /// shared state is alive until this body ends.
    fn drop(&mut self) {
        if self.is_active() {
            self.stop_default();
        }
    }
}

/// `OnDiscoverySessionRemoved()`: if the session still exists, its stop is no
/// longer in progress. Then `deactivate_discovery_session` runs, and
/// `success_callback` always runs.
fn on_discovery_session_removed(
    session: WeakBluetoothDiscoverySession,
    deactivate_discovery_session: Box<dyn FnOnce()>,
    success_callback: Box<dyn FnOnce()>,
) {
    if let Some(state) = session.upgrade() {
        state.borrow_mut().is_stop_in_progress = false;
    }
    deactivate_discovery_session();
    success_callback();
}

/// `OnDiscoverySessionRemovalFailed()`: if the session still exists, its stop
/// is no longer in progress. Then `error_callback` runs. The outcome is not
/// used, as in the C++.
fn on_discovery_session_removal_failed(
    session: WeakBluetoothDiscoverySession,
    error_callback: Box<dyn FnOnce()>,
    _outcome: UmaBluetoothDiscoverySessionOutcome,
) {
    if let Some(state) = session.upgrade() {
        state.borrow_mut().is_stop_in_progress = false;
    }
    error_callback();
}

/// `DeactivateDiscoverySession()` through a weak pointer: the C++ bound
/// method runs only if the session still exists.
fn deactivate_discovery_session_weak(session: &WeakBluetoothDiscoverySession) {
    if let Some(state) = session.upgrade() {
        deactivate_discovery_session(&state);
    }
}

/// `DeactivateDiscoverySession()`: marks the session as inactive, and then
/// drops its filter. The filter is taken out first, so that its drop does not
/// run while the state is borrowed.
fn deactivate_discovery_session(state: &RefCell<SessionState>) {
    mark_as_inactive(state);
    let filter = state.borrow_mut().discovery_filter.take();
    drop(filter);
}

/// `MarkAsInactive()`.
fn mark_as_inactive(state: &RefCell<SessionState>) {
    state.borrow_mut().status = SessionStatus::Inactive;
}
