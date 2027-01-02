// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/enterprise_reporting/history_converter.{h,cc}`.
//!
//! The C++ `mojo::StructPtr` result is never null, so it is returned by value.

use chromium_proto::components::reporting::proto::synced::health::{
    BlockedDestinationsUpdatedCall, ConfirmRecordUploadCall, ERPHealthData, EnqueueRecordCall,
    FlushPriorityCall, HealthDataHistory, StorageQueueAction, StorageQueueAction_ActionOneof,
    UploadEncryptedRecordCall, UploadItem, UploadItem_ItemOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};
use chromium_proto::components::reporting::proto::synced::status::StatusProto;
use components_reporting_s1::status::Status;

use crate::enterprise_reporting_mojom::{
    ErpHistoryData, ErpHistoryEvent, ErpHistoryEventParameter as Param,
};

/// `StatusFromProto`: the text of the status, as `Status::ToString` gives it.
fn status_from_proto(source: &StatusProto) -> String {
    let mut status = Status::default();
    status.restore_from(source);
    status.to_string()
}

/// `PopulateStorageQueueAction`.
fn populate_storage_queue_action(source: &StorageQueueAction, dest: &mut ErpHistoryEvent) {
    dest.call = "QueueAction".to_owned();
    match &source.action {
        Some(StorageQueueAction_ActionOneof::StorageEnqueue(enqueue)) => {
            dest.parameters.push(Param::new(
                "EnqueueSeqId",
                enqueue.sequencing_id().to_string(),
            ));
        }
        Some(StorageQueueAction_ActionOneof::StorageDequeue(dequeue)) => {
            dest.parameters.push(Param::new(
                "DequeueSeqId",
                dequeue.sequencing_id().to_string(),
            ));
            dest.parameters.push(Param::new(
                "DequeueCount",
                dequeue.records_count().to_string(),
            ));
        }
        _ => {
            dest.parameters.push(Param::new("UnknownAction", ""));
        }
    }
    dest.parameters
        .push(Param::new("Priority", priority_name(source.priority())));
    dest.status = status_from_proto(source.status());
}

/// `::reporting::Priority_Name`: the name, or the empty string for a value
/// that has none.
fn priority_name(priority: Priority) -> &'static str {
    priority.name()
}

/// `::reporting::Destination_Name`: the name, or the empty string for a value
/// that has none.
fn destination_name(destination: Destination) -> &'static str {
    destination.name()
}

/// `PopulateEnqueueRecord`.
fn populate_enqueue_record(source: &EnqueueRecordCall, dest: &mut ErpHistoryEvent) {
    dest.call = "Enqueue".to_owned();
    dest.parameters
        .push(Param::new("Priority", priority_name(source.priority())));
    dest.parameters.push(Param::new(
        "Destination",
        destination_name(source.destination()),
    ));
    dest.status = status_from_proto(source.status());
}

/// `PopulateFlushRecord`.
fn populate_flush_record(source: &FlushPriorityCall, dest: &mut ErpHistoryEvent) {
    dest.call = "Flush".to_owned();
    dest.parameters
        .push(Param::new("Priority", priority_name(source.priority())));
    dest.status = status_from_proto(source.status());
}

/// `PopulateConfirmRecord`.
fn populate_confirm_record(source: &ConfirmRecordUploadCall, dest: &mut ErpHistoryEvent) {
    dest.call = "Confirm".to_owned();
    dest.parameters.push(Param::new(
        "Sequencing_id",
        source.sequencing_id().to_string(),
    ));
    if source.force_confirm() {
        dest.parameters.push(Param::new("Force_confirm", "True"));
    }
    dest.parameters
        .push(Param::new("Priority", priority_name(source.priority())));
    dest.status = status_from_proto(source.status());
}

/// `PopulateUploadRecord`.
fn populate_upload_record(source: &UploadEncryptedRecordCall, dest: &mut ErpHistoryEvent) {
    dest.call = "Upload".to_owned();
    dest.parameters
        .push(Param::new("Reason", source.upload_reason().to_owned()));
    dest.parameters
        .push(Param::new("Priority", priority_name(source.priority())));
    for item in &source.items {
        dest.parameters.push(upload_item_parameter(item));
    }
    dest.status = status_from_proto(source.status());
}

/// The parameter of one item of an upload.
fn upload_item_parameter(item: &UploadItem) -> Param {
    match &item.item {
        Some(UploadItem_ItemOneof::Record(record)) => {
            Param::new("Record", format!("seq={}", record.sequencing_id()))
        }
        Some(UploadItem_ItemOneof::Gap(gap)) => Param::new(
            "Gap",
            format!("seq={} count={}", gap.sequencing_id(), gap.count()),
        ),
        None => Param::new("Unknown", ""),
    }
}

/// `PopulateBlockedRecord`. The status is not set, as in C++.
fn populate_blocked_record(
    source: &chromium_proto::components::reporting::proto::synced::health::BlockedRecordCall,
    dest: &mut ErpHistoryEvent,
) {
    dest.call = "BlockedRecord".to_owned();
    dest.parameters
        .push(Param::new("Priority", priority_name(source.priority())));
    dest.parameters.push(Param::new(
        "Destination",
        destination_name(source.destination()),
    ));
}

/// `PopulateBlockedDestinationsUpdated`.
fn populate_blocked_destinations_updated(
    source: &BlockedDestinationsUpdatedCall,
    dest: &mut ErpHistoryEvent,
) {
    dest.call = "BlockedDestinations".to_owned();
    for item in &source.destinations {
        dest.parameters
            .push(Param::new("Destination", destination_name(*item)));
    }
}

/// `ConvertHistory`: the events of `data`, in their order.
pub fn convert_history(data: &ERPHealthData) -> ErpHistoryData {
    let mut result = ErpHistoryData::default();
    for history in &data.history {
        result.events.push(ErpHistoryEvent {
            time: history.timestamp_seconds(),
            ..ErpHistoryEvent::default()
        });
        let Some(dest) = result.events.last_mut() else {
            continue;
        };
        populate_event(history, dest);
    }
    result
}

/// Fills `dest` from the record of `history`. A record that no case names gets
/// the call `UNKNOWN`.
fn populate_event(history: &HealthDataHistory, dest: &mut ErpHistoryEvent) {
    if history.has_enqueue_record_call() {
        populate_enqueue_record(history.enqueue_record_call(), dest);
    } else if history.has_flush_priority_call() {
        populate_flush_record(history.flush_priority_call(), dest);
    } else if history.has_upload_encrypted_record_call() {
        populate_upload_record(history.upload_encrypted_record_call(), dest);
    } else if history.has_confirm_record_upload_call() {
        populate_confirm_record(history.confirm_record_upload_call(), dest);
    } else if history.has_storage_queue_action() {
        populate_storage_queue_action(history.storage_queue_action(), dest);
    } else if history.has_blocked_record_call() {
        populate_blocked_record(history.blocked_record_call(), dest);
    } else if history.has_blocked_destinations_updated_call() {
        populate_blocked_destinations_updated(history.blocked_destinations_updated_call(), dest);
    } else {
        dest.call = "UNKNOWN".to_owned();
        dest.status = "N/A".to_owned();
    }
}
