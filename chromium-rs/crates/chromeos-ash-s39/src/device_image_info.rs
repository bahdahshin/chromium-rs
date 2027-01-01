// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/public/cpp/device_image_info.h`
//! and `.cc`: the image paths of a Bluetooth device.

use chromium_base::value::{Dict, Value};

const DEFAULT_IMAGE_KEY: &str = "Default";
const LEFT_BUD_IMAGE_KEY: &str = "LeftBud";
const RIGHT_BUD_IMAGE_KEY: &str = "RightBud";
const CASE_IMAGE_KEY: &str = "Case";

/// `bluetooth_config::DeviceImageInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceImageInfo {
    default_image: String,
    left_bud_image: String,
    right_bud_image: String,
    case_image: String,
}

/// `base::DictValue::FindString`: the value of `key`, when it is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

impl DeviceImageInfo {
    /// Returns `None` if the dictionary does not have the four required string
    /// properties. Takes a dictionary created by [`Self::to_dictionary_value`].
    pub fn from_dictionary_value(value: &Dict) -> Option<Self> {
        let default_image = find_string(value, DEFAULT_IMAGE_KEY)?;
        let left_bud_image = find_string(value, LEFT_BUD_IMAGE_KEY)?;
        let right_bud_image = find_string(value, RIGHT_BUD_IMAGE_KEY)?;
        let case_image = find_string(value, CASE_IMAGE_KEY)?;
        Some(Self::new(
            default_image,
            left_bud_image,
            right_bud_image,
            case_image,
        ))
    }

    /// `DeviceImageInfo(default_image, left_bud_image, right_bud_image,
    /// case_image)`.
    pub fn new(
        default_image: &str,
        left_bud_image: &str,
        right_bud_image: &str,
        case_image: &str,
    ) -> Self {
        Self {
            default_image: default_image.to_owned(),
            left_bud_image: left_bud_image.to_owned(),
            right_bud_image: right_bud_image.to_owned(),
            case_image: case_image.to_owned(),
        }
    }

    /// Returns the dictionary with the four image paths.
    pub fn to_dictionary_value(&self) -> Dict {
        let mut dictionary = Dict::new();
        dictionary.insert(
            DEFAULT_IMAGE_KEY.to_owned(),
            self.default_image.as_str().into(),
        );
        dictionary.insert(
            LEFT_BUD_IMAGE_KEY.to_owned(),
            self.left_bud_image.as_str().into(),
        );
        dictionary.insert(
            RIGHT_BUD_IMAGE_KEY.to_owned(),
            self.right_bud_image.as_str().into(),
        );
        dictionary.insert(CASE_IMAGE_KEY.to_owned(), self.case_image.as_str().into());
        dictionary
    }

    pub fn default_image(&self) -> &str {
        &self.default_image
    }

    pub fn left_bud_image(&self) -> &str {
        &self.left_bud_image
    }

    pub fn right_bud_image(&self) -> &str {
        &self.right_bud_image
    }

    pub fn case_image(&self) -> &str {
        &self.case_image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_DEFAULT_IMAGE: &str = "default";
    const TEST_LEFT_BUD_IMAGE: &str = "left_bud";
    const TEST_RIGHT_BUD_IMAGE: &str = "right_bud";
    const TEST_CASE_IMAGE: &str = "case_image";

    #[test]
    fn to_and_from_dictionary_value_valid() {
        let image_info = DeviceImageInfo::new(
            TEST_DEFAULT_IMAGE,
            TEST_LEFT_BUD_IMAGE,
            TEST_RIGHT_BUD_IMAGE,
            TEST_CASE_IMAGE,
        );

        let image_info_dict = image_info.to_dictionary_value();
        let image_info_copy = DeviceImageInfo::from_dictionary_value(&image_info_dict);
        let Some(image_info_copy) = image_info_copy else {
            panic!("the dictionary of a valid image info must convert back");
        };

        assert_eq!(TEST_DEFAULT_IMAGE, image_info_copy.default_image());
        assert_eq!(TEST_LEFT_BUD_IMAGE, image_info_copy.left_bud_image());
        assert_eq!(TEST_RIGHT_BUD_IMAGE, image_info_copy.right_bud_image());
        assert_eq!(TEST_CASE_IMAGE, image_info_copy.case_image());
    }

    #[test]
    fn to_and_from_dictionary_value_valid_default_constructor() {
        // The default construction of DeviceImageInfo works with the to and
        // from dictionary methods.
        let image_info = DeviceImageInfo::default();

        let image_info_dict = image_info.to_dictionary_value();
        let image_info_copy = DeviceImageInfo::from_dictionary_value(&image_info_dict);
        let Some(image_info_copy) = image_info_copy else {
            panic!("the dictionary of a default image info must convert back");
        };

        assert!(image_info_copy.default_image().is_empty());
        assert!(image_info_copy.left_bud_image().is_empty());
        assert!(image_info_copy.right_bud_image().is_empty());
        assert!(image_info_copy.case_image().is_empty());
    }

    #[test]
    fn from_dictionary_value_invalid() {
        // A dictionary with missing fields is rejected.
        let invalid_dict = Dict::new();
        assert!(DeviceImageInfo::from_dictionary_value(&invalid_dict).is_none());
    }

    #[test]
    fn from_dictionary_value_rejects_a_field_that_is_not_a_string() {
        let mut dict = DeviceImageInfo::new("a", "b", "c", "d").to_dictionary_value();
        dict.insert(CASE_IMAGE_KEY.to_owned(), Value::Int(1));
        assert!(DeviceImageInfo::from_dictionary_value(&dict).is_none());
    }
}
