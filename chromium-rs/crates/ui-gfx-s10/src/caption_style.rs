// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/native_theme/caption_style.h` and `.cc`: the style of captions, given
//! as the JSON of a style spec.
//!
//! The C++ `FromSystemSettings` is defined only for Windows and macOS. The
//! Linux and ChromeOS version of it returns no value, which is what
//! [`CaptionStyle::from_system_settings`] does.

use chromium_base::value::{JsonOptions, Value};

/// `ui::CaptionStyle`: each field is the CSS value of one property, and is
/// empty when the spec does not set it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptionStyle {
    /// `text-color`.
    pub text_color: String,
    /// `background-color`.
    pub background_color: String,
    /// `text_size`.
    pub text_size: String,
    /// `text_shadow`.
    pub text_shadow: String,
    /// `font_family`.
    pub font_family: String,
    /// `font_variant`.
    pub font_variant: String,
    /// `window_color`.
    pub window_color: String,
    /// `window_radius`.
    pub window_radius: String,
}

impl CaptionStyle {
    /// `CaptionStyle::FromSpec`: parses the spec as JSON with the Chromium
    /// extensions (comments and trailing commas). The spec must be a JSON
    /// object. `text-color` and `background-color` are read when they are
    /// strings, and the other fields stay empty.
    pub fn from_spec(spec: &str) -> Option<CaptionStyle> {
        let dict_value = Value::from_json_with(spec, JsonOptions::CHROMIUM_EXTENSIONS)?;
        let dict = dict_value.as_dict()?;
        let mut style = CaptionStyle::default();
        if let Some(value) = dict.get("text-color").and_then(Value::as_str) {
            style.text_color = value.to_string();
        }
        if let Some(value) = dict.get("background-color").and_then(Value::as_str) {
            style.background_color = value.to_string();
        }
        Some(style)
    }

    /// `CaptionStyle::FromSystemSettings` for Linux and ChromeOS: there are no
    /// system caption settings, so there is no style.
    pub fn from_system_settings() -> Option<CaptionStyle> {
        None
    }
}
