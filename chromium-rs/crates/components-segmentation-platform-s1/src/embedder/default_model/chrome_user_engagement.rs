// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/chrome_user_engagement.h`
//! and `chrome_user_engagement.cc`.

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;

use crate::internal::metadata::metadata_writer::features::UMAFeature;
use crate::internal::metadata::metadata_writer::{MetadataWriter, MetricNameHasher};
use crate::public::config::Config;
use crate::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};

/// `kSegmentationPlatformChromeUserEngagement`: the feature flag, enabled by
/// default.
pub const SEGMENTATION_PLATFORM_CHROME_USER_ENGAGEMENT: Feature = Feature {
    name: "SegmentationPlatformChromeUserEngagement",
    enabled_by_default: true,
};

/// Default parameters for the ChromeUserEngagement model.
const SEGMENT_ID: SegmentId = SegmentId::CHROME_USER_ENGAGEMENT;
const MODEL_VERSION: i64 = 1;
const SIGNAL_STORAGE_LENGTH: i32 = 28;
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 28;
const RESULT_TTL_DAYS: i64 = 1;
/// The number of days of input the model takes.
const INPUT_DAYS: usize = 28;

/// InputFeatures.
const UMA_FEATURES: [UMAFeature; 1] = [UMAFeature {
    signal_type: SignalType::HISTOGRAM_VALUE,
    name: "Session.TotalDuration",
    bucket_count: 28,
    tensor_length: 28,
    aggregation: Aggregation::BUCKETED_COUNT,
    accepted_enum_ids: &[],
    default_value: crate::internal::metadata::metadata_writer::features::DefaultValue::NotSet,
}];

/// List of user engagement segments. The value is the rank of the segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserEngagementBucket {
    Unknown = 0,
    None = 1,
    OneDay = 2,
    Low = 3,
    Medium = 4,
    Power = 5,
}

impl UserEngagementBucket {
    /// `kMaxValue`.
    const MAX_VALUE: UserEngagementBucket = UserEngagementBucket::Power;
}

/// `UserEngagementBucketToString`. Any change to these strings needs an update
/// of the field trials allowlist in go/segmentation-field-trials-map.
fn user_engagement_bucket_to_string(power_group: UserEngagementBucket) -> &'static str {
    match power_group {
        UserEngagementBucket::Unknown => "Unknown",
        UserEngagementBucket::None => "None",
        UserEngagementBucket::OneDay => "OneDay",
        UserEngagementBucket::Low => "Low",
        UserEngagementBucket::Medium => "Medium",
        UserEngagementBucket::Power => "Power",
    }
}

/// `ChromeUserEngagement`: predicts whether the user belongs to the
/// ChromeUserEngagement segment.
#[derive(Debug, Default)]
pub struct ChromeUserEngagement;

impl ChromeUserEngagement {
    /// `ChromeUserEngagement::kChromeUserEngagementKey`.
    pub const CHROME_USER_ENGAGEMENT_KEY: &'static str = "chrome_user_engagement";
    /// `ChromeUserEngagement::kChromeUserEngagementUmaName`.
    pub const CHROME_USER_ENGAGEMENT_UMA_NAME: &'static str = "ChromeUserEngagement";

    /// `ChromeUserEngagement::ChromeUserEngagement`.
    pub fn new() -> Self {
        ChromeUserEngagement
    }

    /// `ChromeUserEngagement::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_CHROME_USER_ENGAGEMENT) {
            return None;
        }
        let mut config = Config {
            segmentation_key: Self::CHROME_USER_ENGAGEMENT_KEY.to_string(),
            segmentation_uma_name: Self::CHROME_USER_ENGAGEMENT_UMA_NAME.to_string(),
            ..Config::default()
        };
        config
            .add_segment_id_with_provider(SEGMENT_ID, Some(Box::new(ChromeUserEngagement::new())));
        config.auto_execute_and_cache = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for ChromeUserEngagement {
    fn segment_id(&self) -> SegmentId {
        SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != INPUT_DAYS {
            task_runner.post(move || callback(&None));
            return;
        }
        // One-day: 1 day active out of the last 28 days
        // Low: 2 - 8 days active
        // Medium: 9-16 days active
        // Power: 17+ days active
        let days_active = inputs.iter().filter(|value| **value > 0.0).count();
        let segment = if days_active >= 17 {
            UserEngagementBucket::Power
        } else if days_active >= 9 {
            UserEngagementBucket::Medium
        } else if days_active >= 2 {
            UserEngagementBucket::Low
        } else if days_active == 1 {
            UserEngagementBucket::OneDay
        } else {
            UserEngagementBucket::None
        };
        let result = segment as i32 as f32;
        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for ChromeUserEngagement {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );

            // Set output config.
            const _: () = assert!(UserEngagementBucket::MAX_VALUE as i32 == 5);
            let bucket = |b: UserEngagementBucket| {
                (
                    b as i32 as f32,
                    user_engagement_bucket_to_string(b).to_string(),
                )
            };
            writer.add_output_config_for_binned_classifier(
                &[
                    bucket(UserEngagementBucket::None),
                    bucket(UserEngagementBucket::OneDay),
                    bucket(UserEngagementBucket::Low),
                    bucket(UserEngagementBucket::Medium),
                    bucket(UserEngagementBucket::Power),
                ],
                user_engagement_bucket_to_string(UserEngagementBucket::Unknown).to_string(),
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                RESULT_TTL_DAYS,
                TimeUnit::DAY,
            );

            // Set features.
            writer.add_uma_features(&UMA_FEATURES, false);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::public::model_provider::ModelProvider;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Hashes names for the tests: the value does not matter there.
    struct TestHasher;

    impl MetricNameHasher for TestHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    /// Runs the model on `inputs`, and returns the result of the callback.
    fn execute(model: &ChromeUserEngagement, inputs: &[f32]) -> Option<Vec<f32>> {
        let queue = TaskQueue::default();
        let result: Rc<RefCell<Option<Option<Vec<f32>>>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        model.execute_model_with_input(
            &inputs.to_vec(),
            Box::new(move |response| {
                *sink.borrow_mut() = Some(response.clone());
            }),
            &queue,
        );
        queue.run_until_idle();
        let outcome = result.borrow_mut().take();
        outcome.flatten()
    }

    /// Runs the init and fetch of the model, and returns what the callback got.
    fn fetch(model: &ChromeUserEngagement) -> (SegmentId, Option<SegmentationModelMetadata>, i64) {
        let received = Rc::new(RefCell::new(None));
        let sink = received.clone();
        model.init_and_fetch_model(&TestHasher, &move |segment, metadata, version| {
            *sink.borrow_mut() = Some((segment, metadata, version));
        });
        let taken = received.borrow_mut().take();
        taken.unwrap_or((SegmentId::OPTIMIZATION_TARGET_UNKNOWN, None, 0))
    }

    /// The bin labels that the platform maps the ranks to.
    fn labels_for_rank(metadata: &SegmentationModelMetadata, rank: f32) -> String {
        let binned = metadata
            .output_config
            .as_ref()
            .and_then(|output| output.predictor.as_ref())
            .and_then(|predictor| match &predictor.PredictorType {
                Some(
                    chromium_proto::components::segmentation_platform::public::proto::output_config::Predictor_PredictorTypeOneof::BinnedClassifier(b),
                ) => Some(b),
                _ => None,
            });
        binned
            .and_then(|b| {
                b.bins
                    .iter()
                    .rev()
                    .find(|bin| bin.min_range.unwrap_or(0.0) <= rank)
            })
            .and_then(|bin| bin.label.clone())
            .unwrap_or_default()
    }

    #[test]
    fn init_and_fetch_model() {
        let model = ChromeUserEngagement::new();
        let (segment, metadata, version) = fetch(&model);
        assert_eq!(segment, SegmentId::CHROME_USER_ENGAGEMENT);
        assert_eq!(version, 1);
        let metadata = metadata.unwrap_or_default();
        assert_eq!(metadata.time_unit, Some(TimeUnit::DAY));
        assert_eq!(metadata.signal_storage_length, Some(28));
        assert_eq!(metadata.min_signal_collection_length, Some(28));
        assert_eq!(metadata.input_features.len(), 1);
        assert_eq!(
            metadata
                .output_config
                .as_ref()
                .and_then(|output| output.predicted_result_ttl.as_ref())
                .and_then(|ttl| ttl.default_ttl),
            Some(1)
        );
    }

    #[test]
    fn execute_model_with_input() {
        let model = ChromeUserEngagement::new();
        let (_, metadata, _) = fetch(&model);
        let metadata = metadata.unwrap_or_default();

        let mut input = vec![0.0_f32; 28];
        assert_eq!(execute(&model, &input), Some(vec![1.0]));
        assert_eq!(labels_for_rank(&metadata, 1.0), "None");

        // 1 day:
        input[3] = 3.0;
        assert_eq!(execute(&model, &input), Some(vec![2.0]));
        assert_eq!(labels_for_rank(&metadata, 2.0), "OneDay");

        // 3 days:
        input[7] = 5.0;
        input[8] = 5.0;
        assert_eq!(execute(&model, &input), Some(vec![3.0]));
        assert_eq!(labels_for_rank(&metadata, 3.0), "Low");

        // 10 days:
        for (i, value) in input.iter_mut().enumerate().take(13).skip(3) {
            *value = i as f32;
        }
        assert_eq!(execute(&model, &input), Some(vec![4.0]));
        assert_eq!(labels_for_rank(&metadata, 4.0), "Medium");

        // 25 days:
        for (i, value) in input.iter_mut().enumerate().skip(3) {
            *value = i as f32;
        }
        assert_eq!(execute(&model, &input), Some(vec![5.0]));
        assert_eq!(labels_for_rank(&metadata, 5.0), "Power");

        // Error:
        assert_eq!(execute(&model, &[]), None);
        assert_eq!(execute(&model, &[1.0, 2.0]), None);
    }

    #[test]
    fn get_config_follows_the_feature_flag() {
        let features = FeatureList::default();
        let config = ChromeUserEngagement::get_config(&features);
        assert!(config.is_some());
        let config = config.unwrap_or_default();
        assert!(config.auto_execute_and_cache);
        assert_eq!(config.segmentation_key, "chrome_user_engagement");
        assert_eq!(
            config.get_segment_uma_name(SegmentId::CHROME_USER_ENGAGEMENT),
            "ChromeUserEngagement"
        );

        let mut disabled = FeatureList::default();
        disabled.set_enabled(&SEGMENTATION_PLATFORM_CHROME_USER_ENGAGEMENT, false);
        assert!(ChromeUserEngagement::get_config(&disabled).is_none());
    }
}
