// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pdf_ink_dict_conversions`, the port of
//! `pdf/pdf_ink_dict_conversions_unittest.cc`.

use chromium_base::value::{Dict, Value};
use pdf_s1::pdf_ink_text::TextStyles;
use third_party_api::skia::{color_set_argb, color_set_rgb, COLOR_BLACK, COLOR_WHITE};
use ui_gfx_s2::geometry::rect_f::RectF;

use crate::pdf_ink_dict_conversions::{
    get_color_from_dict, get_rect_from_dict, get_styles_from_dict, rect_to_dict, sk_color_to_dict,
    styles_to_dict,
};

/// `base::test::ParseJsonDict`, and the expected dictionary of `base::test::IsJson`.
fn parse_json_dict(text: &str) -> Dict {
    match Value::from_json(text) {
        Some(Value::Dict(dict)) => dict,
        other => panic!("not a JSON dictionary: {other:?}"),
    }
}

#[test]
fn get_color_from_dict_test() {
    assert_eq!(
        COLOR_BLACK,
        get_color_from_dict(&parse_json_dict(r#"{"color": {"r": 0, "g": 0, "b": 0}}"#))
    );
    assert_eq!(
        COLOR_WHITE,
        get_color_from_dict(&parse_json_dict(
            r#"{"color": {"r": 255, "g": 255, "b": 255}}"#
        ))
    );
    assert_eq!(
        color_set_rgb(18, 164, 175),
        get_color_from_dict(&parse_json_dict(
            r#"{"color": {"r": 18, "g": 164, "b": 175}}"#
        ))
    );
}

#[test]
fn sk_color_to_dict_test() {
    assert_eq!(
        parse_json_dict(r#"{"r": 0, "g": 0, "b": 0}"#),
        sk_color_to_dict(COLOR_BLACK)
    );
    assert_eq!(
        parse_json_dict(r#"{"r": 255, "g": 255, "b": 255}"#),
        sk_color_to_dict(COLOR_WHITE)
    );
    assert_eq!(
        parse_json_dict(r#"{"r": 18, "g": 164, "b": 175}"#),
        sk_color_to_dict(color_set_rgb(18, 164, 175))
    );
    assert_eq!(
        parse_json_dict(r#"{"r": 10, "g": 20, "b": 30}"#),
        sk_color_to_dict(color_set_argb(128, 10, 20, 30))
    );
}

#[test]
fn get_rect_from_dict_test() {
    assert_eq!(
        RectF::from_xywh(10.0, 20.0, 100.0, 50.0),
        get_rect_from_dict(&parse_json_dict(
            r#"{
              "locationX": 10.0,
              "locationY": 20.0,
              "width": 100.0,
              "height": 50.0
            }"#
        ))
    );
}

#[test]
fn rect_to_dict_test() {
    assert_eq!(
        parse_json_dict(
            r#"{
                "locationX": 10.0,
                "locationY": 20.0,
                "width": 100.0,
                "height": 50.0
              }"#
        ),
        rect_to_dict(&RectF::from_xywh(10.0, 20.0, 100.0, 50.0))
    );
}

#[test]
fn get_styles_from_dict_test() {
    assert_eq!(
        TextStyles {
            is_bold: true,
            is_italic: false,
            is_strikethrough: true,
            is_underline: false,
        },
        get_styles_from_dict(&parse_json_dict(
            r#"{
              "bold": true,
              "italic": false,
              "strikethrough": true,
              "underline": false
            }"#
        ))
    );
    assert_eq!(
        TextStyles {
            is_bold: false,
            is_italic: true,
            is_strikethrough: false,
            is_underline: true,
        },
        get_styles_from_dict(&parse_json_dict(
            r#"{
              "bold": false,
              "italic": true,
              "strikethrough": false,
              "underline": true
            }"#
        ))
    );
}

#[test]
fn styles_to_dict_test() {
    assert_eq!(
        parse_json_dict(
            r#"{
                "bold": true,
                "italic": false,
                "strikethrough": true,
                "underline": false
              }"#
        ),
        styles_to_dict(&TextStyles {
            is_bold: true,
            is_italic: false,
            is_strikethrough: true,
            is_underline: false,
        })
    );
    assert_eq!(
        parse_json_dict(
            r#"{
                "bold": false,
                "italic": true,
                "strikethrough": false,
                "underline": true
              }"#
        ),
        styles_to_dict(&TextStyles {
            is_bold: false,
            is_italic: true,
            is_strikethrough: false,
            is_underline: true,
        })
    );
}
