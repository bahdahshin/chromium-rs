// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_serializers_unittest.cc`.

use crate::media_serializers::{media_serialize, MediaSerialize};
use chromium_base::value::Value;
use media_base_s4::picture_in_picture_events_info::{AutoPipInfo, AutoPipReason};

/// The C++ `ToString(const base::Value&)`: a string is its text, and anything
/// else is its JSON.
fn to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_json(),
    }
}

#[test]
fn base_types() {
    let a: i32 = 1;
    let b: i64 = 2;
    let c = false;
    let d: f64 = 100.0;
    let e: f32 = 4523.0;
    let f = String::from("foo");
    let g = "bar";
    assert_eq!(to_string(&media_serialize(&a)), "1");
    assert_eq!(to_string(&media_serialize(&b)), "0x2");
    assert_eq!(to_string(&media_serialize(&c)), "false");
    assert_eq!(to_string(&media_serialize(&d)), "100.0");
    assert_eq!(to_string(&media_serialize(&e)), "4523.0");
    assert_eq!(to_string(&media_serialize(&f)), "foo");
    assert_eq!(to_string(&media_serialize(&g)), "bar");
    assert_eq!(to_string(&media_serialize("raw string")), "raw string");
}

#[test]
fn optional() {
    let mut foo: Option<i32> = None;
    assert_eq!(to_string(&media_serialize(&foo)), "unset");
    foo = Some(1);
    assert_eq!(to_string(&media_serialize(&foo)), "1");
}

#[test]
fn vector() {
    let foo: Vec<i32> = vec![1, 2, 3, 6, 78, 8];
    assert_eq!(to_string(&media_serialize(&foo)), "[1,2,3,6,78,8]");
    let bar: Vec<String> = vec!["1".to_owned(), "3".to_owned()];
    assert_eq!(to_string(&media_serialize(&bar)), "[\"1\",\"3\"]");
}

#[test]
fn auto_pip_info() {
    let base_info = AutoPipInfo {
        auto_pip_reason: AutoPipReason::MediaPlayback,
        has_audio_focus: false,
        is_playing: false,
        was_recently_audible: false,
        has_safe_url: false,
        meets_media_engagement_conditions: false,
        blocked_due_to_content_setting: false,
    };

    // The full serialized string for the basic case.
    assert_eq!(
        to_string(&base_info.media_serialize()),
        concat!(
            r#"{"blocked_due_to_content_setting":false,"has_audio_focus":false,"#,
            r#""has_safe_url":false,"is_playing":false,"#,
            r#""meets_media_engagement_conditions":false,"reason":"MediaPlayback","#,
            r#""was_recently_audible":false}"#
        )
    );

    // Each flag, when set alone, shows up as `true`, and no other flag does.
    type Setter = fn(&mut AutoPipInfo);
    let cases: [(Setter, &str); 6] = [
        (
            |info| info.has_audio_focus = true,
            r#""has_audio_focus":true"#,
        ),
        (|info| info.is_playing = true, r#""is_playing":true"#),
        (
            |info| info.was_recently_audible = true,
            r#""was_recently_audible":true"#,
        ),
        (|info| info.has_safe_url = true, r#""has_safe_url":true"#),
        (
            |info| info.meets_media_engagement_conditions = true,
            r#""meets_media_engagement_conditions":true"#,
        ),
        (
            |info| info.blocked_due_to_content_setting = true,
            r#""blocked_due_to_content_setting":true"#,
        ),
    ];
    for (set, expected_json) in cases {
        let mut modified = base_info;
        set(&mut modified);
        let serialized = to_string(&modified.media_serialize());
        assert!(
            serialized.contains(expected_json),
            "Could not find: {expected_json}"
        );
        assert_eq!(
            serialized.matches("true").count(),
            1,
            "More than one flag is set to true."
        );
    }
}
