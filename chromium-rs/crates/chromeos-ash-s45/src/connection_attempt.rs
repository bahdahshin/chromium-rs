// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/connection_attempt.cc`.
//!
//! The interface `ConnectionAttempt` and its `Delegate` are in
//! [`chromeos_ash_s43::connection_attempt`]. This module holds the delegate
//! slot that the `.cc` file implements: [`ConnectionAttemptDelegateSlot`], whose
//! notify methods are the C++ `NotifyConnectionAttemptFailure` and
//! `NotifyConnection`.

use std::cell::RefCell;
use std::rc::Weak;

use chromeos_ash_s16::client_channel::ClientChannel;
use chromeos_ash_s43::connection_attempt::ConnectionAttemptDelegate;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

/// The `delegate_` of `ConnectionAttempt`. The C++ keeps a raw pointer that the
/// client keeps alive; here it is a `Weak`.
#[derive(Default)]
pub struct ConnectionAttemptDelegateSlot {
    // `None` when no delegate was ever set. A `Weak` whose delegate is gone
    // gets no calls.
    delegate: RefCell<Option<Weak<dyn ConnectionAttemptDelegate>>>,
}

impl ConnectionAttemptDelegateSlot {
    /// `ConnectionAttempt::SetDelegate`.
    pub fn set_delegate(&self, delegate: Option<Weak<dyn ConnectionAttemptDelegate>>) {
        *self.delegate.borrow_mut() = delegate;
    }

    /// `ConnectionAttempt::NotifyConnectionAttemptFailure`. Panics when no
    /// delegate was added, as the C++ `NOTREACHED()` does.
    pub fn notify_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
        if let Some(delegate) = self.delegate_for_call("NotifyConnectionAttemptFailure") {
            delegate.on_connection_attempt_failure(reason);
        }
    }

    /// `ConnectionAttempt::NotifyConnection`. Panics when no delegate was added,
    /// as the C++ `NOTREACHED()` does.
    pub fn notify_connection(&self, channel: Box<dyn ClientChannel>) {
        if let Some(delegate) = self.delegate_for_call("NotifyConnection") {
            delegate.on_connection(channel);
        }
    }

    /// The delegate, if it still exists. The borrow of the slot ends before the
    /// delegate runs, so that the delegate can set a new one.
    fn delegate_for_call(
        &self,
        caller: &str,
    ) -> Option<std::rc::Rc<dyn ConnectionAttemptDelegate>> {
        let delegate = self.delegate.borrow().clone();
        match delegate {
            Some(delegate) => delegate.upgrade(),
            None => panic!("{caller}: No delegate added."),
        }
    }
}
