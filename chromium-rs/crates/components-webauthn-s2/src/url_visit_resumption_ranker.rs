// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/url_visit_resumption_ranker.{h,cc}`.
//!
//! The ranker gives a score for tab resumption: the more recently a tab was
//! used, the higher its score. The score is `1 / time_since_last_active_sec`, or
//! a random number when the `use_random_score` parameter is set.

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::task::TaskQueue;
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput_FillPolicy, SegmentationModelMetadata, TrainingOutputs,
    TrainingOutputs_TriggerConfig, TrainingOutputs_TriggerConfig_DecisionType,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, Predictor, Predictor_GenericPredictor, Predictor_PredictorTypeOneof,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_domain_reliability_s2::url_visit_schema::{
    UrlVisitAggregateRankingModelInputSignals, K_TAB_RESUMPTION_NUM_INPUTS,
    K_URL_VISIT_AGGREGATE_SCHEMA,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    features, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    URL_VISIT_RESUMPTION_RANKER_KEY, URL_VISIT_RESUMPTION_RANKER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_URL_VISIT_RESUMPTION_RANKER;

/// The segment of the model.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_URL_VISIT_RESUMPTION_RANKER;
/// The version of the ranker.
const RANKER_VERSION: i64 = 2;
/// Whether the score is random: the `use_random_score` parameter of the feature.
const USE_RANDOM_SCORE: FeatureParam<bool> = FeatureParam {
    feature: &SEGMENTATION_PLATFORM_URL_VISIT_RESUMPTION_RANKER,
    name: "use_random_score",
    default: false,
};

/// The ranker that gives a resumption score to a tab.
#[derive(Debug, Clone)]
pub struct URLVisitResumptionRanker {
    use_random_score: bool,
}

impl URLVisitResumptionRanker {
    /// Creates the ranker, reading its parameters from `features`.
    pub fn new(features: &FeatureList) -> Self {
        Self {
            use_random_score: USE_RANDOM_SCORE.get(features),
        }
    }

    /// The config of the segment, or `None` if the feature is disabled
    /// (`GetConfig`).
    pub fn get_config(features: &FeatureList) -> Option<Config> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_URL_VISIT_RESUMPTION_RANKER) {
            return None;
        }
        let mut config = Config {
            segmentation_key: URL_VISIT_RESUMPTION_RANKER_KEY.to_string(),
            segmentation_uma_name: URL_VISIT_RESUMPTION_RANKER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SEGMENT_ID,
            Some(Box::new(URLVisitResumptionRanker::new(features))),
        );
        config.auto_execute_and_cache = false;
        Some(config)
    }
}

impl ModelProvider for URLVisitResumptionRanker {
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
        // Invalid inputs: the inputs must hold every signal of the schema.
        if inputs.len() < K_TAB_RESUMPTION_NUM_INPUTS {
            task_runner.post(move || callback(&None));
            return;
        }
        let signal = |which: UrlVisitAggregateRankingModelInputSignals| inputs[which as usize];

        let mut time_sec =
            signal(UrlVisitAggregateRankingModelInputSignals::TimeSinceLastActiveSec);
        if time_sec < 0.0 {
            time_sec = signal(UrlVisitAggregateRankingModelInputSignals::TimeSinceLastModifiedSec);
        }

        let resumption_score: f32 = if self.use_random_score {
            SystemRandom.double() as f32
        } else if time_sec < 0.0 {
            0.0
        } else if time_sec == 0.0 {
            1.0
        } else {
            1.0 / time_sec
        };

        task_runner.post(move || callback(&Some(vec![resumption_score])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for URLVisitResumptionRanker {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(0, 28);

            // Set features.
            for field in K_URL_VISIT_AGGREGATE_SCHEMA.iter() {
                writer.add_custom_input(&features::CustomInput {
                    tensor_length: 1,
                    fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
                    default_value: features::DefaultValue::NotSet,
                    name: Some(field.name),
                    args: &[],
                });
            }
            writer.add_uma_features(
                &[features::UMAFeature::from_user_action("MetadataWriter", 1)],
                true,
            );
        }

        // The output is a generic predictor with one label, the ranker key.
        metadata.output_config = Some(OutputConfig {
            predictor: Some(Predictor {
                PredictorType: Some(Predictor_PredictorTypeOneof::GenericPredictor(
                    Predictor_GenericPredictor {
                        output_labels: vec![URL_VISIT_RESUMPTION_RANKER_KEY.to_string()],
                        ..Predictor_GenericPredictor::default()
                    },
                )),
                ..Predictor::default()
            }),
            ..OutputConfig::default()
        });
        metadata.upload_tensors = Some(true);
        metadata.training_outputs = Some(TrainingOutputs {
            trigger_config: Some(TrainingOutputs_TriggerConfig {
                decision_type: Some(TrainingOutputs_TriggerConfig_DecisionType::ONDEMAND),
                ..TrainingOutputs_TriggerConfig::default()
            }),
            ..TrainingOutputs::default()
        });

        Box::new(ModelConfig::new(metadata, RANKER_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;
    use crate::segmentation_test_support::{execute, fetch};

    /// `ExpectExecutionWithInput`: runs the model and checks its response.
    fn expect_response(model: &URLVisitResumptionRanker, inputs: &[f32], expected: Option<f32>) {
        assert_eq!(execute(model, inputs), expected.map(|score| vec![score]));
    }

    #[test]
    fn init_and_fetch_model() {
        let model = URLVisitResumptionRanker::new(&FeatureList::default());
        let (segment, _metadata) = fetch(&model);
        assert_eq!(segment, SEGMENT_ID);
    }

    #[test]
    fn verify_metadata() {
        let model = URLVisitResumptionRanker::new(&FeatureList::default());
        let (_segment, metadata) = fetch(&model);
        assert_eq!(metadata.input_features.len(), K_TAB_RESUMPTION_NUM_INPUTS);
        for input in &metadata.input_features {
            assert!(input.has_custom_input());
            assert_eq!(input.custom_input().tensor_length, Some(1));
        }
    }

    #[test]
    fn model_score() {
        let model = URLVisitResumptionRanker::new(&FeatureList::default());
        let _ = fetch(&model);

        let unset = vec![-1.0; K_TAB_RESUMPTION_NUM_INPUTS];
        expect_response(&model, &unset, Some(0.0));

        for signal in [
            UrlVisitAggregateRankingModelInputSignals::TimeSinceLastActiveSec,
            UrlVisitAggregateRankingModelInputSignals::TimeSinceLastModifiedSec,
        ] {
            let mut inputs = vec![-1.0; K_TAB_RESUMPTION_NUM_INPUTS];
            inputs[signal as usize] = 0.0;
            expect_response(&model, &inputs, Some(1.0));
            inputs[signal as usize] = 10.0;
            expect_response(&model, &inputs, Some(0.1));
        }
    }
}
