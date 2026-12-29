// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/intentional_user_model.{h,cc}`.
//!
//! The C++ `GetConfig` reads the global feature list. This port takes that list
//! as a `FeatureList`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    MetadataWriter, MetricNameHasher, UMAFeature,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    segment_id_to_histogram_variant, INTENTIONAL_USER_KEY, INTENTIONAL_USER_UMA_NAME,
    LEGACY_NEGATIVE_LABEL,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_INTENTIONAL_USER;

/// `kIntentionalUserSegmentId`.
const INTENTIONAL_USER_SEGMENT_ID: SegmentId = SegmentId::INTENTIONAL_USER_SEGMENT;

/// `kIntentionalUserSignalStorageLength`, in days.
const INTENTIONAL_USER_SIGNAL_STORAGE_LENGTH: i32 = 28;

/// `kIntentionalUserMinSignalCollectionLength`, in days.
const INTENTIONAL_USER_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;

/// `kIntentionalUserResultTTLDays`.
const INTENTIONAL_USER_RESULT_TTL_DAYS: i64 = 7;

/// `kIntentionalLaunchThreshold`: the number of launches from the main launcher
/// icon that make the user intentional.
const INTENTIONAL_LAUNCH_THRESHOLD: i64 = 2;

/// `kIntentionalUserModelVersion`.
const INTENTIONAL_USER_MODEL_VERSION: i64 = 2;

/// The enum id of `MAIN_LAUNCHER_ICON` in `MobileStartup.LaunchCause`.
const LAUNCH_CAUSE_MAIN_LAUNCHER_ICON: &[i32] = &[6];

/// `kIntentionalUserFeatures`: the input features of the model.
/// `features::UMAEnum("MobileStartup.LaunchCause", 28, kLaunchCauseMainLauncherIcon)`.
const INTENTIONAL_USER_FEATURES: [UMAFeature; 1] = [UMAFeature::from_enum_histogram(
    "MobileStartup.LaunchCause",
    28,
    LAUNCH_CAUSE_MAIN_LAUNCHER_ICON,
)];

/// `IntentionalUserModel::Feature`: the inputs of the model. The discriminant is
/// the index of the input in the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// `kFeatureLaunchCauseMainLauncherIcon`.
    LaunchCauseMainLauncherIcon = 0,
}

impl Feature {
    /// `kFeatureCount`: the number of inputs of the model.
    pub const COUNT: usize = 1;
}

/// `IntentionalUserModel`: the model that tells whether the user intentionally
/// uses Chrome, from the number of launches from the main launcher icon.
#[derive(Debug, Default)]
pub struct IntentionalUserModel;

impl IntentionalUserModel {
    /// `IntentionalUserModel::IntentionalUserModel`.
    pub fn new() -> Self {
        IntentionalUserModel
    }

    /// `IntentionalUserModel::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_INTENTIONAL_USER) {
            return None;
        }

        let mut config = Config {
            segmentation_key: INTENTIONAL_USER_KEY.to_string(),
            segmentation_uma_name: INTENTIONAL_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SegmentId::INTENTIONAL_USER_SEGMENT,
            Some(Box::new(IntentionalUserModel::new())),
        );
        config.auto_execute_and_cache = true;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for IntentionalUserModel {
    fn segment_id(&self) -> SegmentId {
        INTENTIONAL_USER_SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `ExecuteModelWithInput(inputs, callback)`: posts the result on the task
    /// queue. The result is 1 when the launches from the main launcher icon reach
    /// the threshold, and 0 otherwise. Inputs of the wrong size give an error.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != Feature::COUNT {
            task_runner.post(move || callback(&None));
            return;
        }

        let main_launcher_clicks = inputs[Feature::LaunchCauseMainLauncherIcon as usize] as i64;
        // User is intentionally using Chrome.
        let result = if main_launcher_clicks >= INTENTIONAL_LAUNCH_THRESHOLD {
            1.0
        } else {
            0.0
        };

        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for IntentionalUserModel {
    /// `GetModelConfig()`: the metadata of the model, its outputs and its inputs.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                INTENTIONAL_USER_MIN_SIGNAL_COLLECTION_LENGTH,
                INTENTIONAL_USER_SIGNAL_STORAGE_LENGTH,
            );

            // If the result from `execute_model_with_input` is greater than 0.5 then
            // return the intentional user label, otherwise return the non-intentional
            // label.
            writer.add_output_config_for_binary_classifier(
                0.5,
                &segment_id_to_histogram_variant(SegmentId::INTENTIONAL_USER_SEGMENT),
                LEGACY_NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                INTENTIONAL_USER_RESULT_TTL_DAYS,
                TimeUnit::DAY,
            );

            // Set features.
            writer.add_uma_features(&INTENTIONAL_USER_FEATURES, false);
        }
        Box::new(ModelConfig::new(metadata, INTENTIONAL_USER_MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
        validate_metadata_and_features, ValidationResult,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Hashes names for the tests. The value does not matter there.
    struct TestHasher;

    impl MetricNameHasher for TestHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    /// Runs the model on `inputs` and returns what its callback received. `None`
    /// is an error.
    fn execute(model: &dyn ModelProvider, inputs: &[f32]) -> Option<Vec<f32>> {
        let queue = TaskQueue::default();
        let received: Rc<RefCell<Option<Option<Vec<f32>>>>> = Rc::new(RefCell::new(None));
        let sink = received.clone();
        model.execute_model_with_input(
            &inputs.to_vec(),
            Box::new(move |response| {
                *sink.borrow_mut() = Some(response.clone());
            }),
            &queue,
        );
        queue.run_until_idle();
        let taken = received.borrow_mut().take();
        taken.expect("the model calls its callback")
    }

    /// `ExpectInitAndFetchModel`: fetches the model and checks its metadata.
    fn fetch_and_check() {
        let model = IntentionalUserModel::new();
        let received = Rc::new(RefCell::new(None));
        let sink = received.clone();
        model.init_and_fetch_model(&TestHasher, &move |segment, metadata, version| {
            *sink.borrow_mut() = Some((segment, metadata, version));
        });
        let taken = received.borrow_mut().take();
        let (segment, metadata, version) = taken.expect("the model fetch calls its callback");
        assert_eq!(segment, INTENTIONAL_USER_SEGMENT_ID);
        assert_eq!(version, INTENTIONAL_USER_MODEL_VERSION);
        let metadata = metadata.expect("the default model has metadata");
        assert_eq!(
            validate_metadata_and_features(&metadata, &TestHasher),
            ValidationResult::ValidationSuccess
        );
    }

    /// The label of the classifier output for `inputs`.
    fn classifier_label(inputs: &[f32]) -> Option<String> {
        execute(&IntentionalUserModel::new(), inputs).map(|result| {
            if result[0] >= 0.5 {
                segment_id_to_histogram_variant(SegmentId::INTENTIONAL_USER_SEGMENT)
            } else {
                LEGACY_NEGATIVE_LABEL.to_string()
            }
        })
    }

    /// A request with `value` for the launch cause of the main launcher icon.
    fn request_with_launches(value: f32) -> Vec<f32> {
        let mut input = vec![0.0; Feature::COUNT];
        input[Feature::LaunchCauseMainLauncherIcon as usize] = value;
        input
    }

    #[test]
    fn init_and_fetch_model() {
        fetch_and_check();
    }

    #[test]
    fn execute_model_with_input() {
        fetch_and_check();

        // Test with empty input.
        assert_eq!(execute(&IntentionalUserModel::new(), &[]), None);
        // Test with more inputs than expected.
        assert_eq!(execute(&IntentionalUserModel::new(), &[12.0, 21.0]), None);

        // If Chrome hasn't been launched from its main launcher icon then the user
        // is not intentional.
        assert_eq!(
            execute(&IntentionalUserModel::new(), &request_with_launches(0.0)),
            Some(vec![0.0])
        );
        assert_eq!(
            execute(&IntentionalUserModel::new(), &request_with_launches(1.0)),
            Some(vec![0.0])
        );

        // If Chrome was launched at least twice from its main launcher icon then the
        // user is intentional.
        assert_eq!(
            execute(&IntentionalUserModel::new(), &request_with_launches(2.0)),
            Some(vec![1.0])
        );
        assert_eq!(
            execute(&IntentionalUserModel::new(), &request_with_launches(10.0)),
            Some(vec![1.0])
        );
    }

    #[test]
    fn test_labels() {
        fetch_and_check();

        // If Chrome hasn't been launched from its main launcher icon then the user is
        // not intentional.
        assert_eq!(
            classifier_label(&request_with_launches(0.0)).as_deref(),
            Some(LEGACY_NEGATIVE_LABEL)
        );
        assert_eq!(
            classifier_label(&request_with_launches(1.0)).as_deref(),
            Some(LEGACY_NEGATIVE_LABEL)
        );

        // If Chrome was launched at least twice from its main launcher icon then the
        // user is intentional.
        let intentional = segment_id_to_histogram_variant(SegmentId::INTENTIONAL_USER_SEGMENT);
        assert_eq!(
            classifier_label(&request_with_launches(2.0)),
            Some(intentional.clone())
        );
        assert_eq!(
            classifier_label(&request_with_launches(10.0)),
            Some(intentional)
        );
    }

    #[test]
    fn get_config_depends_on_feature_flag() {
        // The feature is enabled by default.
        let config = IntentionalUserModel::get_config(&FeatureList::default());
        assert!(config.is_some());
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_INTENTIONAL_USER, false);
        assert!(IntentionalUserModel::get_config(&features).is_none());
    }
}
