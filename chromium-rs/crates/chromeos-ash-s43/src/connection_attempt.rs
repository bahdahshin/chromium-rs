// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/connection_attempt.h`.
//!
//! An interface with no `.cc` file. The implementer starts the attempt and
//! reports its result with [`ConnectionAttemptBase::notify_connection`] or
//! [`ConnectionAttemptBase::notify_connection_attempt_failure`].
//!
//! The C++ delegate is a raw pointer that the owner of the attempt keeps alive.
//! Here the attempt holds it as a `Weak`, so a delegate that is gone gets no
//! more calls.

use std::rc::Weak;

use chromeos_ash_s16::client_channel::ClientChannel;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

/// `ConnectionAttempt::Delegate`.
pub trait ConnectionAttemptDelegate {
    /// Called when the attempt fails.
    fn on_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason);

    /// Called when the attempt creates a channel.
    fn on_connection(&self, channel: Box<dyn ClientChannel>);
}

/// The delegate of a connection attempt.
#[derive(Default)]
pub struct ConnectionAttemptBase {
    delegate: Option<Weak<dyn ConnectionAttemptDelegate>>,
}

impl ConnectionAttemptBase {
    /// Creates an attempt with no delegate.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetDelegate()`. `None` removes the delegate.
    pub fn set_delegate(&mut self, delegate: Option<Weak<dyn ConnectionAttemptDelegate>>) {
        self.delegate = delegate;
    }

    /// `NotifyConnectionAttemptFailure()`: calls the delegate, if it still exists.
    pub fn notify_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
        if let Some(delegate) = self.delegate.as_ref().and_then(Weak::upgrade) {
            delegate.on_connection_attempt_failure(reason);
        }
    }

    /// `NotifyConnection()`: calls the delegate with `channel`, if it still exists.
    pub fn notify_connection(&self, channel: Box<dyn ClientChannel>) {
        if let Some(delegate) = self.delegate.as_ref().and_then(Weak::upgrade) {
            delegate.on_connection(channel);
        }
    }
}

/// `ConnectionAttempt`.
pub trait ConnectionAttempt {
    /// The delegate of this attempt.
    fn base(&self) -> &ConnectionAttemptBase;

    /// The delegate of this attempt, for writing.
    fn base_mut(&mut self) -> &mut ConnectionAttemptBase;

    /// `SetDelegate()`.
    fn set_delegate(&mut self, delegate: Option<Weak<dyn ConnectionAttemptDelegate>>) {
        self.base_mut().set_delegate(delegate);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct FakeDelegate {
        failures: RefCell<Vec<ConnectionAttemptFailureReason>>,
    }

    impl ConnectionAttemptDelegate for FakeDelegate {
        fn on_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
            self.failures.borrow_mut().push(reason);
        }

        fn on_connection(&self, _channel: Box<dyn ClientChannel>) {
            panic!("no channel is created by this test");
        }
    }

    #[test]
    fn failure_is_sent_to_the_delegate_while_it_exists() {
        let delegate = Rc::new(FakeDelegate::default());
        let weak: Weak<dyn ConnectionAttemptDelegate> = Rc::downgrade(&delegate) as _;
        let mut base = ConnectionAttemptBase::new();
        base.set_delegate(Some(weak));
        base.notify_connection_attempt_failure(ConnectionAttemptFailureReason::default());
        assert_eq!(delegate.failures.borrow().len(), 1);

        drop(delegate);
        // A delegate that is gone gets no more calls. Nothing is left to check,
        // so the call must simply not panic.
        base.notify_connection_attempt_failure(ConnectionAttemptFailureReason::default());
    }

    #[test]
    fn no_delegate_means_no_calls() {
        let base = ConnectionAttemptBase::new();
        base.notify_connection_attempt_failure(ConnectionAttemptFailureReason::default());
    }
}
