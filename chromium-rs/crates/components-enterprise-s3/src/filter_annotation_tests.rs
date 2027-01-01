// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `filter_annotation.rs`, ported from `filter_annotation_unittest.cc`.

use super::*;

const TASK_TYPE: &str = "task_type1";
const SOURCE_HOST: &str = "sub.domain1.com";
const KEY1: &str = "key1";
const VALUE1: &str = "value1";

fn creation_timestamp() -> Time {
    // `base::Time::UnixEpoch()`.
    Time::UNIX_EPOCH
}

fn test_uuid() -> Uuid {
    Uuid::parse_lowercase("00000000-0000-0000-0000-000000000000").expect("valid uuid")
}

#[test]
fn filter_attribute_constructor() {
    let attr = FilterAttribute::new(KEY1.to_owned(), VALUE1.to_owned());
    assert_eq!(attr.key, KEY1);
    assert_eq!(attr.value, VALUE1);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn filter_attribute_constructor_rejects_empty_key() {
    let _ = FilterAttribute::new(String::new(), VALUE1.to_owned());
}

#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn filter_attribute_constructor_rejects_empty_value() {
    let _ = FilterAttribute::new(KEY1.to_owned(), String::new());
}

#[test]
fn filter_annotation_constructor() {
    let attr = FilterAttribute::new(KEY1.to_owned(), VALUE1.to_owned());
    let annotation = FilterAnnotation::new(
        test_uuid(),
        TASK_TYPE.to_owned(),
        SOURCE_HOST.to_owned(),
        creation_timestamp(),
        vec![attr.clone()],
    );
    assert_eq!(annotation.task_type, TASK_TYPE);
    assert_eq!(annotation.source_host, SOURCE_HOST);
    assert_eq!(annotation.creation_timestamp, creation_timestamp());
    assert_eq!(annotation.attributes.len(), 1);
    assert_eq!(annotation.attributes[0], attr);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn filter_annotation_constructor_rejects_empty_task_type() {
    let _ = FilterAnnotation::new(
        test_uuid(),
        String::new(),
        SOURCE_HOST.to_owned(),
        creation_timestamp(),
        vec![],
    );
}

#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn filter_annotation_constructor_rejects_empty_source_host() {
    let _ = FilterAnnotation::new(
        test_uuid(),
        TASK_TYPE.to_owned(),
        String::new(),
        creation_timestamp(),
        vec![],
    );
}

#[test]
fn filter_attribute_to_string() {
    let attr = FilterAttribute::new(KEY1.to_owned(), VALUE1.to_owned());
    assert_eq!(attr.to_string(), "FilterAttribute(key=key1, value=value1)");
}

#[test]
fn filter_annotation_to_string() {
    let attr = FilterAttribute::new(KEY1.to_owned(), VALUE1.to_owned());
    let annotation = FilterAnnotation::new(
        test_uuid(),
        TASK_TYPE.to_owned(),
        SOURCE_HOST.to_owned(),
        creation_timestamp(),
        vec![attr],
    );
    // `UnixEpoch()` is 11644473600 seconds after the Windows epoch, the origin
    // of `base::Time`, as `ToDeltaSinceWindowsEpoch()` counts it.
    let expected = format!(
        "FilterAnnotation(id=00000000-0000-0000-0000-000000000000, task_type=task_type1, source_host=sub.domain1.com, creation_timestamp={}, attributes=[FilterAttribute(key=key1, value=value1)])",
        11_644_473_600_000_000_i64
    );
    assert_eq!(annotation.to_string(), expected);
}
