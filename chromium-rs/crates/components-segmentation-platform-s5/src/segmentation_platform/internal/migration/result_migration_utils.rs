// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/migration/result_migration_utils.{h,cc}`,
//! and of the helpers that the other migration files share.

use std::time::SystemTime;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::client_results::ClientResult;
use chromium_proto::components::segmentation_platform::public::proto::output_config::OutputConfig;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    ADAPTIVE_TOOLBAR_SEGMENTATION_KEY, CHROME_LOW_USER_ENGAGEMENT_SEGMENTATION_KEY,
    CONTEXTUAL_PAGE_ACTIONS_KEY, CROSS_DEVICE_USER_KEY, DEVICE_SWITCHER_KEY, DEVICE_TIER_KEY,
    FEED_USER_SEGMENTATION_KEY, FREQUENT_FEATURE_USER_KEY, INTENTIONAL_USER_KEY, POWER_USER_KEY,
    RESUME_HEAVY_USER_KEY, SEARCH_USER_KEY, SHOPPING_USER_SEGMENTATION_KEY,
    TABLET_PRODUCTIVITY_USER_KEY,
};
use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::SelectedSegment;
use components_segmentation_platform_s3::internal::metadata::metadata_utils;

use super::adaptive_toolbar_migration;
use super::binary_classifier_migration;

/// `base::Time::Now()`. The wall clock is read with `std::time::SystemTime`,
/// as `system_clock::now()` does in the segmentation platform crate. A clock
/// before 1970 gives the Unix epoch.
pub(crate) fn now() -> Time {
    let micros = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `config->segment_selection_ttl / base::Days(1)`. C++ divides two TimeDeltas
/// as doubles and converts the result to `int64_t`, which truncates.
pub(crate) fn ttl_in_days(ttl: TimeDelta) -> i64 {
    (ttl.in_micros() as f64 / TimeDelta::from_days(1).in_micros() as f64) as i64
}

/// `MetadataWriter` takes a hasher for the names of UMA features. The output
/// config functions of the migrations never hash a name, so this hasher is
/// never asked for one.
pub(crate) struct NoMetricNameHasher;

impl MetricNameHasher for NoMetricNameHasher {
    fn hash_metric_name(&self, _name: &str) -> u64 {
        0
    }
}

/// `CreateClientResultFromPredResult` of the scores of a migrated result, with
/// the timestamp of the old selection. The prediction is stamped with the
/// current time and model version 1, as in C++.
pub(crate) fn client_result_from_scores(
    model_scores: &[f32],
    output_config: &OutputConfig,
    selection_time: Time,
) -> ClientResult {
    let pred_result =
        metadata_utils::create_prediction_result(model_scores, output_config, now(), 1);
    metadata_utils::create_client_result_from_pred_result(pred_result, selection_time)
}

/// `CreateClientResultFromOldResult`: converts an old result of the pref into
/// the `ClientResult` of the new pref. Only the classifiers that migrate are
/// supported. Returns `None` for other keys, where the C++ reaches
/// `NOTREACHED()`.
pub fn create_client_result_from_old_result(
    config: &Config,
    old_result: &SelectedSegment,
) -> Option<ClientResult> {
    if get_classifier_type_for_migration(&config.segmentation_key)
        == PredictorTypeCase::BinaryClassifier
    {
        Some(
            binary_classifier_migration::create_client_result_for_binary_classifier(
                config, old_result,
            ),
        )
    } else if config.segmentation_key == ADAPTIVE_TOOLBAR_SEGMENTATION_KEY {
        Some(
            adaptive_toolbar_migration::create_client_result_for_adaptive_toolbar(
                config, old_result,
            ),
        )
    } else {
        None
    }
}

/// `proto::Predictor::PredictorTypeCase`: the kind of predictor of a model.
/// The C++ enum also has a case for an unset predictor, which this port does
/// not need, since the migration never returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredictorTypeCase {
    BinaryClassifier,
    MultiClassClassifier,
    BinnedClassifier,
    Regressor,
}

/// `GetClassifierTypeForMigration`: returns the predictor type for the given
/// segmentation key. Keys that are not listed return a regressor, because they
/// do not need migration.
pub fn get_classifier_type_for_migration(segmentation_key: &str) -> PredictorTypeCase {
    let key = segmentation_key;
    if key == ADAPTIVE_TOOLBAR_SEGMENTATION_KEY || key == CONTEXTUAL_PAGE_ACTIONS_KEY {
        PredictorTypeCase::MultiClassClassifier
    } else if key == CHROME_LOW_USER_ENGAGEMENT_SEGMENTATION_KEY
        || key == CROSS_DEVICE_USER_KEY
        || key == DEVICE_SWITCHER_KEY
        || key == FREQUENT_FEATURE_USER_KEY
        || key == INTENTIONAL_USER_KEY
        || key == RESUME_HEAVY_USER_KEY
        || key == SHOPPING_USER_SEGMENTATION_KEY
    {
        PredictorTypeCase::BinaryClassifier
    } else if key == FEED_USER_SEGMENTATION_KEY
        || key == POWER_USER_KEY
        || key == SEARCH_USER_KEY
        || key == DEVICE_TIER_KEY
        || key == TABLET_PRODUCTIVITY_USER_KEY
    {
        PredictorTypeCase::BinnedClassifier
    } else {
        // This case is reached for non-legacy models, and it is ok to return a
        // regressor because migration is not required for these cases.
        PredictorTypeCase::Regressor
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
    use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::SelectedSegment;

    use super::*;
    use crate::test_support::migration_test_utils::{
        get_test_config_for_adaptive_toolbar, get_test_config_for_binary_classifier,
        get_test_output_config_for_adaptive_toolbar, get_test_output_config_for_binary_classifier,
    };
    use components_segmentation_platform_s1::public::constants::SHOPPING_USER_SEGMENTATION_KEY;
    use components_segmentation_platform_s1::public::constants::SHOPPING_USER_UMA_NAME;

    #[test]
    fn create_client_result_for_adaptive_toolbar() {
        let config = get_test_config_for_adaptive_toolbar();
        let result = SelectedSegment {
            segment_id: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE,
            rank: Some(1.0),
            selection_time: now(),
            in_use: false,
        };
        let client_result = create_client_result_from_old_result(&config, &result)
            .expect("adaptive toolbar is migrated");
        let expected_output_config = get_test_output_config_for_adaptive_toolbar();
        let pred_result = client_result.client_result();
        assert_eq!(pred_result.output_config(), &expected_output_config);
        assert_eq!(pred_result.result, vec![0.0, 0.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn create_client_result_for_binary_classifier() {
        let config = get_test_config_for_binary_classifier(
            SHOPPING_USER_SEGMENTATION_KEY,
            SHOPPING_USER_UMA_NAME,
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
        );
        let result = SelectedSegment {
            segment_id: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
            rank: Some(1.0),
            selection_time: now(),
            in_use: false,
        };
        let client_result = create_client_result_from_old_result(&config, &result)
            .expect("binary classifier is migrated");
        let expected_output_config = get_test_output_config_for_binary_classifier(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
        );
        let pred_result = client_result.client_result();
        assert_eq!(pred_result.output_config(), &expected_output_config);
        assert_eq!(pred_result.result, vec![1.0]);
    }
}
