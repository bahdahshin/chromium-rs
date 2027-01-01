// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/account_status_change_delegate_notifier.{h,cc}`.
//!
//! The C++ class is a base class. Its derived class may override `OnDelegateSet`.
//! Here the derived type implements [`AccountStatusChangeDelegateNotifier`] and
//! keeps an [`AccountStatusChangeDelegateNotifierBase`], which holds the remote.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::AccountStatusChangeDelegate;

/// The remote to the delegate, which the notifier keeps.
#[derive(Default)]
pub struct AccountStatusChangeDelegateNotifierBase {
    delegate_remote: Option<Remote<dyn AccountStatusChangeDelegate>>,
}

impl AccountStatusChangeDelegateNotifierBase {
    /// Creates a notifier with no delegate.
    pub fn new() -> Self {
        Self::default()
    }

    /// `delegate()`: the bound remote, or `None` if no delegate has been set.
    pub fn delegate(&self) -> Option<&Remote<dyn AccountStatusChangeDelegate>> {
        self.delegate_remote.as_ref()
    }
}

/// `AccountStatusChangeDelegateNotifier`.
pub trait AccountStatusChangeDelegateNotifier {
    /// The state that this notifier keeps.
    fn base(&self) -> &AccountStatusChangeDelegateNotifierBase;

    /// The state that this notifier keeps, for writing.
    fn base_mut(&mut self) -> &mut AccountStatusChangeDelegateNotifierBase;

    /// `OnDelegateSet()`: called after `set_account_status_change_delegate_remote`.
    /// Does nothing by default.
    fn on_delegate_set(&mut self) {}

    /// `SetAccountStatusChangeDelegateRemote()`. The delegate can be set once.
    ///
    /// # Panics
    ///
    /// Panics if a delegate was set before. The C++ `NOTREACHED()` ends the
    /// process.
    fn set_account_status_change_delegate_remote(
        &mut self,
        delegate_remote: PendingRemote<dyn AccountStatusChangeDelegate>,
    ) {
        let base = self.base_mut();
        assert!(
            base.delegate_remote.is_none(),
            "Tried to set delegate, but one already existed."
        );
        base.delegate_remote = Some(delegate_remote.bind());
        self.on_delegate_set();
    }

    /// `FlushForTesting()`: runs the queued calls to the delegate. The C++ flushes
    /// the pipe; the calls of this crate are queued on `queue`.
    fn flush_for_testing(&self, queue: &TaskQueue) {
        if self.base().delegate_remote.is_some() {
            queue.run_until_idle();
        }
    }
}
