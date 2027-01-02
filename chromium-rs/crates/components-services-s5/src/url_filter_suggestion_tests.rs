// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `url_filter_suggestion`. `Time::Now()` of the C++ tests is replaced
//! by a fixed time, since the crate has no wall clock.

use chromium_base::time::{Time, TimeDelta};
use components_device_event_log_s1::filter_suggestion_candidate::FilterSuggestionCandidateAttribute;
use url_parse_s1::gurl;

use crate::url_filter_suggestion::{FilterAttributeUiLabel, Params, UrlFilterSuggestion};

const TRIGGERING_NAVIGATION_ID: i64 = 123;

/// 2026-03-23 17:00:00 UTC, the time of the C++ `FromUTCString` test.
const TIMESTAMP_SECS: i64 = 1_774_285_200;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn ui_label(key: &str, label: &str, value: &str) -> FilterAttributeUiLabel {
    FilterAttributeUiLabel::new(FilterSuggestionCandidateAttribute::new(
        key.to_owned(),
        u16s(label),
        u16s(value),
    ))
}

fn base_params(timestamp: Time) -> Params {
    Params {
        navigation_url: gurl("https://example.com"),
        source_host: u16s("sub.domain"),
        extraction_timestamp: timestamp,
        attribute_ui_labels: vec![ui_label("key1", "label1", "val1")],
        triggering_navigation_id: TRIGGERING_NAVIGATION_ID,
        triggering_host: "sub.example.com".to_owned(),
        task_type: "task1".to_owned(),
        suggestion_message: Vec::new(),
        short_suggestion_message: Vec::new(),
    }
}

#[test]
fn filter_attribute_ui_label_to_string() {
    let label = ui_label("key", "label", "value");
    assert_eq!(
        label.to_string_repr(),
        "FilterAttributeUiLabel(key=key, label=label, value=value)"
    );
}

#[test]
fn filter_attribute_ui_label_equality() {
    let label1 = ui_label("key", "label", "value");
    let mut label2 = ui_label("key", "label", "value");
    assert_eq!(label1, label2);
    label2.attribute_value = u16s("other");
    assert_ne!(label1, label2);
    label2 = label1.clone();
    label2.key = "other_key".to_owned();
    assert_ne!(label1, label2);
}

#[test]
fn url_filter_suggestion_copy_and_move() {
    let suggestion = UrlFilterSuggestion::new(Params {
        attribute_ui_labels: vec![ui_label("key1", "label1", "val1")],
        ..base_params(Time::from_time_t(TIMESTAMP_SECS))
    });
    let copy = suggestion.clone();
    assert_eq!(copy, suggestion);
    let moved = suggestion;
    assert_eq!(moved, copy);
}

#[test]
fn url_filter_suggestion_equality() {
    let suggestion1 = UrlFilterSuggestion::new(base_params(Time::from_time_t(TIMESTAMP_SECS)));

    let mut suggestion2 = suggestion1.clone();
    assert_eq!(suggestion1, suggestion2);

    suggestion2.source_host = u16s("other_host");
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.triggering_host = "other_host.com".to_owned();
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.navigation_url = gurl("https://other.com");
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.extraction_timestamp = suggestion2.extraction_timestamp + TimeDelta::from_secs(1);
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.attribute_ui_labels.clear();
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.triggering_navigation_id = 456;
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.task_type = "other".to_owned();
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.suggestion_message = u16s("other_msg");
    assert_ne!(suggestion1, suggestion2);

    suggestion2 = suggestion1.clone();
    suggestion2.short_suggestion_message = u16s("other_short_msg");
    assert_ne!(suggestion1, suggestion2);
}

#[test]
fn url_filter_suggestion_to_string() {
    let timestamp = Time::from_time_t(TIMESTAMP_SECS);
    let suggestion = UrlFilterSuggestion::new(base_params(timestamp));
    assert_eq!(
        suggestion.to_string_repr(),
        "UrlFilterSuggestion(navigation_url=https://example.com/, \
         source_host=sub.domain, \
         extraction_timestamp=13418758800000000, \
         attribute_ui_labels=[FilterAttributeUiLabel(key=key1, label=label1, \
         value=val1)], triggering_navigation_id=123, \
         triggering_host=sub.example.com, task_type=task1)"
    );
}

#[test]
fn url_filter_suggestion_to_string_multiple_attributes() {
    let timestamp = Time::from_time_t(TIMESTAMP_SECS);
    let suggestion = UrlFilterSuggestion::new(Params {
        attribute_ui_labels: vec![
            ui_label("key1", "label1", "val1"),
            ui_label("key2", "label2", "val2"),
        ],
        suggestion_message: u16s("Sample"),
        ..base_params(timestamp)
    });
    assert_eq!(
        suggestion.to_string_repr(),
        "UrlFilterSuggestion(navigation_url=https://example.com/, \
         source_host=sub.domain, \
         extraction_timestamp=13418758800000000, \
         attribute_ui_labels=[FilterAttributeUiLabel(key=key1, label=label1, \
         value=val1), FilterAttributeUiLabel(key=key2, label=label2, \
         value=val2)], triggering_navigation_id=123, \
         triggering_host=sub.example.com, task_type=task1, \
         suggestion_message=Sample)"
    );
}

#[test]
fn url_filter_suggestion_to_string_with_suggestion_message() {
    let timestamp = Time::from_time_t(TIMESTAMP_SECS);
    let suggestion = UrlFilterSuggestion::new(Params {
        attribute_ui_labels: Vec::new(),
        suggestion_message: u16s("Hello World"),
        short_suggestion_message: u16s("Hello"),
        ..base_params(timestamp)
    });
    assert_eq!(
        suggestion.to_string_repr(),
        "UrlFilterSuggestion(navigation_url=https://example.com/, \
         source_host=sub.domain, \
         extraction_timestamp=13418758800000000, \
         attribute_ui_labels=[], triggering_navigation_id=123, \
         triggering_host=sub.example.com, task_type=task1, \
         suggestion_message=Hello World, short_suggestion_message=Hello)"
    );
}
