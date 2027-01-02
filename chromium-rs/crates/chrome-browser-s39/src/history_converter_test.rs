// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `history_converter.rs`, ported from `history_converter_unittest.cc`.
//!
//! The gmock matchers `UnorderedElementsAre` are [`assert_parameters`], which
//! sorts both sides, and `ElementsAre` is an exact comparison of the events.

use chromium_proto::components::reporting::proto::synced::health::{
    BlockedDestinationsUpdatedCall, BlockedRecordCall, ConfirmRecordUploadCall, ERPHealthData,
    EnqueueRecordCall, FlushPriorityCall, HealthDataHistory, HealthDataHistory_RecordOneof,
    StorageDequeue, StorageEnqueue, StorageQueueAction, StorageQueueAction_ActionOneof,
    UploadEncryptedRecordCall, UploadGapItem, UploadItem, UploadItem_ItemOneof, UploadRecordItem,
};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};
use chromium_proto::components::reporting::proto::synced::status::StatusProto;
use components_reporting_s1::status::Status;

use crate::enterprise_reporting_mojom::ErpHistoryEvent;
use crate::history_converter::convert_history;

const TIMESTAMP: i64 = 9876;

/// A status of `Status::StatusOK().SaveTo(...)`.
fn status_ok() -> StatusProto {
    let mut status = StatusProto::default();
    Status::status_ok().save_to(&mut status);
    status
}

/// A history entry with the timestamp of the tests.
fn history_with(record: HealthDataHistory_RecordOneof) -> HealthDataHistory {
    HealthDataHistory {
        timestamp_seconds: Some(TIMESTAMP),
        record: Some(record),
        unknown_fields: Vec::new(),
    }
}

fn data_with(history: Vec<HealthDataHistory>) -> ERPHealthData {
    ERPHealthData {
        history,
        unknown_fields: Vec::new(),
    }
}

/// Matches `UnorderedElementsAre` of `(name, value)` pairs.
fn assert_parameters(event: &ErpHistoryEvent, expected: &[(&str, &str)]) {
    let mut actual: Vec<(&str, &str)> = event
        .parameters
        .iter()
        .map(|p| (p.name.as_str(), p.value.as_str()))
        .collect();
    let mut expected = expected.to_vec();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

/// Matches `ElementsAre` of one event with the given call, parameters, status
/// and time.
fn assert_one_event(
    events: &[ErpHistoryEvent],
    call: &str,
    parameters: &[(&str, &str)],
    status: Option<&str>,
) {
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.call, call);
    assert_parameters(event, parameters);
    if let Some(status) = status {
        assert_eq!(event.status, status);
    }
    assert_eq!(event.time, TIMESTAMP);
}

#[test]
fn storage_queue_enqueue_test() {
    let storage_record = StorageQueueAction {
        priority: Some(Priority::FAST_BATCH),
        status: Some(status_ok()),
        action: Some(StorageQueueAction_ActionOneof::StorageEnqueue(
            StorageEnqueue {
                sequencing_id: Some(123),
                unknown_fields: Vec::new(),
            },
        )),
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::StorageQueueAction(storage_record),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "QueueAction",
        &[("EnqueueSeqId", "123"), ("Priority", "FAST_BATCH")],
        Some("OK"),
    );
}

#[test]
fn storage_queue_dequeue_test() {
    let storage_record = StorageQueueAction {
        priority: Some(Priority::FAST_BATCH),
        status: Some(status_ok()),
        action: Some(StorageQueueAction_ActionOneof::StorageDequeue(
            StorageDequeue {
                sequencing_id: Some(123),
                records_count: Some(5),
                unknown_fields: Vec::new(),
            },
        )),
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::StorageQueueAction(storage_record),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "QueueAction",
        &[
            ("DequeueSeqId", "123"),
            ("DequeueCount", "5"),
            ("Priority", "FAST_BATCH"),
        ],
        Some("OK"),
    );
}

#[test]
fn enqueue_record_call_test() {
    let call = EnqueueRecordCall {
        destination: Some(Destination::TELEMETRY_METRIC),
        priority: Some(Priority::MANUAL_BATCH),
        status: Some(status_ok()),
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::EnqueueRecordCall(call),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "Enqueue",
        &[
            ("Destination", "TELEMETRY_METRIC"),
            ("Priority", "MANUAL_BATCH"),
        ],
        Some("OK"),
    );
}

#[test]
fn flush_priority_call_test() {
    let call = FlushPriorityCall {
        priority: Some(Priority::MANUAL_BATCH),
        status: Some(status_ok()),
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::FlushPriorityCall(call),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "Flush",
        &[("Priority", "MANUAL_BATCH")],
        Some("OK"),
    );
}

#[test]
fn upload_encrypted_record_call_test() {
    let call = UploadEncryptedRecordCall {
        upload_reason: Some("MANUAL".to_owned()),
        priority: Some(Priority::MANUAL_BATCH),
        status: Some(status_ok()),
        items: vec![
            UploadItem {
                item: Some(UploadItem_ItemOneof::Record(UploadRecordItem {
                    sequencing_id: Some(123),
                    unknown_fields: Vec::new(),
                })),
                unknown_fields: Vec::new(),
            },
            UploadItem {
                item: Some(UploadItem_ItemOneof::Gap(UploadGapItem {
                    sequencing_id: Some(124),
                    count: Some(2),
                    unknown_fields: Vec::new(),
                })),
                unknown_fields: Vec::new(),
            },
            UploadItem {
                item: Some(UploadItem_ItemOneof::Record(UploadRecordItem {
                    sequencing_id: Some(126),
                    unknown_fields: Vec::new(),
                })),
                unknown_fields: Vec::new(),
            },
        ],
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::UploadEncryptedRecordCall(call),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "Upload",
        &[
            ("Reason", "MANUAL"),
            ("Priority", "MANUAL_BATCH"),
            ("Record", "seq=123"),
            ("Gap", "seq=124 count=2"),
            ("Record", "seq=126"),
        ],
        Some("OK"),
    );
}

#[test]
fn confirm_call_test() {
    let call = ConfirmRecordUploadCall {
        sequencing_id: Some(123),
        priority: Some(Priority::MANUAL_BATCH),
        status: Some(status_ok()),
        force_confirm: None,
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::ConfirmRecordUploadCall(call),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "Confirm",
        &[("Sequencing_id", "123"), ("Priority", "MANUAL_BATCH")],
        Some("OK"),
    );
}

#[test]
fn force_confirm_call_test() {
    let call = ConfirmRecordUploadCall {
        sequencing_id: Some(123),
        priority: Some(Priority::MANUAL_BATCH),
        force_confirm: Some(true),
        status: Some(status_ok()),
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::ConfirmRecordUploadCall(call),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "Confirm",
        &[
            ("Sequencing_id", "123"),
            ("Force_confirm", "True"),
            ("Priority", "MANUAL_BATCH"),
        ],
        Some("OK"),
    );
}

#[test]
fn blocked_record_call_test() {
    let call = BlockedRecordCall {
        destination: Some(Destination::OS_EVENTS),
        priority: Some(Priority::SECURITY),
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::BlockedRecordCall(call),
    )]);

    let converted = convert_history(&data);
    // The C++ test does not check the status, which is not set.
    assert_one_event(
        &converted.events,
        "BlockedRecord",
        &[("Destination", "OS_EVENTS"), ("Priority", "SECURITY")],
        None,
    );
}

#[test]
fn blocked_destinations_updated_call_test() {
    let call = BlockedDestinationsUpdatedCall {
        destinations: vec![
            Destination::TELEMETRY_METRIC,
            Destination::LOCK_UNLOCK_EVENTS,
        ],
        unknown_fields: Vec::new(),
    };
    let data = data_with(vec![history_with(
        HealthDataHistory_RecordOneof::BlockedDestinationsUpdatedCall(call),
    )]);

    let converted = convert_history(&data);
    assert_one_event(
        &converted.events,
        "BlockedDestinations",
        &[
            ("Destination", "TELEMETRY_METRIC"),
            ("Destination", "LOCK_UNLOCK_EVENTS"),
        ],
        None,
    );
}

#[test]
fn multiple_records_test() {
    let enqueue = history_with(HealthDataHistory_RecordOneof::EnqueueRecordCall(
        EnqueueRecordCall {
            destination: Some(Destination::TELEMETRY_METRIC),
            priority: Some(Priority::MANUAL_BATCH),
            status: Some(status_ok()),
            unknown_fields: Vec::new(),
        },
    ));
    let storage = history_with(HealthDataHistory_RecordOneof::StorageQueueAction(
        StorageQueueAction {
            priority: Some(Priority::MANUAL_BATCH),
            status: Some(status_ok()),
            action: Some(StorageQueueAction_ActionOneof::StorageEnqueue(
                StorageEnqueue {
                    sequencing_id: Some(123),
                    unknown_fields: Vec::new(),
                },
            )),
            unknown_fields: Vec::new(),
        },
    ));
    let upload = history_with(HealthDataHistory_RecordOneof::UploadEncryptedRecordCall(
        UploadEncryptedRecordCall {
            upload_reason: Some("MANUAL".to_owned()),
            priority: Some(Priority::MANUAL_BATCH),
            status: Some(status_ok()),
            items: vec![
                UploadItem {
                    item: Some(UploadItem_ItemOneof::Record(UploadRecordItem {
                        sequencing_id: Some(120),
                        unknown_fields: Vec::new(),
                    })),
                    unknown_fields: Vec::new(),
                },
                UploadItem {
                    item: Some(UploadItem_ItemOneof::Gap(UploadGapItem {
                        sequencing_id: Some(121),
                        count: Some(2),
                        unknown_fields: Vec::new(),
                    })),
                    unknown_fields: Vec::new(),
                },
                UploadItem {
                    item: Some(UploadItem_ItemOneof::Record(UploadRecordItem {
                        sequencing_id: Some(123),
                        unknown_fields: Vec::new(),
                    })),
                    unknown_fields: Vec::new(),
                },
            ],
            unknown_fields: Vec::new(),
        },
    ));
    let data = data_with(vec![enqueue, storage, upload]);

    let converted = convert_history(&data);
    assert_eq!(converted.events.len(), 3);
    let [enqueue_event, queue_event, upload_event] = converted.events.as_slice() else {
        panic!("three events are expected");
    };

    assert_eq!(enqueue_event.call, "Enqueue");
    assert_parameters(
        enqueue_event,
        &[
            ("Destination", "TELEMETRY_METRIC"),
            ("Priority", "MANUAL_BATCH"),
        ],
    );
    assert_eq!(enqueue_event.status, "OK");
    assert_eq!(enqueue_event.time, TIMESTAMP);

    assert_eq!(queue_event.call, "QueueAction");
    assert_parameters(
        queue_event,
        &[("EnqueueSeqId", "123"), ("Priority", "MANUAL_BATCH")],
    );
    assert_eq!(queue_event.status, "OK");
    assert_eq!(queue_event.time, TIMESTAMP);

    assert_eq!(upload_event.call, "Upload");
    assert_parameters(
        upload_event,
        &[
            ("Reason", "MANUAL"),
            ("Priority", "MANUAL_BATCH"),
            ("Record", "seq=120"),
            ("Gap", "seq=121 count=2"),
            ("Record", "seq=123"),
        ],
    );
    assert_eq!(upload_event.status, "OK");
    assert_eq!(upload_event.time, TIMESTAMP);
}

/// Not in the C++ tests: a record that no case names gets the call `UNKNOWN`,
/// and the parameters of an unknown upload item and an unknown action.
#[test]
fn unknown_cases_are_named() {
    let empty = HealthDataHistory {
        timestamp_seconds: Some(TIMESTAMP),
        record: None,
        unknown_fields: Vec::new(),
    };
    let converted = convert_history(&data_with(vec![empty]));
    assert_eq!(converted.events.len(), 1);
    assert_eq!(converted.events[0].call, "UNKNOWN");
    assert_eq!(converted.events[0].status, "N/A");

    let upload = history_with(HealthDataHistory_RecordOneof::UploadEncryptedRecordCall(
        UploadEncryptedRecordCall {
            items: vec![UploadItem {
                item: None,
                unknown_fields: Vec::new(),
            }],
            ..UploadEncryptedRecordCall::default()
        },
    ));
    let storage = history_with(HealthDataHistory_RecordOneof::StorageQueueAction(
        StorageQueueAction::default(),
    ));
    let converted = convert_history(&data_with(vec![upload, storage]));
    // The upload reason is always added, and is empty when unset.
    assert_parameters(
        &converted.events[0],
        &[
            ("Reason", ""),
            ("Priority", "UNDEFINED_PRIORITY"),
            ("Unknown", ""),
        ],
    );
    assert_parameters(
        &converted.events[1],
        &[("UnknownAction", ""), ("Priority", "UNDEFINED_PRIORITY")],
    );
}
