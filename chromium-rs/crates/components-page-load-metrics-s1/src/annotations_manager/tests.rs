// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `annotations_manager`, ported from `annotations_manager_unittest.cc`.
//! The C++ tests spin a `RunLoop` after each call. The calls here run at once,
//! so the `RunUntilIdle` calls are not needed. The text of the values is
//! compared with the same expected values.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;

const GLOBAL_NAMESPACE: &str = "global";

const ANNOTATION_NAME_1: &str = "annotation1";
const ANNOTATION_NAME_2: &str = "annotation2";

const ANNOTATION_VALUE_1: &str = "annotation_value1";
const ANNOTATION_VALUE_2: &str = "annotation_value2";

fn text_of(annotation: &Annotation) -> &str {
    match &annotation.value {
        AnnotationValue::Text(text) => text,
        AnnotationValue::Buffer(_) => panic!("expected a text value"),
    }
}

/// A flag that the callback sets, with the number of annotations it received.
fn recording_watch(expected_len: usize, flag: &Rc<Cell<bool>>) -> WatchAnnotationsCallback {
    let flag = Rc::clone(flag);
    Box::new(move |annotations: Vec<Annotation>| {
        assert_eq!(annotations.len(), expected_len);
        flag.set(true);
    })
}

#[test]
fn make_annotation_key_namespace_and_name() {
    let annotation = make_annotation(ANNOTATION_NAME_1, "ignored");
    assert_eq!(annotation.key.namespace, GLOBAL_NAMESPACE);
    assert_eq!(annotation.key.value, ANNOTATION_NAME_1);
}

#[test]
fn make_annotation_boolean_value() {
    let annotation = make_bool_annotation(ANNOTATION_NAME_1, true);
    assert_eq!(text_of(&annotation), "true");
}

#[test]
fn make_annotation_integer_value() {
    let annotation = make_int_annotation(ANNOTATION_NAME_1, 12345678);
    assert_eq!(text_of(&annotation), "12345678");
}

#[test]
fn make_annotation_text_value() {
    const SMALL_TEXT: &str = "This is a short text annotation";
    let annotation = make_annotation(ANNOTATION_NAME_1, SMALL_TEXT);
    assert_eq!(text_of(&annotation), SMALL_TEXT);
}

#[test]
fn make_annotation_large_text_value() {
    let large_text = "a".repeat(1024);
    let annotation = make_annotation(ANNOTATION_NAME_1, &large_text);
    match &annotation.value {
        AnnotationValue::Buffer(bytes) => assert_eq!(bytes, large_text.as_bytes()),
        AnnotationValue::Text(_) => panic!("expected a buffer value"),
    }
}

// A large value is kept as its bytes, also when the bytes are not UTF-8.
#[test]
fn make_annotation_large_non_utf8_value_keeps_bytes() {
    let large_bytes: Vec<u8> = (0..300u32).map(|i| (i % 256) as u8).collect();
    assert!(std::str::from_utf8(&large_bytes).is_err());
    let annotation = make_annotation(ANNOTATION_NAME_1, &large_bytes);
    match &annotation.value {
        AnnotationValue::Buffer(bytes) => assert_eq!(bytes, &large_bytes),
        AnnotationValue::Text(_) => panic!("expected a buffer value"),
    }
}

// A short value that is not UTF-8 cannot be FIDL text, so it is kept in a buffer.
#[test]
fn make_annotation_short_non_utf8_value_is_a_buffer() {
    let bytes: &[u8] = &[0xff, 0xfe, 0x00, 0x80];
    let annotation = make_annotation(ANNOTATION_NAME_1, bytes);
    assert_eq!(annotation.value, AnnotationValue::Buffer(bytes.to_vec()));
}

// Exactly 128 bytes of text stay text; one more byte makes a buffer.
#[test]
fn make_annotation_text_threshold_is_128_bytes() {
    let at_threshold = "b".repeat(ARBITRARY_TEXT_BUFFER_THRESHOLD);
    let over_threshold = "b".repeat(ARBITRARY_TEXT_BUFFER_THRESHOLD + 1);
    assert_eq!(
        make_annotation(ANNOTATION_NAME_1, &at_threshold).value,
        AnnotationValue::Text(at_threshold.clone())
    );
    assert_eq!(
        make_annotation(ANNOTATION_NAME_1, &over_threshold).value,
        AnnotationValue::Buffer(over_threshold.as_bytes().to_vec())
    );
}

// Basic verification that a single client can connect.
#[test]
fn single_client() {
    let annotations = AnnotationsManager::new();
    let _controller = annotations.connect();
}

// Verifies that multiple clients can connect.
#[test]
fn multiple_clients() {
    let annotations = AnnotationsManager::new();
    let _controller1 = annotations.connect();
    let _controller2 = annotations.connect();
}

// Verifies that WatchAnnotations() hanging-get behaviour:
// - first call returns all annotations.
// - watch when nothing has changed "hangs" until the next change.
// - watch after a change returns immediately.
#[test]
fn watch_annotations_hanging_get() {
    let annotations = AnnotationsManager::new();
    let controller = annotations.connect();

    // Dispatch an initial watch, that will return immediately.
    let received = Rc::new(Cell::new(false));
    controller.watch_annotations(recording_watch(0, &received));
    assert!(received.get());

    // Set a new watch, which should not return immediately, since nothing has
    // changed.
    received.set(false);
    controller.watch_annotations(recording_watch(1, &received));
    assert!(!received.get());

    // Set an annotation, to verify that the update is reported.
    annotations.update_annotations(
        vec![make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1)],
        vec![],
    );
    assert!(received.get());

    // Change the annotation, then call WatchAnnotations() to verify that it
    // returns immediately.
    annotations.update_annotations(
        vec![make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_2)],
        vec![],
    );
    received.set(false);
    controller.watch_annotations(recording_watch(1, &received));
    assert!(received.get());
}

// Verifies that a second watch while one is pending closes the binding.
#[test]
fn second_pending_watch_closes_binding() {
    let annotations = AnnotationsManager::new();
    let controller = annotations.connect();
    let received = Rc::new(Cell::new(false));
    controller.watch_annotations(recording_watch(0, &received));
    assert!(received.get());

    let pending = Rc::new(Cell::new(false));
    controller.watch_annotations(recording_watch(0, &pending));
    assert_eq!(controller.close_reason(), None);

    controller.watch_annotations(recording_watch(0, &pending));
    assert_eq!(
        controller.close_reason(),
        Some(BindingCloseReason::BadState)
    );
    assert!(!pending.get());
}

// Verifies that WatchAnnotations() returns all annotations when any annotation
// is updated, not just the changed one.
#[test]
fn watch_annotations_returns_all_annotations() {
    let annotations = AnnotationsManager::new();
    let controller = annotations.connect();

    // Set multiple annotations.
    annotations.update_annotations(
        vec![
            make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1),
            make_annotation(ANNOTATION_NAME_2, ANNOTATION_VALUE_2),
        ],
        vec![],
    );

    // Dispatch an initial watch, that will return immediately.
    let received = Rc::new(Cell::new(false));
    controller.watch_annotations(recording_watch(2, &received));
    assert!(received.get());

    // Update a single annotation, then call WatchAnnotations() again to verify
    // that all annotations including unchanged ones are returned.
    annotations.update_annotations(
        vec![make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_2)],
        vec![],
    );
    received.set(false);
    controller.watch_annotations(recording_watch(2, &received));
    assert!(received.get());
}

// Verifies insertion of a new annotation via UpdateAnnotations().
#[test]
fn update_annotations_sets_annotations() {
    let annotations = AnnotationsManager::new();

    let all_annotations = annotations.get_annotations();
    assert_eq!(all_annotations.len(), 0);

    annotations.update_annotations(
        vec![make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1)],
        vec![],
    );

    let all_annotations = annotations.get_annotations();
    assert_eq!(all_annotations.len(), 1);
    assert_eq!(all_annotations[0].key.value, ANNOTATION_NAME_1);
    assert_eq!(text_of(&all_annotations[0]), ANNOTATION_VALUE_1);
}

// Verifies update of existing annotation via UpdateAnnotations().
#[test]
fn update_annotations_updates_annotations() {
    let annotations = AnnotationsManager::new();

    annotations.update_annotations(
        vec![make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1)],
        vec![],
    );
    annotations.update_annotations(
        vec![make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_2)],
        vec![],
    );

    let all_annotations = annotations.get_annotations();
    assert_eq!(all_annotations.len(), 1);
    assert_eq!(all_annotations[0].key.value, ANNOTATION_NAME_1);
    assert_eq!(text_of(&all_annotations[0]), ANNOTATION_VALUE_2);
}

// Verifies that multiple annotations can be updated or insert in a single call.
#[test]
fn update_annotations_multiple_annotations() {
    let annotations = AnnotationsManager::new();

    annotations.update_annotations(
        vec![
            make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1),
            make_annotation(ANNOTATION_NAME_2, ANNOTATION_VALUE_2),
        ],
        vec![],
    );

    let all_annotations = annotations.get_annotations();
    assert_eq!(all_annotations.len(), 2);
    assert_eq!(all_annotations[0].key.value, ANNOTATION_NAME_1);
    assert_eq!(text_of(&all_annotations[0]), ANNOTATION_VALUE_1);
    assert_eq!(all_annotations[1].key.value, ANNOTATION_NAME_2);
    assert_eq!(text_of(&all_annotations[1]), ANNOTATION_VALUE_2);
}

// Verifies that the controller fails the operation if duplicate annotations
// appear in the same bulk-UpdateAnnotations operation.
#[test]
fn update_annotations_multiple_annotations_with_duplicate() {
    let annotations = AnnotationsManager::new();

    assert!(!annotations.update_annotations(
        vec![
            make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1),
            make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_2),
        ],
        vec![],
    ));
}

// The controller reports INVALID_ARGS to the client for the same input.
#[test]
fn controller_update_reports_invalid_args_for_duplicates() {
    let annotations = AnnotationsManager::new();
    let controller = annotations.connect();
    let result = Rc::new(RefCell::new(None));
    let out = Rc::clone(&result);
    controller.update_annotations(
        vec![
            make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_1),
            make_annotation(ANNOTATION_NAME_1, ANNOTATION_VALUE_2),
        ],
        vec![],
        Box::new(move |outcome| *out.borrow_mut() = Some(outcome)),
    );
    assert_eq!(
        *result.borrow(),
        Some(Err(UpdateAnnotationsError::InvalidArgs))
    );
    // The entries are stored before the duplicate is found, as in the C++: the
    // second entry with the same key has already replaced the first.
    let stored = annotations.get_annotations();
    assert_eq!(stored.len(), 1);
    assert_eq!(text_of(&stored[0]), ANNOTATION_VALUE_2);
}
