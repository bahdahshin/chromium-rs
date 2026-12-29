// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/feature_setup_connection_operation.h`
//! and `.cc`: the connection flow of the feature setup. It connects to the phone if
//! needed, then tells its delegate each status change until a final status.
//!
//! The C++ constructor is private and only `MultideviceFeatureAccessManager` calls
//! it. That class is not in this crate, so [`FeatureSetupConnectionOperation::new`]
//! is public.

use std::cell::{Cell, RefCell};
use std::fmt;

/// `FeatureSetupConnectionOperation::Status`. The numbers come from
/// multidevice_permissions_setup_dialog.js.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Status {
    /// Trying to establish a connection to the phone.
    Connecting = 1,
    /// The connecting process timed out. The user can try again.
    TimedOutConnecting = 2,
    /// The connection was lost. The user can reconnect.
    ConnectionLost = 3,
    /// The flow finished, and is in a final status.
    CompletedSuccessfully = 5,
    /// The connection is established, and the flow goes on to the next steps.
    Connected = 11,
}

/// `kMaxValue` of the C++ enum.
pub const STATUS_MAX_VALUE: Status = Status::Connected;

/// `FeatureSetupConnectionOperation::Delegate`.
pub trait Delegate {
    fn on_feature_setup_connection_status_change(&self, new_status: Status);
}

/// `phonehub::FeatureSetupConnectionOperation`. To cancel the operation, drop it.
/// The destructor callback runs then, as in C++.
pub struct FeatureSetupConnectionOperation<'a> {
    current_status: Cell<Option<Status>>,
    delegate: &'a dyn Delegate,
    destructor_callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl<'a> FeatureSetupConnectionOperation<'a> {
    /// `FeatureSetupConnectionOperation(delegate, destructor_callback)`. `delegate`
    /// is not owned, as in C++.
    pub fn new(delegate: &'a dyn Delegate, destructor_callback: Box<dyn FnOnce()>) -> Self {
        Self {
            current_status: Cell::new(None),
            delegate,
            destructor_callback: RefCell::new(Some(destructor_callback)),
        }
    }

    /// The last status sent to the delegate, if any.
    pub fn current_status(&self) -> Option<Status> {
        self.current_status.get()
    }

    /// `IsFinalStatus`: a timeout, a lost connection, or a successful finish ends the
    /// flow.
    pub fn is_final_status(status: Status) -> bool {
        matches!(
            status,
            Status::TimedOutConnecting | Status::ConnectionLost | Status::CompletedSuccessfully
        )
    }

    /// `NotifyFeatureSetupConnectionStatusChanged`: records the status, then tells
    /// the delegate.
    pub fn notify_feature_setup_connection_status_changed(&self, new_status: Status) {
        self.current_status.set(Some(new_status));
        self.delegate
            .on_feature_setup_connection_status_change(new_status);
    }
}

impl Drop for FeatureSetupConnectionOperation<'_> {
    fn drop(&mut self) {
        // The callback is taken out first, so that it can use this object's state.
        let callback = self.destructor_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Status::Connecting => "[Connecting]",
            Status::TimedOutConnecting => "[Timed out connecting]",
            Status::ConnectionLost => "[Connection disconnected]",
            Status::CompletedSuccessfully => "[Operation finished]",
            Status::Connected => "[Connection connected]",
        };
        f.write_str(text)
    }
}
