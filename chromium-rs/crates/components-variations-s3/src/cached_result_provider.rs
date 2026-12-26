// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/
//! cached_result_provider.{h,cc}`: the results of the last session, read from
//! the prefs when the provider is created.
//!
//! The C++ keeps the configs and the prefs as members, but reads them only in
//! the constructor, so they are not kept here.

use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    validate_output_config, ValidationResult,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s5::segmentation_platform::internal::database::client_result_prefs::ClientResultPrefs;
use components_segmentation_platform_s6::segmentation_platform::internal::stats::{
    record_segment_selection_failure, SegmentationSelectionFailureReason,
};
use std::collections::BTreeMap;

/// `CachedResultProvider`. Holds the unprocessed result of the last session, by
/// segmentation key.
#[derive(Clone, Debug, Default)]
pub struct CachedResultProvider {
    /// Map to store unprocessed result from last session for all clients.
    client_result_from_last_session_map: BTreeMap<String, PredictionResult>,
}

impl CachedResultProvider {
    /// `CachedResultProvider(ClientResultPrefs*, configs)`. Reads the result of
    /// each config from the prefs. A valid result is kept; an invalid one
    /// removes any result for the key. The statistics record each outcome.
    pub fn new(result_prefs: &mut ClientResultPrefs<'_>, configs: &[Box<Config>]) -> Self {
        let mut client_result_from_last_session_map: BTreeMap<String, PredictionResult> =
            BTreeMap::new();
        for config in configs {
            let client_result =
                result_prefs.read_client_result_from_prefs(&config.segmentation_key);
            let mut has_valid_result = false;
            let mut stored: Option<PredictionResult> = None;
            if let Some(client_result) = client_result {
                let prediction = client_result.client_result();
                has_valid_result = !prediction.result.is_empty() && prediction.has_output_config();
                has_valid_result = has_valid_result
                    && validate_output_config(prediction.output_config())
                        == ValidationResult::ValidationSuccess;
                if has_valid_result {
                    stored = Some(prediction.clone());
                }
            }

            record_segment_selection_failure(
                config,
                if has_valid_result {
                    SegmentationSelectionFailureReason::SelectionAvailableInProtoPrefs
                } else {
                    SegmentationSelectionFailureReason::InvalidSelectionResultInProtoPrefs
                },
            );

            match stored {
                Some(prediction) => {
                    // `insert` in C++ keeps an existing entry for the key.
                    client_result_from_last_session_map
                        .entry(config.segmentation_key.clone())
                        .or_insert(prediction);
                }
                None => {
                    client_result_from_last_session_map.remove(&config.segmentation_key);
                }
            }
        }
        CachedResultProvider {
            client_result_from_last_session_map,
        }
    }

    /// `GetPredictionResultForClient`. The result of the last session for the
    /// key, if there is one.
    pub fn get_prediction_result_for_client(
        &self,
        segmentation_key: &str,
    ) -> Option<PredictionResult> {
        self.client_result_from_last_session_map
            .get(segmentation_key)
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_pref_service_with_client_results;
    use chromium_base::time::{Time, TimeDelta};
    use chromium_proto::components::segmentation_platform::internal::proto::client_results::ClientResult;
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
    use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
        MetadataWriter, MetricNameHasher,
    };
    use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
        create_client_result_from_pred_result, create_prediction_result,
    };

    const CLIENT_KEY: &str = "test_key";
    const MULTI_CLASS_LABELS: [&str; 5] = ["Vanilla", "Chocolate", "Strawberry", "Mango", "Peach"];

    /// Any hasher will do: the labels only need to be distinct.
    struct LengthHasher;

    impl MetricNameHasher for LengthHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    fn create_test_config() -> Box<Config> {
        let mut config = Config {
            segmentation_key: CLIENT_KEY.to_string(),
            segmentation_uma_name: "test_key".to_string(),
            segment_selection_ttl: TimeDelta::from_days(28),
            unknown_selection_ttl: TimeDelta::from_days(14),
            ..Config::default()
        };
        config.add_segment_id(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE);
        Box::new(config)
    }

    fn test_output_config(
    ) -> chromium_proto::components::segmentation_platform::public::proto::output_config::OutputConfig
    {
        let mut model_metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut model_metadata, &LengthHasher);
        writer.add_output_config_for_multi_class_classifier(
            &MULTI_CLASS_LABELS,
            MULTI_CLASS_LABELS.len() as i32,
            Some(0.1),
        );
        model_metadata.output_config.unwrap_or_default()
    }

    fn timestamp() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(20_000)
    }

    #[test]
    fn cached_result_provider_with_empty_prefs() {
        let service = make_pref_service_with_client_results();
        let mut result_prefs = ClientResultPrefs::new(&service);
        let configs = vec![create_test_config()];
        let provider = CachedResultProvider::new(&mut result_prefs, &configs);
        assert!(provider
            .get_prediction_result_for_client(CLIENT_KEY)
            .is_none());
    }

    #[test]
    fn get_prediction_result_for_client_with_non_empty_result() {
        let service = make_pref_service_with_client_results();
        let mut result_prefs = ClientResultPrefs::new(&service);
        let scores = [0.0_f32, 0.0, 1.0, 0.0, 0.0];
        let saved = create_prediction_result(&scores, &test_output_config(), timestamp(), 1);
        result_prefs.save_client_result_to_prefs(
            CLIENT_KEY,
            Some(create_client_result_from_pred_result(
                saved.clone(),
                timestamp(),
            )),
        );

        let configs = vec![create_test_config()];
        let provider = CachedResultProvider::new(&mut result_prefs, &configs);
        let retrieved = provider
            .get_prediction_result_for_client(CLIENT_KEY)
            .expect("the saved result is retrieved");
        assert_eq!(saved.result.len(), retrieved.result.len());
        assert_eq!(saved.result, retrieved.result);
        assert_eq!(saved, retrieved);
    }

    #[test]
    fn get_prediction_result_for_client_with_no_result() {
        let service = make_pref_service_with_client_results();
        let mut result_prefs = ClientResultPrefs::new(&service);
        let configs = vec![create_test_config()];
        let provider = CachedResultProvider::new(&mut result_prefs, &configs);
        assert!(provider
            .get_prediction_result_for_client(CLIENT_KEY)
            .is_none());
    }

    #[test]
    fn invalid_saved_result_is_not_kept() {
        let service = make_pref_service_with_client_results();
        let mut result_prefs = ClientResultPrefs::new(&service);
        // A result with no predicted values is not a valid selection.
        result_prefs.save_client_result_to_prefs(
            CLIENT_KEY,
            Some(ClientResult {
                timestamp_us: Some(1_000_000),
                ..ClientResult::default()
            }),
        );
        let configs = vec![create_test_config()];
        let provider = CachedResultProvider::new(&mut result_prefs, &configs);
        assert!(provider
            .get_prediction_result_for_client(CLIENT_KEY)
            .is_none());
    }
}
