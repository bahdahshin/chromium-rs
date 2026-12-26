// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/config_parser.{h,cc}`.

use std::collections::BTreeSet;

use chromium_base::strings::string_to_int;
use chromium_base::time::TimeDelta;
use chromium_base::value::{JsonOptions, Value};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::public::config::{Config, SegmentMetadata};

const SEGMENTATION_KEY: &str = "segmentation_key";
const SEGMENTATION_UMA_NAME: &str = "segmentation_uma_name";
const SEGMENT_IDS: &str = "segments";
const SEGMENT_UMA_NAME: &str = "segment_uma_name";
const SEGMENT_SELECTION_TTL: &str = "segment_selection_ttl_days";
const UNKNOWN_SEGMENT_SELECTION_TTL: &str = "unknown_segment_selection_ttl_days";

/// `ParseConfigFromString`: parses the segmentation config from a JSON string,
/// which may have comments and trailing commas. Returns `None` when the text is
/// not valid, or a field is missing or has the wrong type.
///
/// The C++ `CHECK` of `GetDict()` on a segment value is returned as `None`.
pub fn parse_config_from_string(config_str: &str) -> Option<Box<Config>> {
    let value = Value::from_json_with(config_str, JsonOptions::CHROMIUM_EXTENSIONS)?;
    let config_dict = value.as_dict()?;

    let key = config_dict.get(SEGMENTATION_KEY).and_then(Value::as_str);
    let uma_name = config_dict
        .get(SEGMENTATION_UMA_NAME)
        .and_then(Value::as_str);
    let segments = config_dict.get(SEGMENT_IDS).and_then(Value::as_dict);
    let selection_ttl_days = config_dict
        .get(SEGMENT_SELECTION_TTL)
        .and_then(Value::as_int);
    let unknown_selection_ttl_days = config_dict
        .get(UNKNOWN_SEGMENT_SELECTION_TTL)
        .and_then(Value::as_int);

    let (key, uma_name, segments, selection_ttl_days) =
        (key?, uma_name?, segments?, selection_ttl_days?);

    let mut config = Box::new(Config::default());
    config.segmentation_key = key.to_owned();
    config.segmentation_uma_name = uma_name.to_owned();
    config.segment_selection_ttl = TimeDelta::from_days(i64::from(selection_ttl_days));
    if let Some(days) = unknown_selection_ttl_days {
        config.unknown_selection_ttl = TimeDelta::from_days(i64::from(days));
    }

    for (segment_text, segment_value) in segments {
        let segment = string_to_int::<i32>(segment_text)?;
        let segment_dict = segment_value.as_dict()?;
        let segment_uma_name = segment_dict.get(SEGMENT_UMA_NAME).and_then(Value::as_str)?;
        // As with `std::map::insert`, an existing segment is kept.
        config
            .segments
            .entry(SegmentId(segment))
            .or_insert_with(|| Box::new(SegmentMetadata::new(segment_uma_name)));
    }
    Some(config)
}

/// `GetAllSegmentIdsFromConfigs`: the union of the segment IDs of all configs.
pub fn get_all_segment_ids_from_configs(configs: &[Box<Config>]) -> BTreeSet<SegmentId> {
    let mut all_segment_ids = BTreeSet::new();
    for config in configs {
        for segment_id in config.segments.keys() {
            all_segment_ids.insert(*segment_id);
        }
    }
    all_segment_ids
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chromium_base::time::TimeDelta;

    use super::*;

    #[test]
    fn parse_invalid_config() {
        let invalid_json = r#"{"segmentation_key":"test_key, "uma_name":}"#;
        assert!(parse_config_from_string(invalid_json).is_none());

        let missing_fields = r#"{"segmentation_key":"test_key"}"#;
        assert!(parse_config_from_string(missing_fields).is_none());
    }

    #[test]
    fn parse_valid_config() {
        let valid_config1 = r#"{
            "segmentation_key": "test_key",
            "segmentation_uma_name": "TestKey",
            "segments": {
              "16" : {"segment_uma_name" : "LowEngagement"},
              "5" : {"segment_uma_name" : "HighEngagement"},
              "6" : {"segment_uma_name" : "MediumEngagement"}
            },
            "segment_selection_ttl_days": 10
        }"#;
        let config1 = parse_config_from_string(valid_config1).expect("valid config");
        assert_eq!(config1.segmentation_key, "test_key");
        assert_eq!(config1.segmentation_uma_name, "TestKey");
        let mut expected1 = BTreeMap::new();
        expected1.insert(
            SegmentId(16),
            Box::new(SegmentMetadata::new("LowEngagement")),
        );
        expected1.insert(
            SegmentId(5),
            Box::new(SegmentMetadata::new("HighEngagement")),
        );
        expected1.insert(
            SegmentId(6),
            Box::new(SegmentMetadata::new("MediumEngagement")),
        );
        assert_eq!(config1.segments, expected1);
        assert_eq!(config1.segment_selection_ttl, TimeDelta::from_days(10));
        assert_eq!(config1.unknown_selection_ttl, TimeDelta::from_days(0));

        let valid_config2 = r#"{
            "segmentation_key": "test_key",
            "segmentation_uma_name": "TestKey",
            "segments": {
              "5" : {"segment_uma_name" : "FeedUser"}
            },
            "segment_selection_ttl_days": 10,
            "unknown_segment_selection_ttl_days": 14
        }"#;
        let config2 = parse_config_from_string(valid_config2).expect("valid config");
        assert_eq!(config2.segmentation_key, "test_key");
        assert_eq!(config2.segmentation_uma_name, "TestKey");
        let mut expected2 = BTreeMap::new();
        expected2.insert(SegmentId(5), Box::new(SegmentMetadata::new("FeedUser")));
        assert_eq!(config2.segments, expected2);
        assert_eq!(config2.segment_selection_ttl, TimeDelta::from_days(10));
        assert_eq!(config2.unknown_selection_ttl, TimeDelta::from_days(14));
    }
}
