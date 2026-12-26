// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/database_client.{h,cc}`.

use std::collections::BTreeMap;

use chromium_base::time::Time;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use components_segmentation_platform_s1::internal::database::ukm_types::{
    UkmEventHash, UkmMetricHash,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::model_provider::Request;

/// `DatabaseClient::ResultStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultStatus {
    Success,
    Error,
}

/// `DatabaseClient::FeaturesCallback`: called with the status and the request.
pub type FeaturesCallback = Box<dyn FnOnce(ResultStatus, &Request)>;

/// `DatabaseClient::StructuredEvent`: a custom event to add to the database.
#[derive(Debug, Default)]
pub struct StructuredEvent {
    /// The ID of the event. Use the hash of the registered event name.
    pub event_id: UkmEventHash,
    /// The metric hash to value of the event. Each event has at most one
    /// record of each metric.
    pub metric_hash_to_value: BTreeMap<UkmMetricHash, i64>,
}

impl StructuredEvent {
    /// `StructuredEvent(std::string_view event_name, const std::map<...> values)`.
    /// The names are hashed with `hasher`, as `base::HashMetricName` does.
    /// When two names hash to the same metric, the later name in order wins,
    /// as the `operator[]` assignment of C++ does.
    pub fn new(
        hasher: &dyn MetricNameHasher,
        event_name: &str,
        values: &BTreeMap<String, u64>,
    ) -> Self {
        let mut event = Self {
            event_id: UkmEventHash::from_unsafe_value(hasher.hash_metric_name(event_name)),
            metric_hash_to_value: BTreeMap::new(),
        };
        for (name, value) in values {
            event.metric_hash_to_value.insert(
                UkmMetricHash::from_unsafe_value(hasher.hash_metric_name(name)),
                // The C++ conversion of uint64 to int64 wraps.
                *value as i64,
            );
        }
        event
    }
}

/// `DatabaseClient`: the experimental API for storing and reading signals of
/// the segmentation databases.
pub trait DatabaseClient {
    /// Adds the queries of the features of `metadata` to the request, and
    /// calls `callback` with the result. Most queries work on a time range that
    /// ends at `end_time`.
    fn process_features(
        &mut self,
        metadata: &SegmentationModelMetadata,
        end_time: Time,
        callback: FeaturesCallback,
    );

    /// Adds an event to the SQL database. The event is removed after the TTL
    /// that is defined in the registered API clients.
    fn add_event(&mut self, event: &StructuredEvent);
}
