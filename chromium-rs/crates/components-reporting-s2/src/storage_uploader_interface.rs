// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/storage/storage_uploader_interface.h` and
//! `.cc`.

use chromium_proto::components::reporting::proto::synced::record::{
    EncryptedRecord, SequenceInformation,
};
use components_reporting_s1::resource_manager::ScopedReservation;
use components_reporting_s1::status::Status;
use components_skills_s1::statusor::StatusOr;

/// `UploaderInterface::UploadReason`: why an upload is started. The values
/// are persisted to logs: do not renumber them or reuse a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum UploadReason {
    /// Dummy value, should not be attached to any upload.
    Unknown = 0,
    /// Upload triggered by manual Flush call.
    Manual = 1,
    /// Upload requesting encryption key delivery/update.
    KeyDelivery = 2,
    /// Upload triggered by periodic queue timer.
    Periodic = 3,
    /// Upload after IMMEDIATE event is enqueued.
    ImmediateFlush = 4,
    /// Retry after any upload failure.
    FailureRetry = 5,
    /// Retry when some time after upload the events are still not confirmed by
    /// the server.
    IncompleteRetry = 6,
    /// Automatic upload when queue initialization found the queue is not empty
    /// (some events remained after shutdown and restart).
    InitResume = 7,
}

impl UploadReason {
    /// `UploadReason::MAX_REASON`: one past the last reason.
    pub const MAX_REASON: u32 = 8;
}

/// `UploaderInterface::UploaderInterfaceResultCb`: receives the uploader that
/// is instantiated, or the error status.
pub type UploaderInterfaceResultCb = Box<dyn FnOnce(StatusOr<Box<dyn UploaderInterface>>)>;

/// `UploaderInterface::AsyncStartUploaderCb`: instantiates an uploader for a
/// reason, and passes it to the callback.
pub type AsyncStartUploaderCb = Box<dyn Fn(UploadReason, UploaderInterfaceResultCb)>;

/// `UploaderInterface`: the object that a StorageQueue uploads records with.
/// It is created by an [`AsyncStartUploaderCb`]. The queue takes ownership of
/// it and discards it after [`UploaderInterface::completed`] returns.
pub trait UploaderInterface {
    /// Unserializes every record and hands ownership over for processing
    /// (e.g. to add to the network message). Calls `processed_cb` after the
    /// record or error status has been processed, with true if next record
    /// needs to be delivered and false if the Uploader should stop.
    fn process_record(
        &mut self,
        record: EncryptedRecord,
        scoped_reservation: ScopedReservation,
        processed_cb: Box<dyn FnOnce(bool)>,
    );

    /// Makes a note of a gap `[start, start + count)`. Calls `processed_cb`
    /// after the record or error status has been processed, with true if
    /// next record needs to be delivered and false if the Uploader should
    /// stop.
    fn process_gap(
        &mut self,
        start: SequenceInformation,
        count: u64,
        processed_cb: Box<dyn FnOnce(bool)>,
    );

    /// Finalizes the upload (e.g. sends the message to server and gets the
    /// response). Called always, regardless of whether there were errors.
    fn completed(&mut self, final_status: Status);
}

/// `UploaderInterface::ReasonToString`: the name of the reason.
pub fn reason_to_string(reason: UploadReason) -> &'static str {
    match reason {
        UploadReason::Unknown => "UNKNOWN",
        UploadReason::Manual => "MANUAL",
        UploadReason::KeyDelivery => "KEY_DELIVERY",
        UploadReason::Periodic => "PERIODIC",
        UploadReason::ImmediateFlush => "IMMEDIATE_FLUSH",
        UploadReason::FailureRetry => "FAILURE_RETRY",
        UploadReason::IncompleteRetry => "INCOMPLETE_RETRY",
        UploadReason::InitResume => "INIT_RESUME",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_names() {
        assert_eq!("UNKNOWN", reason_to_string(UploadReason::Unknown));
        assert_eq!("INIT_RESUME", reason_to_string(UploadReason::InitResume));
        assert_eq!(8, UploadReason::MAX_REASON);
    }
}
