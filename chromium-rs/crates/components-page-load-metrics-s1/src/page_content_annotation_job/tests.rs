// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `page_content_annotation_job`, ported from
//! `page_content_annotation_job_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use components_critical_actions_s1::page_content_annotation_type::AnnotationType;
use components_critical_actions_s1::page_content_annotations_common::BatchAnnotationResult;

use super::PageContentAnnotationJob;

fn inputs(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn iterates_input() {
    let mut job = PageContentAnnotationJob::new(
        None,
        &inputs(&["1", "2", "3"]),
        AnnotationType::ContentVisibility,
    );

    let mut input = job.get_next_input();
    assert_eq!(input.as_deref(), Some("1"));

    input = job.get_next_input();
    assert_eq!(input.as_deref(), Some("2"));

    input = job.get_next_input();
    assert_eq!(input.as_deref(), Some("3"));

    assert_eq!(job.get_next_input(), None);
}

#[test]
fn callback() {
    let results: Rc<RefCell<Vec<BatchAnnotationResult>>> = Rc::new(RefCell::new(Vec::new()));
    let out = Rc::clone(&results);
    let mut job = PageContentAnnotationJob::new(
        Some(Box::new(move |received: &[BatchAnnotationResult]| {
            *out.borrow_mut() = received.to_vec();
        })),
        &inputs(&["1", "2", "3"]),
        AnnotationType::ContentVisibility,
    );

    // Drain the inputs before running the callback.
    while job.get_next_input().is_some() {}

    let expected = BatchAnnotationResult::create_content_visibility_result("1", None);

    job.post_new_result(expected.clone(), 0);
    job.on_complete();

    let results = results.borrow();
    assert_eq!(3, results.len());
    assert_eq!(expected, results[0]);
    assert_eq!(
        BatchAnnotationResult::create_empty_annotations_result(""),
        results[1]
    );
    assert_eq!(
        BatchAnnotationResult::create_empty_annotations_result(""),
        results[2]
    );
}

#[test]
#[should_panic]
fn death_on_uncompleted() {
    let mut job = PageContentAnnotationJob::new(
        None,
        &inputs(&["1", "2", "3"]),
        AnnotationType::ContentVisibility,
    );
    assert!(job.get_next_input().is_some());
    // The inputs are not drained, so the DCHECK in `on_complete` fails.
    job.on_complete();
}

#[test]
fn fill_with_null_outputs() {
    let mut job = PageContentAnnotationJob::new(
        Some(Box::new(|_: &[BatchAnnotationResult]| {})),
        &inputs(&["1", "2", "3"]),
        AnnotationType::ContentVisibility,
    );

    assert_eq!(job.count_of_remaining_non_null_inputs(), 3);

    job.fill_with_null_outputs();
    // Should not die with the `!inputs_.empty()` DCHECK.
    job.on_complete();

    assert_eq!(job.count_of_remaining_non_null_inputs(), 0);
}

#[test]
fn had_any_success_after_visibility_scores() {
    let mut job = PageContentAnnotationJob::new(
        None,
        &inputs(&["1", "2"]),
        AnnotationType::ContentVisibility,
    );
    assert!(!job.had_any_success());
    job.post_new_result(
        BatchAnnotationResult::create_content_visibility_result("1", Some(0.5)),
        1,
    );
    assert!(job.had_any_success());
}
