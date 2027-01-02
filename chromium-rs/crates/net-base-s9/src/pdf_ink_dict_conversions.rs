// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_ink_dict_conversions.h` and `pdf/pdf_ink_dict_conversions.cc`.
//!
//! Converts the colours, rectangles and text styles of the ink annotations
//! between their C++ types and the dictionaries that the PDF viewer and its
//! extension exchange.
//!
//! The C++ `.value()` and `*FindDict()` calls of the getters CHECK that the key
//! is present and has the right type, so a missing key is a panic here. The
//! getters document that in `# Panics`.

use chromium_base::value::{Dict, Value};
use pdf_s1::pdf_ink_text::TextStyles;
use third_party_api::skia::{color_get_b, color_get_g, color_get_r, color_set_rgb, Color};
use ui_gfx_s2::geometry::rect_f::RectF;

/// The dictionary under `key`.
///
/// # Panics
///
/// If `key` is missing or is not a dictionary.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> &'a Dict {
    match dict.get(key).and_then(Value::as_dict) {
        Some(found) => found,
        None => panic!("the key {key} is missing or is not a dictionary"),
    }
}

/// The integer under `key`.
///
/// # Panics
///
/// If `key` is missing or is not an integer.
fn find_int(dict: &Dict, key: &str) -> i32 {
    match dict.get(key).and_then(Value::as_int) {
        Some(found) => found,
        None => panic!("the key {key} is missing or is not an integer"),
    }
}

/// The number under `key`. A whole number is accepted too.
///
/// # Panics
///
/// If `key` is missing or is not a number.
fn find_double(dict: &Dict, key: &str) -> f64 {
    match dict.get(key).and_then(Value::as_double) {
        Some(found) => found,
        None => panic!("the key {key} is missing or is not a number"),
    }
}

/// The boolean under `key`.
///
/// # Panics
///
/// If `key` is missing or is not a boolean.
fn find_bool(dict: &Dict, key: &str) -> bool {
    match dict.get(key).and_then(Value::as_bool) {
        Some(found) => found,
        None => panic!("the key {key} is missing or is not a boolean"),
    }
}

/// `CheckColorIsWithinRange`.
///
/// # Panics
///
/// If the component is not in `0..=255`.
fn check_color_is_within_range(color: i32) {
    assert!(
        (0..=255).contains(&color),
        "a colour component must be in 0..=255"
    );
}

/// `GetColorFromDict`: the colour of the `color` dictionary of `dict`.
///
/// # Panics
///
/// If a component is missing, is not an integer, or is not in `0..=255`.
pub fn get_color_from_dict(dict: &Dict) -> Color {
    let color = find_dict(dict, "color");
    let color_r = find_int(color, "r");
    let color_g = find_int(color, "g");
    let color_b = find_int(color, "b");
    check_color_is_within_range(color_r);
    check_color_is_within_range(color_g);
    check_color_is_within_range(color_b);
    // The components are in range, so the conversions are exact.
    color_set_rgb(color_r as u8, color_g as u8, color_b as u8)
}

/// `SkColorToDict`: the dictionary with the `r`, `g` and `b` components of `color`.
/// The alpha component is not written.
pub fn sk_color_to_dict(color: Color) -> Dict {
    let mut dict = Dict::new();
    dict.insert("r".to_string(), Value::Int(i32::from(color_get_r(color))));
    dict.insert("g".to_string(), Value::Int(i32::from(color_get_g(color))));
    dict.insert("b".to_string(), Value::Int(i32::from(color_get_b(color))));
    dict
}

/// `GetRectFromDict`: the rectangle with the `locationX`, `locationY`, `width`
/// and `height` of `rect_dict`.
///
/// # Panics
///
/// If a key is missing or is not a number.
pub fn get_rect_from_dict(rect_dict: &Dict) -> RectF {
    RectF::from_xywh(
        find_double(rect_dict, "locationX") as f32,
        find_double(rect_dict, "locationY") as f32,
        find_double(rect_dict, "width") as f32,
        find_double(rect_dict, "height") as f32,
    )
}

/// `RectToDict`: the dictionary with the `height`, `locationX`, `locationY` and
/// `width` of `rect`.
pub fn rect_to_dict(rect: &RectF) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "height".to_string(),
        Value::Double(f64::from(rect.height())),
    );
    dict.insert("locationX".to_string(), Value::Double(f64::from(rect.x())));
    dict.insert("locationY".to_string(), Value::Double(f64::from(rect.y())));
    dict.insert("width".to_string(), Value::Double(f64::from(rect.width())));
    dict
}

/// `GetStylesFromDict`: the text styles of `styles_dict`.
///
/// # Panics
///
/// If a style is missing or is not a boolean.
pub fn get_styles_from_dict(styles_dict: &Dict) -> TextStyles {
    TextStyles {
        is_bold: find_bool(styles_dict, "bold"),
        is_italic: find_bool(styles_dict, "italic"),
        is_strikethrough: find_bool(styles_dict, "strikethrough"),
        is_underline: find_bool(styles_dict, "underline"),
    }
}

/// `StylesToDict`: the dictionary with the `bold`, `italic`, `strikethrough` and
/// `underline` styles.
pub fn styles_to_dict(styles: &TextStyles) -> Dict {
    let mut dict = Dict::new();
    dict.insert("bold".to_string(), Value::Bool(styles.is_bold));
    dict.insert("italic".to_string(), Value::Bool(styles.is_italic));
    dict.insert(
        "strikethrough".to_string(),
        Value::Bool(styles.is_strikethrough),
    );
    dict.insert("underline".to_string(), Value::Bool(styles.is_underline));
    dict
}
