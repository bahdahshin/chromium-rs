// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/ranker_model_unittest.cc`.

use chromium_base::time::{Time, TimeDelta};

use crate::ranker_model::RankerModel;
use crate::translate_ranker_proto::{
    RankerModelMetadata, TranslateRankerModel,
    TranslateRankerModel_TranslateLogisticRegressionModel,
};

const MODEL_URL: &str = "https://some.url.net/model";

fn in_seconds(t: Time) -> i64 {
    (t - Time::default()).in_secs()
}

fn new_model(model_url: &str, last_modified: Time, cache_duration: TimeDelta) -> Box<RankerModel> {
    let mut model = Box::new(RankerModel::new());
    let mut metadata = RankerModelMetadata::default();
    if !model_url.is_empty() {
        metadata.source = Some(model_url.to_string());
    }
    if !last_modified.is_null() {
        metadata.last_modified_sec = Some(in_seconds(last_modified));
    }
    if cache_duration.in_micros() != 0 {
        metadata.cache_duration_sec = Some(cache_duration.in_secs());
    }
    model.mutable_proto().metadata = Some(metadata);

    let logit = TranslateRankerModel_TranslateLogisticRegressionModel {
        bias: Some(0.1),
        accept_ratio_weight: Some(0.2),
        decline_ratio_weight: Some(0.3),
        ignore_ratio_weight: Some(0.4),
        ..Default::default()
    };
    model.mutable_proto().translate = Some(TranslateRankerModel {
        version: Some(1),
        translate_logistic_regression_model: Some(logit),
        ..Default::default()
    });
    model
}

#[test]
fn serialization() {
    let last_modified = crate::wall_clock_now();
    let cache_duration = TimeDelta::from_days(3);
    let original_model = new_model(MODEL_URL, last_modified, cache_duration);
    let original_model_str = original_model.serialize_as_string();
    let serialized_model =
        RankerModel::from_string(&original_model_str).expect("a serialized model parses");
    let serialized_model_str = serialized_model.serialize_as_string();

    assert_eq!(serialized_model_str, original_model_str);
    assert_eq!(serialized_model.get_source_url(), MODEL_URL);
    assert_eq!(
        serialized_model
            .proto()
            .metadata
            .as_ref()
            .map(|m| m.last_modified_sec()),
        Some(in_seconds(last_modified))
    );
    assert_eq!(
        serialized_model
            .proto()
            .metadata
            .as_ref()
            .map(|m| m.cache_duration_sec()),
        Some(cache_duration.in_secs())
    );
}

#[test]
fn is_expired() {
    let today = crate::wall_clock_now();
    let days_15 = TimeDelta::from_days(15);
    let days_30 = TimeDelta::from_days(30);
    let days_60 = TimeDelta::from_days(60);

    assert!(!new_model(MODEL_URL, today, days_30).is_expired());
    assert!(!new_model(MODEL_URL, today - days_15, days_30).is_expired());
    assert!(new_model(MODEL_URL, today - days_60, days_30).is_expired());
}
