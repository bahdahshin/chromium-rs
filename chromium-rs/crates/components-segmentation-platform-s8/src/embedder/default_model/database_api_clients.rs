// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/database_api_clients.h`
//! and `.cc`.
//!
//! The Rust `MetadataWriter::add_sql_feature` takes a `&'static str` SQL, and
//! the SQL of these helpers is built at run time. The helpers therefore push
//! the `SqlFeature` proto onto the metadata directly, with the fields that
//! `add_sql_feature` fills in.

use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput, CustomInput_FillPolicy, InputFeature, InputFeature_FeatureOneof,
    SegmentationModelMetadata, SignalFilterConfig, SignalFilterConfig_UkmEvent, SqlFeature,
    SqlFeature_BindValue, SqlFeature_BindValue_ParamType,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::LEGACY_NEGATIVE_LABEL;
use components_segmentation_platform_s1::public::model_provider::{
    DefaultModelProvider, ExecutionCallback, ModelConfig, ModelProvider, ModelUpdatedCallback,
    Request,
};

/// `DatabaseApiClients::kDatabaseApiClientsKey`.
pub const DATABASE_API_CLIENTS_KEY: &str = "database_api_clients";
/// `DatabaseApiClients::kDatabaseApiClientsUmaName`.
pub const DATABASE_API_CLIENTS_UMA_NAME: &str = "DatabaseApiClients";

/// `kSegmentId`.
const SEGMENT_ID: SegmentId = SegmentId::DATABASE_API_CLIENTS;
/// `kModelVersion`.
const MODEL_VERSION: i64 = 1;

/// `CustomEvent`: an event or a project name, and its metric names.
struct CustomEvent {
    /// The event or the project name.
    event_name: &'static str,
    /// The metric names of the event.
    metric_names: &'static [&'static str],
}

/// `kTestMetricNames`.
const TEST_METRIC_NAMES: [&str; 3] = ["test1", "test2", "test3"];

/// `kRegisteredCustomEvents`.
const REGISTERED_CUSTOM_EVENTS: [CustomEvent; 3] = [
    CustomEvent {
        event_name: "TestEvents",
        metric_names: &TEST_METRIC_NAMES,
    },
    CustomEvent {
        event_name: "NewTabPage.HistoryClusters.FrequentlySeenCategories",
        metric_names: &[],
    },
    CustomEvent {
        event_name: "NewTabPage.HistoryClusters.FrequentlyEngagedCategories",
        metric_names: &[],
    },
];

/// `AddCustomEvent`: adds a `select 1;` SQL feature that filters the event and
/// its metrics.
fn add_custom_event(
    custom_event: &CustomEvent,
    metadata: &mut SegmentationModelMetadata,
    hasher: &dyn MetricNameHasher,
) {
    let metrics: Vec<u64> = custom_event
        .metric_names
        .iter()
        .map(|name| hasher.hash_metric_name(name))
        .collect();
    let event = SignalFilterConfig_UkmEvent {
        event_hash: Some(hasher.hash_metric_name(custom_event.event_name)),
        metric_hash_filter: metrics,
        ..SignalFilterConfig_UkmEvent::default()
    };
    let sql_feature = SqlFeature {
        sql: Some("select 1;".to_string()),
        signal_filter: Some(SignalFilterConfig {
            ukm_events: vec![event],
            ..SignalFilterConfig::default()
        }),
        ..SqlFeature::default()
    };
    push_sql_feature(metadata, sql_feature);
}

/// Appends `feature` as an input feature of `metadata`.
fn push_sql_feature(metadata: &mut SegmentationModelMetadata, feature: SqlFeature) {
    metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::SqlFeature(feature)),
        ..InputFeature::default()
    });
}

/// The `BindValue` of `AddSumQuery` and `AddSumGroupQuery`: the time range of
/// `days` before the prediction.
fn time_range_bind_value(days: i32) -> SqlFeature_BindValue {
    SqlFeature_BindValue {
        bind_field_index: vec![0, 1],
        param_type: Some(SqlFeature_BindValue_ParamType::TIME),
        value: Some(CustomInput {
            tensor_length: Some(2),
            fill_policy: Some(CustomInput_FillPolicy::TIME_RANGE_BEFORE_PREDICTION),
            additional_args: [("bucket_count".to_string(), days.to_string())]
                .into_iter()
                .collect(),
            ..CustomInput::default()
        }),
        ..SqlFeature_BindValue::default()
    }
}

/// `DatabaseApiClients`: a model that is never executed. It only tracks the
/// metric hashes of the custom events, so it has no inputs to run on.
#[derive(Debug, Default)]
pub struct DatabaseApiClients;

impl DatabaseApiClients {
    /// `DatabaseApiClients::DatabaseApiClients`.
    pub fn new() -> Self {
        DatabaseApiClients
    }

    /// `DatabaseApiClients::GetConfig`.
    pub fn get_config(_features: &FeatureList) -> Option<Box<Config>> {
        let mut config = Config {
            segmentation_key: DATABASE_API_CLIENTS_KEY.to_string(),
            segmentation_uma_name: DATABASE_API_CLIENTS_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(SEGMENT_ID, Some(Box::new(DatabaseApiClients::new())));
        config.auto_execute_and_cache = false;
        Some(Box::new(config))
    }

    /// `DatabaseApiClients::AddSumGroupQuery`: adds a query that sums the
    /// `metric_names` of `event_name` over the past `days`.
    ///
    /// The C++ `DCHECK(!metric_names.empty())` is a `debug_assert`, so debug
    /// builds panic on an empty list. Release builds build the `VALUES` list
    /// with no entries.
    pub fn add_sum_group_query(
        metadata: &mut SegmentationModelMetadata,
        hasher: &dyn MetricNameHasher,
        event_name: &str,
        metric_names: &BTreeSet<String>,
        days: i32,
    ) {
        debug_assert!(!metric_names.is_empty());
        let event_names_sql_criteria = metric_names
            .iter()
            .map(|metric_name| format!("('{:X}')", hasher.hash_metric_name(metric_name)))
            .collect::<Vec<_>>()
            .join(",");
        let query = format!(
            "WITH hashed_metric_names(metric_hash) AS (VALUES{}) \
             SELECT CASE WHEN grouped_metrics.value is null then 0 \
             else grouped_metrics.value end as metric_value \
             FROM hashed_metric_names LEFT JOIN \
             (SELECT metric_hash, SUM(metric_value) as value FROM metrics \
             WHERE event_hash = '{:X}' \
             AND event_timestamp BETWEEN ? AND ? \
             GROUP BY metric_hash) as grouped_metrics \
             ON hashed_metric_names.metric_hash = grouped_metrics.metric_hash",
            event_names_sql_criteria,
            hasher.hash_metric_name(event_name)
        );
        push_sql_feature(
            metadata,
            SqlFeature {
                sql: Some(query),
                bind_values: vec![time_range_bind_value(days)],
                ..SqlFeature::default()
            },
        );
    }

    /// `DatabaseApiClients::AddSumQuery`: adds a query that sums the
    /// `metric_name` over the past `days`.
    pub fn add_sum_query(
        metadata: &mut SegmentationModelMetadata,
        hasher: &dyn MetricNameHasher,
        metric_name: &str,
        days: i32,
    ) {
        let query = format!(
            "SELECT SUM(metric_value) FROM metrics WHERE metric_hash = '{:X}' \
             AND event_timestamp BETWEEN ? AND ?",
            hasher.hash_metric_name(metric_name)
        );
        push_sql_feature(
            metadata,
            SqlFeature {
                sql: Some(query),
                bind_values: vec![time_range_bind_value(days)],
                ..SqlFeature::default()
            },
        );
    }
}

impl ModelProvider for DatabaseApiClients {
    fn segment_id(&self) -> SegmentId {
        SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        components_segmentation_platform_s1::public::model_provider::default_init_and_fetch_model(
            self,
            hasher,
            model_updated_callback,
        );
    }

    /// `DatabaseApiClients::ExecuteModelWithInput`: the C++ code is `NOTREACHED`.
    /// This port reports no result, so the callback runs with `None`.
    fn execute_model_with_input(
        &self,
        _inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        task_runner.post(move || callback(&None));
    }

    fn model_available(&self) -> bool {
        components_segmentation_platform_s1::public::model_provider::default_model_available()
    }
}

impl DefaultModelProvider for DatabaseApiClients {
    /// `DatabaseApiClients::GetModelConfig`: a valid dummy metadata, used to
    /// track the metric hashes.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            // The storage length defaults to 28 days in C++.
            writer.set_default_segmentation_metadata_config(0, 28);
            writer.add_output_config_for_binary_classifier(0.5, "N/A", LEGACY_NEGATIVE_LABEL);
        }
        for custom_event in &REGISTERED_CUSTOM_EVENTS {
            add_custom_event(custom_event, &mut metadata, hasher);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::test_support::expect_init_and_fetch_model;
    use chromium_base::metrics_hashes::hash_metric_name;

    #[test]
    fn verify_signals_tracked() {
        let model = DatabaseApiClients::new();
        let metadata = expect_init_and_fetch_model(&model);
        let Some(InputFeature_FeatureOneof::SqlFeature(sql_feature)) =
            metadata.input_features[0].Feature.as_ref()
        else {
            panic!("the first input is not a SQL feature");
        };
        let signal_filter = sql_feature.signal_filter.as_ref().expect("a signal filter");
        let ukm_event = &signal_filter.ukm_events[0];
        assert_eq!(ukm_event.event_hash, Some(hash_metric_name("TestEvents")));
        assert_eq!(ukm_event.metric_hash_filter.len(), 3);
    }
}
