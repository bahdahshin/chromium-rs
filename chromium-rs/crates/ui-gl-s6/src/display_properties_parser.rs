// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/display/manager/display_properties_parser.h` and `.cc`.
//!
//! Reads the `rounded-corners` entry of the display properties JSON.

use chromium_base::value::{Dict, Value};
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;

/// The key of the radii in a display's entry.
const DISPLAY_RADII_KEY_NAME: &str = "rounded-corners";
const DISPLAY_UPPER_LEFT_RADIUS_KEY_NAME: &str = "top-left";
const DISPLAY_UPPER_RIGHT_RADIUS_KEY_NAME: &str = "top-right";
const DISPLAY_LOWER_LEFT_RADIUS_KEY_NAME: &str = "bottom-left";
const DISPLAY_LOWER_RIGHT_RADIUS_KEY_NAME: &str = "bottom-right";

/// `ParsePanelRadii`: the four radii of one display's dictionary.
///
/// The dictionary must have exactly four entries. Every entry must be a
/// non-negative integer, also those whose key is not a corner name. A key that
/// is not a corner name is ignored, so the corner it would stand for keeps
/// radius zero.
fn parse_panel_radii(json_value: Option<&Value>) -> Option<RoundedCornersF> {
    let radii_value: &Dict = json_value?.as_dict()?;
    if radii_value.len() != 4 {
        return None;
    }

    let mut panel_radii = RoundedCornersF::default();
    for (key, value) in radii_value {
        let radius = match value {
            Value::Int(radius) if *radius >= 0 => *radius,
            _ => return None,
        };
        let radius = radius as f32;
        match key.as_str() {
            DISPLAY_UPPER_LEFT_RADIUS_KEY_NAME => panel_radii.set_upper_left(radius),
            DISPLAY_UPPER_RIGHT_RADIUS_KEY_NAME => panel_radii.set_upper_right(radius),
            DISPLAY_LOWER_LEFT_RADIUS_KEY_NAME => panel_radii.set_lower_left(radius),
            DISPLAY_LOWER_RIGHT_RADIUS_KEY_NAME => panel_radii.set_lower_right(radius),
            _ => {}
        }
    }
    Some(panel_radii)
}

/// `ParseDisplayPanelRadii`: the radii of the panel, from the list of displays
/// in the display properties.
///
/// The list must hold exactly one display, which is the internal panel. The
/// `display_infos.back()` of the C++ is the last entry. A list of one entry
/// gives that entry. An empty list gives `None`. A list of two or more entries
/// gives `None`, and the C++ logs a warning for it, which is not ported.
///
/// C++ takes a pointer that may be null. Here a missing value is `None` before
/// the call, and the caller passes `None` in that case.
pub fn parse_display_panel_radii(json_value: Option<&Value>) -> Option<RoundedCornersF> {
    let display_infos = json_value?.as_list()?;
    if display_infos.len() > 1 {
        return None;
    }
    let display_info = display_infos.last()?.as_dict()?;

    // The C++ logs an error when the radii are invalid. That is not ported.
    parse_panel_radii(display_info.get(DISPLAY_RADII_KEY_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_json(json: &str) -> Option<Value> {
        Value::from_json_with(json, chromium_base::value::JsonOptions::CHROMIUM_EXTENSIONS)
    }

    #[test]
    fn valid_single_display() {
        let result = read_json(
            "[{\"connector-type\": 14, \"rounded-corners\": {\"bottom-left\": 15, \
             \"bottom-right\": 15, \"top-left\": 16, \"top-right\": 16}}]",
        );
        let radii = parse_display_panel_radii(result.as_ref());
        assert!(radii.is_some());
        assert_eq!(
            radii,
            Some(RoundedCornersF::from_corners(16.0, 16.0, 15.0, 15.0))
        );
    }

    #[test]
    fn invalid_multiple_displays() {
        let result = read_json(
            "[{\"connector-type\": 14, \"rounded-corners\": {\"bottom-left\": 15, \
             \"bottom-right\": 15, \"top-left\": 16, \"top-right\": 16}}, \
             {\"connector-type\": 19, \"rounded-corners\": {\"bottom-left\": 15, \
             \"bottom-right\": 15, \"top-left\": 15, \"top-right\": 15}}]",
        );
        assert!(parse_display_panel_radii(result.as_ref()).is_none());
    }

    #[test]
    fn in_valid_radii() {
        let result = read_json(
            "[{\"connector-type\": 5, \"rounded-corners\": {\"bottom-left\": 15, \
             \"bottom-right\": -15, \"top-left\": 16, \"top-right\": 16}}]",
        );
        assert!(parse_display_panel_radii(result.as_ref()).is_none());
    }

    #[test]
    fn in_valid_field_wrong_key() {
        let result = read_json(
            "[{\"connector-type\": 5, \"round-corners\": {\"bottom-left\": 15, \
             \"bottom-right\": -15, \"top-left\": 16, \"top-right\": 16}}]",
        );
        assert!(parse_display_panel_radii(result.as_ref()).is_none());
    }

    #[test]
    fn in_valid_field_missing_value_pair() {
        let result = read_json(
            "[{\"connector-type\": 5, \"rounded-corners\": {\"bottom-left\": 15, \
             \"bottom-right\": -15, \"top-left\": 16}}]",
        );
        assert!(parse_display_panel_radii(result.as_ref()).is_none());
    }
}
