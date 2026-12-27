// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/types_unittest.cc`.
//!
//! The C++ compares the pretty-printed JSON. Here the JSON text is parsed
//! and the values are compared, which checks the same keys and values.

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{JsonOptions, Value};
use chromium_proto::components::feed::core::proto::v2::store::StreamContentHashList;

use crate::types::{
    persistent_metrics_data_from_dict, persistent_metrics_data_to_dict, to_content_revision,
    to_string_content_revision, ContentHashSet, ContentRevision, PersistentMetricsData,
};

fn unix_epoch() -> Time {
    Time::UNIX_EPOCH
}

#[test]
fn persistent_metrics_data_serializes_and_deserializes() {
    let data = PersistentMetricsData {
        accumulated_time_spent_in_feed: TimeDelta::from_hours(2),
        current_day_start: unix_epoch(),
        visit_start: unix_epoch() + TimeDelta::from_minutes(2),
        visit_end: unix_epoch() + TimeDelta::from_minutes(4),
        time_in_feed_for_good_visit: TimeDelta::from_secs(30),
        did_report_good_visit: true,
        did_scroll_in_visit: true,
    };

    let serialized_dict = persistent_metrics_data_to_dict(&data);
    let deserialized_dict = persistent_metrics_data_from_dict(&serialized_dict);
    let expected = Value::from_json(
        r#"{
   "day_start": "11644473600000000",
   "did_report_good_visit": true,
   "did_scroll_in_visit": true,
   "time_in_feed_for_good_visit": "30000000",
   "time_spent_in_feed": "7200000000",
   "visit_end": "11644473840000000",
   "visit_start": "11644473720000000"
}
"#,
    );
    assert_eq!(Some(Value::Dict(serialized_dict)), expected);

    assert_eq!(
        data.accumulated_time_spent_in_feed,
        deserialized_dict.accumulated_time_spent_in_feed
    );
    assert_eq!(data.current_day_start, deserialized_dict.current_day_start);
    assert_eq!(data.visit_start, deserialized_dict.visit_start);
    assert_eq!(data.visit_end, deserialized_dict.visit_end);
    assert_eq!(
        data.time_in_feed_for_good_visit,
        deserialized_dict.time_in_feed_for_good_visit
    );
    assert_eq!(
        data.did_report_good_visit,
        deserialized_dict.did_report_good_visit
    );
    assert_eq!(
        data.did_scroll_in_visit,
        deserialized_dict.did_scroll_in_visit
    );
}

#[test]
fn persistent_metrics_data_default_values_for_good_visits() {
    let data = PersistentMetricsData {
        accumulated_time_spent_in_feed: TimeDelta::from_hours(2),
        current_day_start: unix_epoch(),
        ..Default::default()
    };

    let serialized_dict = persistent_metrics_data_to_dict(&data);
    let deserialized_dict = persistent_metrics_data_from_dict(&serialized_dict);
    let expected = Value::from_json(
        r#"{
   "day_start": "11644473600000000",
   "did_report_good_visit": false,
   "did_scroll_in_visit": false,
   "time_in_feed_for_good_visit": "0",
   "time_spent_in_feed": "7200000000",
   "visit_end": "0",
   "visit_start": "0"
}
"#,
    );
    assert_eq!(Some(Value::Dict(serialized_dict)), expected);

    assert_eq!(
        data.accumulated_time_spent_in_feed,
        deserialized_dict.accumulated_time_spent_in_feed
    );
    assert_eq!(data.current_day_start, deserialized_dict.current_day_start);
    assert_eq!(Time::default(), deserialized_dict.visit_start);
    assert_eq!(Time::default(), deserialized_dict.visit_end);
    assert_eq!(
        TimeDelta::from_secs(0),
        deserialized_dict.time_in_feed_for_good_visit
    );
    assert!(!deserialized_dict.did_report_good_visit);
    assert!(!deserialized_dict.did_scroll_in_visit);
}

#[test]
fn persistent_metrics_data_can_handle_missing_good_visits_state() {
    let value = Value::from_json_with(
        r#"{
   "day_start": "11644473600000000",
   "time_spent_in_feed": "7200000000"
}
"#,
        JsonOptions::CHROMIUM_EXTENSIONS,
    );
    let Some(Value::Dict(dict)) = value else {
        panic!("the JSON is a dictionary");
    };

    let data = persistent_metrics_data_from_dict(&dict);
    assert_eq!(Time::default(), data.visit_start);
    assert_eq!(Time::default(), data.visit_end);
    assert_eq!(TimeDelta::from_secs(0), data.time_in_feed_for_good_visit);
    assert!(!data.did_report_good_visit);
    assert!(!data.did_scroll_in_visit);
}

#[test]
fn to_content_revision_round_trip() {
    // The C++ generator gives the first ID, which is 1.
    let cr = ContentRevision::from_unsafe_value(1);
    assert_eq!("c/1", to_string_content_revision(cr));
    assert_eq!(cr, to_content_revision(&to_string_content_revision(cr)));
    assert_eq!(ContentRevision::default(), to_content_revision("2"));
    assert_eq!(ContentRevision::default(), to_content_revision("c"));
    assert_eq!(ContentRevision::default(), to_content_revision("c/"));
}

#[test]
fn content_hash_set() {
    let g1 = StreamContentHashList {
        hashes: vec![3, 1],
        ..Default::default()
    };
    let g2 = StreamContentHashList {
        hashes: vec![2],
        ..Default::default()
    };
    let v123 = ContentHashSet::new(vec![g1, g2]);

    let h1 = StreamContentHashList {
        hashes: vec![4],
        ..Default::default()
    };
    let h2 = StreamContentHashList {
        hashes: vec![1, 3],
        ..Default::default()
    };
    let h3 = StreamContentHashList {
        hashes: vec![2],
        ..Default::default()
    };
    let v1234 = ContentHashSet::new(vec![h1, h2, h3]);

    assert!(v1234.contains_all_of(&v123));
    assert!(!v123.contains_all_of(&v1234));
    assert!(v1234.contains(4));
    assert!(!v123.contains(4));
    assert!(!v123.is_empty());
    assert!(ContentHashSet::default().is_empty());

    // The C++ commented-out check of the sorted values, which is run here.
    let actual_values: Vec<u32> = v1234.sorted_hashes().iter().copied().collect();
    assert_eq!(vec![1, 2, 3, 4], actual_values);
}

#[test]
fn content_hash_set_equality_compares_sorted_hashes_only() {
    // The C++ `operator==` compares the sorted hashes, so the same hashes in
    // another order of lists are equal.
    let a = ContentHashSet::new(vec![
        StreamContentHashList {
            hashes: vec![3, 1],
            ..Default::default()
        },
        StreamContentHashList {
            hashes: vec![2],
            ..Default::default()
        },
    ]);
    let b = ContentHashSet::new(vec![
        StreamContentHashList {
            hashes: vec![2],
            ..Default::default()
        },
        StreamContentHashList {
            hashes: vec![1, 3],
            ..Default::default()
        },
    ]);
    assert_eq!(a, b);
    assert_ne!(a, ContentHashSet::default());
}

/// The strings may hold any bytes, as in C++.
#[test]
fn debug_stream_data_keeps_bytes_that_are_not_utf8() {
    let data = super::DebugStreamData {
        fetch_info: Some(super::NetworkResponseInfo {
            bless_nonce: vec![0xff, 0x00, 0xfe],
            ..Default::default()
        }),
        upload_info: None,
        load_stream_status: vec![0x80, 0xc0],
    };
    let read = super::deserialize_debug_stream_data(&super::serialize_debug_stream_data(&data));
    let read = read.expect("the pickle is current");
    assert_eq!(data.load_stream_status, read.load_stream_status);
    let nonce = read.fetch_info.map(|info| info.bless_nonce);
    assert_eq!(Some(vec![0xff, 0x00, 0xfe]), nonce);
}
