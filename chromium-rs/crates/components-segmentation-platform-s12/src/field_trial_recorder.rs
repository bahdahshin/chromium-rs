// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/metrics/field_trial_recorder.{h,cc}`.

use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s2::public::field_trial_register::FieldTrialRegister;
use components_segmentation_platform_s3::internal::metadata::metadata_utils;
use components_segmentation_platform_s4::segmentation_platform::internal::post_processor::PostProcessor;
use components_variations_s3::cached_result_provider::CachedResultProvider;

/// `FieldTrialRecorder`: records one field trial per config, with the top
/// label of the last session's result as the group. The C++ holds a raw
/// pointer to the register; here the recorder borrows it.
pub struct FieldTrialRecorder<'a> {
    field_trial_register: &'a mut dyn FieldTrialRegister,
}

impl<'a> FieldTrialRecorder<'a> {
    /// `FieldTrialRecorder(FieldTrialRegister*)`.
    pub fn new(field_trial_register: &'a mut dyn FieldTrialRegister) -> Self {
        FieldTrialRecorder {
            field_trial_register,
        }
    }

    /// `RecordFieldTrialAtStartup`. For each config that does not use the
    /// legacy output, registers the field trial named by
    /// `GetSegmentationFilterName()`. The group is the top label of the
    /// cached classification result, or `"Unselected"` when there is none.
    pub fn record_field_trial_at_startup(
        &mut self,
        configs: &[Box<Config>],
        cached_result_provider: &CachedResultProvider,
    ) {
        for config in configs {
            if metadata_utils::config_uses_legacy_output(config) {
                continue;
            }
            let trial_name = config.get_segmentation_filter_name();
            let cached_results =
                cached_result_provider.get_prediction_result_for_client(&config.segmentation_key);
            let mut group_name = "Unselected".to_string();
            if let Some(cached_results) = cached_results {
                if PostProcessor::is_classification_result(&cached_results) {
                    let ordered_labels =
                        PostProcessor::new().get_classifier_results(&cached_results);
                    if let Some(first) = ordered_labels.first() {
                        group_name = first.clone();
                    }
                }
            }
            self.field_trial_register
                .register_field_trial(&trial_name, &group_name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_profile_prefs;
    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::value::Value;
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
    use chromium_proto::components::segmentation_platform::public::proto::output_config::OutputConfig;
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
    use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
        MetadataWriter, MetricNameHasher,
    };
    use components_segmentation_platform_s2::internal::constants::SEGMENTATION_CLIENT_RESULT_PREFS;
    use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
        create_client_result_from_pred_result, create_prediction_result,
    };
    use components_segmentation_platform_s5::segmentation_platform::internal::database::client_result_prefs::ClientResultPrefs;

    const CLIENT_KEY: &str = "test_key";
    const TRIAL_NAME: &str = "Segmentation_test_key";

    /// The 64-bit hash of a metric name, as the metadata writer needs it.
    struct BaseHasher;

    impl MetricNameHasher for BaseHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            hash_metric_name(name)
        }
    }

    /// `MockFieldTrialRegister` of the C++ test. It records the trial and group
    /// names of each `RegisterFieldTrial` call.
    #[derive(Default)]
    struct RecordingRegister {
        calls: Vec<(String, String)>,
    }

    impl FieldTrialRegister for RecordingRegister {
        fn register_field_trial(&mut self, trial_name: &str, group_name: &str) {
            self.calls
                .push((trial_name.to_string(), group_name.to_string()));
        }

        fn register_subsegment_field_trial_if_needed(
            &mut self,
            _trial_name: &str,
            _segment_id: SegmentId,
            _subsegment_rank: i32,
        ) {
        }
    }

    fn register_client_result_pref(registry: &PrefRegistry) {
        registry.register_preference(
            SEGMENTATION_CLIENT_RESULT_PREFS,
            Value::String(String::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    /// `test_utils::CreateTestConfig(key, segment_id)`.
    fn create_test_config() -> Box<Config> {
        let mut config = Config {
            segmentation_key: CLIENT_KEY.to_string(),
            segmentation_uma_name: CLIENT_KEY.to_string(),
            auto_execute_and_cache: true,
            segment_selection_ttl: TimeDelta::from_days(28),
            unknown_selection_ttl: TimeDelta::from_days(14),
            ..Config::default()
        };
        config.add_segment_id(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER);
        Box::new(config)
    }

    fn timestamp() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(20_000)
    }

    /// `test_utils::GetTestOutputConfigForBinnedClassifier`.
    fn binned_classifier_output_config() -> OutputConfig {
        let mut model_metadata = SegmentationModelMetadata::default();
        let hasher = BaseHasher;
        let mut writer = MetadataWriter::new(&mut model_metadata, &hasher);
        writer.add_output_config_for_binned_classifier(
            &[
                (0.2, "Low".to_string()),
                (0.3, "Medium".to_string()),
                (0.5, "High".to_string()),
            ],
            "Underflow".to_string(),
        );
        model_metadata.output_config.unwrap_or_default()
    }

    /// `test_utils::GetTestOutputConfigForGenericPredictor`.
    fn generic_predictor_output_config(labels: &[&str]) -> OutputConfig {
        let mut model_metadata = SegmentationModelMetadata::default();
        let hasher = BaseHasher;
        let mut writer = MetadataWriter::new(&mut model_metadata, &hasher);
        let labels: Vec<String> = labels.iter().map(|label| label.to_string()).collect();
        writer.add_output_config_for_generic_predictor(&labels);
        model_metadata.output_config.unwrap_or_default()
    }

    /// Records the field trials of `configs`, given the results that are saved
    /// in the prefs of the client `CLIENT_KEY`, and returns the calls.
    fn record(save: Option<(&[f32], OutputConfig)>) -> Vec<(String, String)> {
        let service = make_profile_prefs(register_client_result_pref);
        let mut result_prefs = ClientResultPrefs::new(&service);
        if let Some((scores, output_config)) = save {
            let prediction = create_prediction_result(scores, &output_config, timestamp(), 1);
            result_prefs.save_client_result_to_prefs(
                CLIENT_KEY,
                Some(create_client_result_from_pred_result(
                    prediction,
                    timestamp(),
                )),
            );
        }
        let configs = vec![create_test_config()];
        let provider = CachedResultProvider::new(&mut result_prefs, &configs);
        let mut register = RecordingRegister::default();
        {
            let mut recorder = FieldTrialRecorder::new(&mut register);
            recorder.record_field_trial_at_startup(&configs, &provider);
        }
        register.calls
    }

    #[test]
    fn record_unselected_field_trial() {
        let calls = record(None);
        assert_eq!(
            calls,
            vec![(TRIAL_NAME.to_string(), "Unselected".to_string())]
        );
    }

    #[test]
    fn record_field_trial() {
        let calls = record(Some((&[0.8], binned_classifier_output_config())));
        assert_eq!(calls, vec![(TRIAL_NAME.to_string(), "High".to_string())]);
    }

    #[test]
    fn record_field_trial_for_non_classification() {
        let output_config = generic_predictor_output_config(&["label1"]);
        let calls = record(Some((&[0.8], output_config)));
        assert_eq!(
            calls,
            vec![(TRIAL_NAME.to_string(), "Unselected".to_string())]
        );
    }
}
