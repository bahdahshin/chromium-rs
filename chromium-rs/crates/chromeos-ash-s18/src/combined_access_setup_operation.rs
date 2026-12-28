// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/combined_access_setup_operation.h`
//! and `.cc`.
//!
//! The C++ `delegate_` is a `raw_ptr`, which does not own the delegate. The
//! port keeps a reference, so the delegate must outlive the operation. The
//! delegate is called through `&self`, and an implementation that changes its
//! state keeps it in a cell, as the C++ delegate does through its pointer.

use std::fmt;

/// `CombinedAccessSetupOperation::Status`. The values are persisted to logs and
/// must not change. `NOT_STARTED` is not one of them.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// Connecting to the phone in order to set up feature access.
    Connecting = 1,
    /// No connection was able to be made to the phone within the expected
    /// time period.
    TimedOutConnecting = 2,
    /// A connection to the phone was successful, but it unexpectedly became
    /// disconnected before the setup flow could complete.
    ConnectionDisconnected = 3,
    /// A connection to the phone has succeeded, and a message has been sent to
    /// the phone to start the feature access opt-in flow.
    SentMessageToPhoneAndWaitingForResponse = 4,
    /// The user has completed the phone-side opt-in flow.
    CompletedSuccessfully = 5,
    /// The user's phone is prohibited from granting feature access.
    ProhibitedFromProvidingAccess = 6,
    /// The user rejected all access during setup.
    CompletedUserRejectedAllAccess = 7,
    /// The setup was interrupted.
    OperationFailedOrCancelled = 8,
    /// Only camera roll access is granted.
    CameraRollGrantedNotificationRejected = 9,
    /// Only notification access is granted.
    CameraRollRejectedNotificationGranted = 10,
}

impl Status {
    /// `kMaxValue`.
    pub const MAX_VALUE: Status = Status::CameraRollRejectedNotificationGranted;
}

/// `kOperationFinishedStatus`: the statuses that end the operation.
const OPERATION_FINISHED_STATUS: [Status; 8] = [
    Status::TimedOutConnecting,
    Status::ConnectionDisconnected,
    Status::CompletedSuccessfully,
    Status::ProhibitedFromProvidingAccess,
    Status::CompletedUserRejectedAllAccess,
    Status::OperationFailedOrCancelled,
    Status::CameraRollGrantedNotificationRejected,
    Status::CameraRollRejectedNotificationGranted,
];

/// `CombinedAccessSetupOperation::Delegate`.
pub trait Delegate {
    /// `OnCombinedStatusChange`. It is called when the status of the setup flow
    /// has changed.
    fn on_combined_status_change(&self, new_status: Status);
}

/// `CombinedAccessSetupOperation`. The manager that starts the operation is its
/// friend in C++, and creates it with [`CombinedAccessSetupOperation::new`].
pub struct CombinedAccessSetupOperation<'a> {
    current_status: Option<Status>,
    delegate: &'a dyn Delegate,
    /// `destructor_callback_`. It runs when the operation is dropped.
    destructor_callback: Option<Box<dyn FnOnce()>>,
}

impl<'a> CombinedAccessSetupOperation<'a> {
    /// The constructor. The delegate and the destructor callback are required,
    /// as the C++ `DCHECK`s say.
    pub fn new(delegate: &'a dyn Delegate, destructor_callback: Box<dyn FnOnce()>) -> Self {
        Self {
            current_status: None,
            delegate,
            destructor_callback: Some(destructor_callback),
        }
    }

    /// `IsFinalStatus`: true for the status that ends the operation, with success
    /// or failure.
    pub fn is_final_status(status: Status) -> bool {
        OPERATION_FINISHED_STATUS.contains(&status)
    }

    /// `NotifyCombinedStatusChanged`. It stores the status, and passes it to the
    /// delegate.
    pub fn notify_combined_status_changed(&mut self, new_status: Status) {
        // The previous status is dropped, as in the C++ assignment.
        let _previous = self.current_status.replace(new_status);
        self.delegate.on_combined_status_change(new_status);
    }
}

impl Drop for CombinedAccessSetupOperation<'_> {
    /// `~CombinedAccessSetupOperation`: runs the destructor callback.
    fn drop(&mut self) {
        if let Some(callback) = self.destructor_callback.take() {
            callback();
        }
    }
}

/// `operator<<` for `Status`. The text is the one that the C++ writes.
impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Status::Connecting => "[Connecting]",
            Status::TimedOutConnecting => "[Timed out connecting]",
            Status::ConnectionDisconnected => "[Connection disconnected]",
            Status::SentMessageToPhoneAndWaitingForResponse => {
                "[Sent message to phone; waiting for response]"
            }
            Status::CompletedSuccessfully => "[Completed successfully]",
            Status::ProhibitedFromProvidingAccess => "[Prohibited from providing access]",
            Status::CompletedUserRejectedAllAccess => "[User rejected to grant access]",
            Status::OperationFailedOrCancelled => "[Operation failed or cancelled]",
            Status::CameraRollGrantedNotificationRejected => {
                "[User granted access to Camera Roll but rejected access to notification]"
            }
            Status::CameraRollRejectedNotificationGranted => {
                "[User rejected access to Camera Roll but granted access to notification]"
            }
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct RecordingDelegate {
        statuses: RefCell<Vec<Status>>,
    }

    impl Delegate for RecordingDelegate {
        fn on_combined_status_change(&self, new_status: Status) {
            self.statuses.borrow_mut().push(new_status);
        }
    }

    #[test]
    fn final_statuses() {
        assert!(!CombinedAccessSetupOperation::is_final_status(
            Status::Connecting
        ));
        assert!(!CombinedAccessSetupOperation::is_final_status(
            Status::SentMessageToPhoneAndWaitingForResponse
        ));
        assert!(CombinedAccessSetupOperation::is_final_status(
            Status::TimedOutConnecting
        ));
        assert!(CombinedAccessSetupOperation::is_final_status(
            Status::CameraRollRejectedNotificationGranted
        ));
    }

    #[test]
    fn values_match_cpp() {
        assert_eq!(Status::Connecting as i32, 1);
        assert_eq!(Status::SentMessageToPhoneAndWaitingForResponse as i32, 4);
        assert_eq!(Status::MAX_VALUE as i32, 10);
    }

    #[test]
    fn display_texts() {
        assert_eq!(Status::Connecting.to_string(), "[Connecting]");
        assert_eq!(
            Status::CompletedUserRejectedAllAccess.to_string(),
            "[User rejected to grant access]"
        );
    }

    #[test]
    fn notifies_delegate_and_runs_destructor_callback() {
        let delegate = RecordingDelegate::default();
        let destroyed = Rc::new(Cell::new(false));
        let flag = Rc::clone(&destroyed);
        {
            let mut operation =
                CombinedAccessSetupOperation::new(&delegate, Box::new(move || flag.set(true)));
            operation.notify_combined_status_changed(Status::Connecting);
            operation.notify_combined_status_changed(Status::CompletedSuccessfully);
            assert!(!destroyed.get());
        }
        assert!(destroyed.get());
        assert_eq!(
            *delegate.statuses.borrow(),
            vec![Status::Connecting, Status::CompletedSuccessfully]
        );
    }
}
