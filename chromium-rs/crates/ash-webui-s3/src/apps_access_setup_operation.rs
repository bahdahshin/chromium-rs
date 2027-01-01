// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/eche_app_ui/apps_access_setup_operation.{h,cc}`: one run of the
//! apps access setup flow. It keeps the status, and tells the delegate when the
//! status changes.
//!
//! The flow is: connect to the phone, send it a message, and wait until the
//! user finishes the flow on the phone. The connection and the messages are in
//! the manager, which is not in this crate.
//!
//! The delegate is borrowed for the life of the operation, as the C++ raw
//! pointer is. The start time is taken from the clock that the caller passes,
//! because `base::TimeTicks::Now()` is not a free function in this crate.

use std::cell::Cell;

use chromium_base::time::{Clock, TimeTicks};

/// `AppsAccessSetupOperation::Status`. The values are persisted to logs, so
/// they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Status {
    /// Connecting to the phone in order to set up apps access.
    Connecting = 1,
    /// No connection was able to be made to the phone within the expected time
    /// period.
    TimedOutConnecting = 2,
    /// A connection to the phone was successful, but it unexpectedly became
    /// disconnected before the setup flow could complete.
    ConnectionDisconnected = 3,
    /// A connection to the phone has succeeded, and a message has been sent to
    /// the phone to start the apps access opt-in flow. However, the user has
    /// not yet completed the flow phone-side.
    SentMessageToPhoneAndWaitingForResponse = 4,
    /// The user has completed the phone-side opt-in flow.
    CompletedSuccessfully = 5,
    /// The user's phone is prohibited from granting feature access (e.g., the
    /// user could be using a Work Profile). Apps access will not have this case.
    ProhibitedFromProvidingAccess = 6,
    /// The user has rejected the phone-side opt-in flow.
    CompletedUserRejected = 7,
    /// The operation failed or cancelled because of a system error.
    OperationFailedOrCancelled = 8,
}

impl Status {
    /// `AppsAccessSetupOperation::Status::kMaxValue`.
    pub const MAX_VALUE: Status = Status::OperationFailedOrCancelled;
}

/// The statuses that are final: the operation has either succeeded or failed.
const OPERATION_FINISHED_STATUS: [Status; 5] = [
    Status::TimedOutConnecting,
    Status::ConnectionDisconnected,
    Status::CompletedSuccessfully,
    Status::CompletedUserRejected,
    Status::OperationFailedOrCancelled,
];

/// `AppsAccessSetupOperation::Delegate`.
pub trait AppsAccessSetupDelegate {
    /// Called when the status of the setup flow has changed.
    fn on_apps_status_change(&self, new_status: Status);
}

/// `AppsAccessSetupOperation`.
pub struct AppsAccessSetupOperation<'a> {
    current_status: Cell<Option<Status>>,
    start_timestamp: TimeTicks,
    delegate: &'a dyn AppsAccessSetupDelegate,
    destructor_callback: Option<Box<dyn FnOnce() + 'a>>,
}

impl<'a> AppsAccessSetupOperation<'a> {
    /// Starts an operation that reports to `delegate`. `destructor_callback`
    /// runs when the operation is dropped. The start time is `clock.now_ticks()`.
    pub fn new(
        delegate: &'a dyn AppsAccessSetupDelegate,
        destructor_callback: Box<dyn FnOnce() + 'a>,
        clock: &dyn Clock,
    ) -> Self {
        Self {
            current_status: Cell::new(None),
            start_timestamp: clock.now_ticks(),
            delegate,
            destructor_callback: Some(destructor_callback),
        }
    }

    /// `IsFinalStatus`: true if `status` is the last one of the operation,
    /// either a success or a failure.
    pub fn is_final_status(status: Status) -> bool {
        OPERATION_FINISHED_STATUS.contains(&status)
    }

    /// The last status that was notified, if any.
    pub fn current_status(&self) -> Option<Status> {
        self.current_status.get()
    }

    /// The time at which the operation was started.
    pub fn start_timestamp(&self) -> TimeTicks {
        self.start_timestamp
    }

    /// `NotifyAppsStatusChanged` (a friend of the manager in C++): stores the
    /// status, and then tells the delegate.
    pub fn notify_apps_status_changed(&self, new_status: Status) {
        self.current_status.set(Some(new_status));
        self.delegate.on_apps_status_change(new_status);
    }
}

impl Drop for AppsAccessSetupOperation<'_> {
    /// `~AppsAccessSetupOperation`: runs the destructor callback once.
    fn drop(&mut self) {
        if let Some(callback) = self.destructor_callback.take() {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::rc::Rc;

    struct FakeDelegate {
        apps_status_change_num_calls: Cell<usize>,
        last_apps_status: Cell<Option<Status>>,
    }

    impl AppsAccessSetupDelegate for FakeDelegate {
        fn on_apps_status_change(&self, new_status: Status) {
            self.apps_status_change_num_calls
                .set(self.apps_status_change_num_calls.get() + 1);
            self.last_apps_status.set(Some(new_status));
        }
    }

    fn new_delegate() -> FakeDelegate {
        FakeDelegate {
            apps_status_change_num_calls: Cell::new(0),
            last_apps_status: Cell::new(None),
        }
    }

    #[test]
    fn on_apps_status_change() {
        let delegate = new_delegate();
        let clock = TestClock::default();
        let operation = AppsAccessSetupOperation::new(&delegate, Box::new(|| {}), &clock);

        operation.notify_apps_status_changed(Status::Connecting);

        assert_eq!(1, delegate.apps_status_change_num_calls.get());
        assert_eq!(Some(Status::Connecting), delegate.last_apps_status.get());

        operation.notify_apps_status_changed(Status::CompletedSuccessfully);

        assert_eq!(2, delegate.apps_status_change_num_calls.get());
        assert_eq!(
            Some(Status::CompletedSuccessfully),
            delegate.last_apps_status.get()
        );
        assert_eq!(
            Some(Status::CompletedSuccessfully),
            operation.current_status()
        );
    }

    #[test]
    fn is_final_status() {
        assert!(!AppsAccessSetupOperation::is_final_status(
            Status::Connecting
        ));
        assert!(AppsAccessSetupOperation::is_final_status(
            Status::TimedOutConnecting
        ));
        assert!(AppsAccessSetupOperation::is_final_status(
            Status::ConnectionDisconnected
        ));
        assert!(!AppsAccessSetupOperation::is_final_status(
            Status::SentMessageToPhoneAndWaitingForResponse
        ));
        assert!(AppsAccessSetupOperation::is_final_status(
            Status::CompletedSuccessfully
        ));
    }

    #[test]
    fn status_values_are_the_persisted_numbers() {
        assert_eq!(1, Status::Connecting as i32);
        assert_eq!(8, Status::MAX_VALUE as i32);
        assert_eq!(6, Status::ProhibitedFromProvidingAccess as i32);
    }

    #[test]
    fn destructor_callback_runs_once_on_drop() {
        let delegate = new_delegate();
        let clock = TestClock::default();
        let calls = Rc::new(Cell::new(0));
        let calls_in_callback = calls.clone();
        let operation = AppsAccessSetupOperation::new(
            &delegate,
            Box::new(move || calls_in_callback.set(calls_in_callback.get() + 1)),
            &clock,
        );
        assert_eq!(0, calls.get());
        assert_eq!(clock.now_ticks(), operation.start_timestamp());
        drop(operation);
        assert_eq!(1, calls.get());
    }
}
