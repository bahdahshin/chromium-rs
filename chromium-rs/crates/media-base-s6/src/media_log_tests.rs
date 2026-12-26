// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_log_unittest.cc`.
//!
//! The C++ test uses `MockMediaLog`, which is in `media/test`, not in this
//! slice. The recording backend here does the same job: it keeps each record.

use crate::media_log::{system_error_code_to_string, MediaLog, MediaLogBackend};
use crate::media_log_events::{LoadEvent, WebMediaPlayerCreatedOriginEvent};
use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s4::media_log_record::MediaLogRecord;
use std::sync::{Arc, Mutex};

type Records = Arc<Mutex<Vec<MediaLogRecord>>>;

/// Keeps every record in `records`.
struct RecordingBackend {
    records: Records,
}

impl MediaLogBackend for RecordingBackend {
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        self.records
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(record);
    }
}

/// A root log that records into `records`.
fn recording_root(records: &Records) -> MediaLog {
    MediaLog::with_backend(Box::new(RecordingBackend {
        records: Arc::clone(records),
    }))
}

/// The most recent record in `records`.
fn most_recent(records: &Records) -> Option<MediaLogRecord> {
    records
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .last()
        .cloned()
}

fn count(records: &Records) -> usize {
    records.lock().unwrap_or_else(|p| p.into_inner()).len()
}

#[test]
fn events_are_forwarded() {
    // The root log receives the events of its clone.
    let records: Records = Arc::default();
    let root_log = recording_root(&records);
    let child_media_log = root_log.clone_log();
    child_media_log.add_message(MediaLogMessageLevel::Error, "test");
    assert_eq!(count(&records), 1);
}

#[test]
fn events_are_not_forwarded_after_invalidate() {
    // The root log drops its records once it is gone.
    let records: Records = Arc::default();
    let root_log = recording_root(&records);
    let child_media_log = root_log.clone_log();
    drop(root_log);
    child_media_log.add_message(MediaLogMessageLevel::Error, "test");
    assert_eq!(count(&records), 0);
}

#[test]
fn cloned_logs_inherit_parent_player_id() {
    let records: Records = Arc::default();
    let root_log = recording_root(&records);
    let child_media_log = root_log.clone_log();
    child_media_log.add_message(MediaLogMessageLevel::Error, "test");
    let event = most_recent(&records);
    assert!(event.is_some());
    assert_eq!(event.map(|e| e.id.value()), Some(0));
}

#[test]
fn dont_truncate_short_url_string() {
    let records: Records = Arc::default();
    let root_log = recording_root(&records);
    let short_url = "chromium.org";

    // The load event does not truncate a short URL.
    root_log.add_event::<LoadEvent>(short_url.as_bytes());
    let event = most_recent(&records).expect("a record");
    assert_eq!(
        event.params.get("url").and_then(|v| v.as_str()),
        Some("chromium.org")
    );

    // The created event does not truncate a short URL.
    root_log.add_event::<WebMediaPlayerCreatedOriginEvent>(short_url.as_bytes());
    let event = most_recent(&records).expect("a record");
    assert_eq!(
        event.params.get("origin_url").and_then(|v| v.as_str()),
        Some("chromium.org")
    );
}

#[test]
fn truncate_long_url_strings() {
    let records: Records = Arc::default();
    let root_log = recording_root(&records);

    // A URL that is longer than the limit of 1000 bytes.
    let long_url = "c".repeat(1010);
    // It keeps 997 bytes and then "...".
    let expected_url = format!("{}...", "c".repeat(1000 - 3));

    root_log.add_event::<LoadEvent>(long_url.as_bytes());
    let event = most_recent(&records).expect("a record");
    assert_eq!(
        event.params.get("url").and_then(|v| v.as_str()),
        Some(expected_url.as_str())
    );

    root_log.add_event::<WebMediaPlayerCreatedOriginEvent>(long_url.as_bytes());
    let event = most_recent(&records).expect("a record");
    assert_eq!(
        event.params.get("origin_url").and_then(|v| v.as_str()),
        Some(expected_url.as_str())
    );
    assert_eq!(count(&records), 2);
}

#[test]
fn plog() {
    let records: Records = Arc::default();
    let root_log = recording_root(&records);
    const TEST_ERROR: i32 = 28;
    crate::media_plog!(Error, TEST_ERROR, &root_log, "Testing");

    assert_eq!(count(&records), 1);
    let event = most_recent(&records).expect("a record");
    let expected = format!("Testing: {}", system_error_code_to_string(TEST_ERROR));
    assert!(expected.ends_with(" (28)"));
    assert!(!expected.contains("os error"));
    assert_eq!(
        event.params.get("error").and_then(|v| v.as_str()),
        Some(expected.as_str())
    );
}
