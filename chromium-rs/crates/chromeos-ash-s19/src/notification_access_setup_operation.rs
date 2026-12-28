// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_access_setup_operation.h`
//! and `.cc`.
//!
//! The UMA histograms are recorded into a [`Histograms`] that the caller
//! passes in, because the C++ records into the process-wide UMA system. The
//! C++ friend `MultideviceFeatureAccessManager` is not in this crate, so the
//! constructor and `notify_notification_status_changed` are public.

use std::fmt;
use std::time::Instant;

use chromium_base::metrics::Histograms;

const ALL_STATUSES_HISTOGRAM: &str = "PhoneHub.NotificationAccessSetup.AllStatuses";
const LAST_STATUS_HISTOGRAM: &str = "PhoneHub.NotificationAccessSetup.LastStatus";
const SUCCESSFUL_SETUP_DURATION_HISTOGRAM: &str =
    "PhoneHub.NotificationAccessSetup.SuccessfulSetupDuration";

/// Status values which are considered "final" - i.e., once the status of an
/// operation changes to one of these values, the operation has completed.
const OPERATION_FINISHED_STATUS: [Status; 4] = [
    Status::TimedOutConnecting,
    Status::ConnectionDisconnected,
    Status::CompletedSuccessfully,
    Status::ProhibitedFromProvidingAccess,
];

/// `NotificationAccessSetupOperation::Status`. The numeric values are persisted
/// to logs and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Status {
    /// Connecting to the phone in order to set up notification access.
    Connecting = 1,
    /// No connection was able to be made to the phone within the expected time
    /// period.
    TimedOutConnecting = 2,
    /// A connection to the phone was successful, but it unexpectedly became
    /// disconnected before the setup flow could complete.
    ConnectionDisconnected = 3,
    /// A connection to the phone has succeeded, and a message has been sent to
    /// the phone to start the notification access opt-in flow.
    SentMessageToPhoneAndWaitingForResponse = 4,
    /// The user has completed the phone-side opt-in flow.
    CompletedSuccessfully = 5,
    /// The user's phone is prohibited from granting notification access (e.g.,
    /// the user could be using a Work Profile).
    ProhibitedFromProvidingAccess = 6,
}

impl Status {
    /// `kMaxValue`.
    pub const MAX_VALUE: Status = Status::ProhibitedFromProvidingAccess;
}

impl fmt::Display for Status {
    /// `operator<<(std::ostream&, Status)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Connecting => "[Connecting]",
            Status::TimedOutConnecting => "[Timed out connecting]",
            Status::ConnectionDisconnected => "[Connection disconnected]",
            Status::SentMessageToPhoneAndWaitingForResponse => {
                "[Sent message to phone; waiting for response]"
            }
            Status::CompletedSuccessfully => "[Completed successfully]",
            Status::ProhibitedFromProvidingAccess => "[Prohibited from providing access]",
        })
    }
}

/// `NotificationAccessSetupOperation::Delegate`.
pub trait Delegate {
    /// Called when status of the setup flow has changed.
    fn on_notification_status_change(&self, new_status: Status);
}

/// Implements the notification access setup flow. While an instance exists, the
/// flow continues until the status reaches a final status. Dropping the
/// instance cancels the operation: the destructor callback runs then.
pub struct NotificationAccessSetupOperation<'a> {
    current_status: Option<Status>,
    start_timestamp: Instant,
    delegate: &'a dyn Delegate,
    destructor_callback: Option<Box<dyn FnOnce() + 'a>>,
    histograms: Histograms,
}

impl<'a> NotificationAccessSetupOperation<'a> {
    /// Returns true if the provided status is the final one for this operation,
    /// indicating either success or failure.
    pub fn is_final_status(status: Status) -> bool {
        OPERATION_FINISHED_STATUS.contains(&status)
    }

    /// The C++ private constructor, which the friend class calls.
    pub fn new(
        delegate: &'a dyn Delegate,
        destructor_callback: Box<dyn FnOnce() + 'a>,
        histograms: Histograms,
    ) -> Self {
        Self {
            current_status: None,
            start_timestamp: Instant::now(),
            delegate,
            destructor_callback: Some(destructor_callback),
            histograms,
        }
    }

    /// The status that was last notified, if any.
    pub fn current_status(&self) -> Option<Status> {
        self.current_status
    }

    /// `NotifyNotificationStatusChanged`.
    pub fn notify_notification_status_changed(&mut self, new_status: Status) {
        self.histograms
            .record(ALL_STATUSES_HISTOGRAM, new_status as i64);

        if new_status == Status::CompletedSuccessfully {
            let elapsed = self.start_timestamp.elapsed();
            // The sample is the duration in milliseconds. The stand-in keeps the
            // raw sample; the C++ bucket range (1 s to 10 min, 50 buckets) is
            // not modelled.
            self.histograms.record(
                SUCCESSFUL_SETUP_DURATION_HISTOGRAM,
                elapsed.as_millis().min(i64::MAX as u128) as i64,
            );
        }

        self.current_status = Some(new_status);
        self.delegate.on_notification_status_change(new_status);
    }
}

impl Drop for NotificationAccessSetupOperation<'_> {
    /// `~NotificationAccessSetupOperation`.
    fn drop(&mut self) {
        if let Some(status) = self.current_status {
            self.histograms.record(LAST_STATUS_HISTOGRAM, status as i64);
        }
        if let Some(callback) = self.destructor_callback.take() {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct FakeDelegate {
        statuses: RefCell<Vec<Status>>,
    }

    impl Delegate for FakeDelegate {
        fn on_notification_status_change(&self, new_status: Status) {
            self.statuses.borrow_mut().push(new_status);
        }
    }

    #[test]
    fn is_final_status() {
        assert!(!NotificationAccessSetupOperation::is_final_status(
            Status::Connecting
        ));
        assert!(!NotificationAccessSetupOperation::is_final_status(
            Status::SentMessageToPhoneAndWaitingForResponse
        ));
        assert!(NotificationAccessSetupOperation::is_final_status(
            Status::TimedOutConnecting
        ));
        assert!(NotificationAccessSetupOperation::is_final_status(
            Status::ConnectionDisconnected
        ));
        assert!(NotificationAccessSetupOperation::is_final_status(
            Status::CompletedSuccessfully
        ));
        assert!(NotificationAccessSetupOperation::is_final_status(
            Status::ProhibitedFromProvidingAccess
        ));
    }

    #[test]
    fn status_values_match_cpp() {
        assert_eq!(Status::Connecting as i32, 1);
        assert_eq!(Status::ProhibitedFromProvidingAccess as i32, 6);
        assert_eq!(Status::MAX_VALUE, Status::ProhibitedFromProvidingAccess);
    }

    #[test]
    fn status_display() {
        assert_eq!(Status::Connecting.to_string(), "[Connecting]");
        assert_eq!(
            Status::SentMessageToPhoneAndWaitingForResponse.to_string(),
            "[Sent message to phone; waiting for response]"
        );
    }

    #[test]
    fn notify_records_and_forwards() {
        let delegate = FakeDelegate::default();
        let histograms = Histograms::default();
        let mut operation =
            NotificationAccessSetupOperation::new(&delegate, Box::new(|| {}), histograms.clone());
        assert_eq!(operation.current_status(), None);
        operation.notify_notification_status_changed(Status::Connecting);
        operation.notify_notification_status_changed(Status::CompletedSuccessfully);
        assert_eq!(
            *delegate.statuses.borrow(),
            vec![Status::Connecting, Status::CompletedSuccessfully]
        );
        assert_eq!(histograms.total(ALL_STATUSES_HISTOGRAM), 2);
        assert_eq!(histograms.count(ALL_STATUSES_HISTOGRAM, 5), 1);
        assert_eq!(histograms.total(SUCCESSFUL_SETUP_DURATION_HISTOGRAM), 1);
        assert_eq!(histograms.total(LAST_STATUS_HISTOGRAM), 0);
        drop(operation);
        assert_eq!(histograms.samples(LAST_STATUS_HISTOGRAM), vec![5]);
    }

    #[test]
    fn drop_runs_destructor_callback_without_status() {
        let delegate = FakeDelegate::default();
        let histograms = Histograms::default();
        let ran = Rc::new(RefCell::new(0));
        let ran_in_callback = Rc::clone(&ran);
        let operation = NotificationAccessSetupOperation::new(
            &delegate,
            Box::new(move || *ran_in_callback.borrow_mut() += 1),
            histograms.clone(),
        );
        drop(operation);
        assert_eq!(*ran.borrow(), 1);
        assert_eq!(histograms.total(LAST_STATUS_HISTOGRAM), 0);
    }
}
