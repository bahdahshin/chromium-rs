// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/power_user_segment.h`
//! and `power_user_segment.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::features;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{POWER_USER_KEY, POWER_USER_UMA_NAME};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_POWER_USER_FEATURE;

/// Default parameters for the power user model.
const POWER_USER_SEGMENT_ID: SegmentId = SegmentId::POWER_USER_SEGMENT;
const POWER_USER_SIGNAL_STORAGE_LENGTH: i32 = 28;
const POWER_USER_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;
const MODEL_VERSION: i64 = 1;

/// `PowerUserSegment::Label`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Label {
    /// `kLabelUnknown`.
    Unknown = 0,
    /// `kLabelNone`.
    None = 1,
    /// `kLabelLow`.
    Low = 2,
    /// `kLabelMedium`.
    Medium = 3,
    /// `kLabelHigh`.
    High = 4,
}

/// `PowerUserSegment::Feature`: the index of each input of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    /// `kFeatureDownloadStartPerProfileType`.
    DownloadStartPerProfileType,
    /// `kFeatureMobileMenuDownloadManager`.
    MobileMenuDownloadManager,
    /// `kFeatureMobileMenuDownloadPage`.
    MobileMenuDownloadPage,
    /// `kFeatureMobileTabSwitched`.
    MobileTabSwitched,
    /// `kFeatureMobileMenuRequestDesktopSite`.
    MobileMenuRequestDesktopSite,
    /// `kFeatureMobileMenuHistory`.
    MobileMenuHistory,
    /// `kFeatureMobileMenuSettings`.
    MobileMenuSettings,
    /// `kFeatureSharingHubAndroidSendTabToSelfSelected`.
    SharingHubAndroidSendTabToSelfSelected,
    /// `kFeatureMobileMenuShare`.
    MobileMenuShare,
    /// `kFeatureMobileMenuAddToBookmarks`.
    MobileMenuAddToBookmarks,
    /// `kFeatureMobileMenuAllBookmarks`.
    MobileMenuAllBookmarks,
    /// `kFeatureMobileOmniboxVoiceSearch`.
    MobileOmniboxVoiceSearch,
    /// `kFeatureMediaControlsCast`.
    MediaControlsCast,
    /// `kFeatureMediaControlsCastOverlay`.
    MediaControlsCastOverlay,
    /// `kFeatureIncognitoModeStarted`.
    IncognitoModeStarted,
    /// `kFeatureAutofillKeyMetricsFillingAcceptanceAddress`.
    AutofillKeyMetricsFillingAcceptanceAddress,
    /// `kFeatureAutofillKeyMetricsFillingAcceptanceCreditCard`.
    AutofillKeyMetricsFillingAcceptanceCreditCard,
    /// `kFeatureMediaOutputStreamDuration`.
    MediaOutputStreamDuration,
    /// `kFeaturePasswordManagerFillingSource`.
    PasswordManagerFillingSource,
    /// `kFeatureMediaInputStreamDuration`.
    MediaInputStreamDuration,
    /// `kFeatureUMAProfileSignInStatusV2`.
    UmaProfileSignInStatusV2,
    /// `kFeatureUMAProfileSyncStatusV2`.
    UmaProfileSyncStatusV2,
    /// `kFeatureAndroidPhotoPickerDialogAction`.
    AndroidPhotoPickerDialogAction,
    /// `kFeatureDataUseTrafficSizeUserUpstreamForegroundNotCellular`.
    DataUseTrafficSizeUserUpstreamForegroundNotCellular,
    /// `kFeatureDataUseTrafficSizeUserUpstreamForegroundCellular`.
    DataUseTrafficSizeUserUpstreamForegroundCellular,
    /// `kFeatureTabGroupCreatedOpenInNewTab`.
    TabGroupCreatedOpenInNewTab,
    /// `kFeatureSessionTotalDuration`.
    SessionTotalDuration,
}

/// `PowerUserSegment::kFeatureCount`: the number of inputs of the model.
pub const FEATURE_COUNT: usize = 27;

// InputFeatures.

const ENUM_HISTOGRAM_0_AND_1: [i32; 2] = [0, 1];
const ENUM_HISTOGRAM_1: [i32; 1] = [1];
const ENUM_HISTOGRAM_0: [i32; 1] = [0];

/// `kFeatures`: each input of the model, with its histogram or action.
const FEATURES: &[FeaturePair<Feature>] = &[
    (
        Feature::DownloadStartPerProfileType,
        features::uma_enum("Download.Start.PerProfileType", 28, &ENUM_HISTOGRAM_0),
    ),
    (
        Feature::MobileMenuDownloadManager,
        features::user_action("MobileMenuDownloadManager", 28),
    ),
    (
        Feature::MobileMenuDownloadPage,
        features::user_action("MobileMenuDownloadPage", 28),
    ),
    (
        Feature::MobileTabSwitched,
        features::user_action("MobileTabSwitched", 28),
    ),
    (
        Feature::MobileMenuRequestDesktopSite,
        features::user_action("MobileMenuRequestDesktopSite", 28),
    ),
    (
        Feature::MobileMenuHistory,
        features::user_action("MobileMenuHistory", 28),
    ),
    (
        Feature::MobileMenuSettings,
        features::user_action("MobileMenuSettings", 28),
    ),
    (
        Feature::SharingHubAndroidSendTabToSelfSelected,
        features::user_action("SharingHubAndroid.SendTabToSelfSelected", 28),
    ),
    (
        Feature::MobileMenuShare,
        features::user_action("MobileMenuShare", 28),
    ),
    (
        Feature::MobileMenuAddToBookmarks,
        features::user_action("MobileMenuAddToBookmarks", 28),
    ),
    (
        Feature::MobileMenuAllBookmarks,
        features::user_action("MobileMenuAllBookmarks", 28),
    ),
    (
        Feature::MobileOmniboxVoiceSearch,
        features::user_action("MobileOmniboxVoiceSearch", 28),
    ),
    (
        Feature::MediaControlsCast,
        features::user_action("Media.Controls.Cast", 28),
    ),
    (
        Feature::MediaControlsCastOverlay,
        features::user_action("Media.Controls.CastOverlay", 28),
    ),
    (
        Feature::IncognitoModeStarted,
        features::user_action("IncognitoMode_Started", 28),
    ),
    (
        Feature::AutofillKeyMetricsFillingAcceptanceAddress,
        features::uma_enum(
            "Autofill.KeyMetrics.FillingAcceptance.Address",
            28,
            &ENUM_HISTOGRAM_0_AND_1,
        ),
    ),
    (
        Feature::AutofillKeyMetricsFillingAcceptanceCreditCard,
        features::uma_enum(
            "Autofill.KeyMetrics.FillingAcceptance.CreditCard",
            28,
            &ENUM_HISTOGRAM_0_AND_1,
        ),
    ),
    (
        Feature::MediaOutputStreamDuration,
        features::uma_sum("Media.OutputStreamDuration", 28),
    ),
    (
        Feature::PasswordManagerFillingSource,
        features::uma_enum("PasswordManager.FillingSource", 28, &ENUM_HISTOGRAM_1),
    ),
    (
        Feature::MediaInputStreamDuration,
        features::uma_sum("Media.InputStreamDuration", 28),
    ),
    (
        Feature::UmaProfileSignInStatusV2,
        features::uma_enum("UMA.ProfileSignInStatusV2", 28, &ENUM_HISTOGRAM_0),
    ),
    (
        Feature::UmaProfileSyncStatusV2,
        features::uma_enum("UMA.ProfileSyncStatusV2", 28, &ENUM_HISTOGRAM_0),
    ),
    (
        Feature::AndroidPhotoPickerDialogAction,
        features::uma_count("Android.PhotoPicker.DialogAction", 28),
    ),
    (
        Feature::DataUseTrafficSizeUserUpstreamForegroundNotCellular,
        features::uma_sum(
            "DataUse.TrafficSize.User.Upstream.Foreground.NotCellular",
            28,
        ),
    ),
    (
        Feature::DataUseTrafficSizeUserUpstreamForegroundCellular,
        features::uma_sum("DataUse.TrafficSize.User.Upstream.Foreground.Cellular", 28),
    ),
    (
        Feature::TabGroupCreatedOpenInNewTab,
        features::user_action("TabGroup.Created.OpenInNewTab", 28),
    ),
    (
        Feature::SessionTotalDuration,
        features::uma_sum("Session.TotalDuration", 28),
    ),
];

/// `PowerUserBinToString`. Any change to these strings needs an update of the
/// field trials allowlist in go/segmentation-field-trials-map. The C++
/// `kLabelCount` value has no variant here, so it has no string either.
fn power_user_bin_to_string(label: Label) -> &'static str {
    match label {
        Label::Unknown => "Unknown",
        Label::None => "None",
        Label::Low => "Low",
        Label::Medium => "Medium",
        Label::High => "High",
    }
}

/// `AddToScoreIf`.
fn add_to_score_if(usage: bool, score: &mut i32) {
    if usage {
        *score += 1;
    }
}

/// `PowerUserSegment`: predicts the power user segment of the user.
#[derive(Debug, Default)]
pub struct PowerUserSegment;

impl PowerUserSegment {
    /// `PowerUserSegment::PowerUserSegment`. The key and the UMA name come from
    /// [`POWER_USER_KEY`] and [`POWER_USER_UMA_NAME`] in `GetConfig`.
    pub fn new() -> Self {
        PowerUserSegment
    }

    /// `PowerUserSegment::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_POWER_USER_FEATURE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: POWER_USER_KEY.to_string(),
            segmentation_uma_name: POWER_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            POWER_USER_SEGMENT_ID,
            Some(Box::new(PowerUserSegment::new())),
        );
        config.auto_execute_and_cache = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for PowerUserSegment {
    fn segment_id(&self) -> SegmentId {
        POWER_USER_SEGMENT_ID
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
        if inputs.len() != FEATURE_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }
        // The length is checked above, so every feature index is in range.
        let input = |feature: Feature| inputs[feature as usize];

        let mut score = 0;

        add_to_score_if(
            (input(Feature::DownloadStartPerProfileType)
                + input(Feature::MobileMenuDownloadManager)
                + input(Feature::MobileMenuDownloadPage))
                >= 2.0,
            &mut score,
        );
        add_to_score_if(input(Feature::MobileTabSwitched) >= 4.0, &mut score);
        add_to_score_if(
            input(Feature::MobileMenuRequestDesktopSite) >= 2.0,
            &mut score,
        );
        add_to_score_if(input(Feature::MobileMenuHistory) >= 2.0, &mut score);
        add_to_score_if(input(Feature::MobileMenuSettings) >= 2.0, &mut score);
        add_to_score_if(
            (input(Feature::SharingHubAndroidSendTabToSelfSelected)
                + input(Feature::MobileMenuShare))
                >= 2.0,
            &mut score,
        );
        add_to_score_if(
            (input(Feature::MobileMenuAddToBookmarks) + input(Feature::MobileMenuAllBookmarks))
                >= 2.0,
            &mut score,
        );
        add_to_score_if(input(Feature::MobileOmniboxVoiceSearch) >= 2.0, &mut score);
        add_to_score_if(
            (input(Feature::MediaControlsCast) + input(Feature::MediaControlsCastOverlay)) >= 2.0,
            &mut score,
        );
        add_to_score_if(input(Feature::IncognitoModeStarted) >= 2.0, &mut score);
        add_to_score_if(
            (input(Feature::AutofillKeyMetricsFillingAcceptanceAddress)
                + input(Feature::AutofillKeyMetricsFillingAcceptanceCreditCard))
                >= 2.0,
            &mut score,
        );
        // 30 seconds.
        add_to_score_if(
            input(Feature::MediaOutputStreamDuration) > 30.0 * 1000.0,
            &mut score,
        );
        add_to_score_if(
            input(Feature::PasswordManagerFillingSource) >= 2.0,
            &mut score,
        );
        // 5 seconds.
        add_to_score_if(
            input(Feature::MediaInputStreamDuration) >= 5000.0,
            &mut score,
        );
        add_to_score_if(
            input(Feature::UmaProfileSignInStatusV2) > 0.0
                && input(Feature::UmaProfileSyncStatusV2) > 0.0,
            &mut score,
        );
        add_to_score_if(
            input(Feature::AndroidPhotoPickerDialogAction) >= 2.0,
            &mut score,
        );
        // 10Kb upload.
        add_to_score_if(
            (input(Feature::DataUseTrafficSizeUserUpstreamForegroundNotCellular)
                + input(Feature::DataUseTrafficSizeUserUpstreamForegroundCellular))
                > 10000.0,
            &mut score,
        );
        add_to_score_if(
            input(Feature::TabGroupCreatedOpenInNewTab) >= 2.0,
            &mut score,
        );
        // 15 minutes.
        add_to_score_if(
            input(Feature::SessionTotalDuration) >= 15.0 * 60.0 * 1000.0,
            &mut score,
        );

        // Max score is 19.
        let segment = if score >= 10 {
            Label::High
        } else if score >= 7 {
            Label::Medium
        } else if score >= 3 {
            Label::Low
        } else {
            Label::None
        };

        let result = vec![segment as i32 as f32];
        task_runner.post(move || callback(&Some(result)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for PowerUserSegment {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                POWER_USER_MIN_SIGNAL_COLLECTION_LENGTH,
                POWER_USER_SIGNAL_STORAGE_LENGTH,
            );

            let bin = |label: Label| {
                (
                    label as i32 as f32,
                    power_user_bin_to_string(label).to_string(),
                )
            };
            writer.add_output_config_for_binned_classifier(
                &[
                    bin(Label::None),
                    bin(Label::Low),
                    bin(Label::Medium),
                    bin(Label::High),
                ],
                power_user_bin_to_string(Label::Unknown).to_string(),
            );
            writer.add_predicted_result_ttl_in_output_config(Vec::new(), 7, TimeUnit::DAY);

            // Set features.
            writer.add_feature_set::<Feature>(FEATURES);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{execute, expect_valid_metadata, fetch, winning_labels};

    /// `ExpectExecutionWithInput` and `ExpectClassifierResults`: runs the model
    /// on `input`, checks its score and the winning labels.
    fn expect_result(
        model: &PowerUserSegment,
        metadata: &SegmentationModelMetadata,
        input: &[f32],
        label: Label,
        expected_labels: &[&str],
    ) {
        let response = execute(model, input);
        assert_eq!(response, Some(vec![label as i32 as f32]));
        let response = response.unwrap_or_default();
        assert_eq!(winning_labels(metadata, &response), expected_labels);
    }

    #[test]
    fn init_and_fetch_model() {
        let model = PowerUserSegment::new();
        let (segment, metadata, version) = fetch(&model);
        assert_eq!(segment, SegmentId::POWER_USER_SEGMENT);
        assert_eq!(version, 1);
        let metadata = metadata.unwrap_or_default();
        expect_valid_metadata(&metadata);
        assert_eq!(metadata.time_unit, Some(TimeUnit::DAY));
        assert_eq!(metadata.signal_storage_length, Some(28));
        assert_eq!(metadata.min_signal_collection_length, Some(7));
        assert_eq!(metadata.input_features.len(), FEATURE_COUNT);
        assert_eq!(FEATURES.len(), FEATURE_COUNT);
    }

    #[test]
    fn execute_model_with_input() {
        let model = PowerUserSegment::new();
        let (_, metadata, _) = fetch(&model);
        let metadata = metadata.unwrap_or_default();
        expect_valid_metadata(&metadata);

        let mut input = vec![0.0_f32; FEATURE_COUNT];
        expect_result(&model, &metadata, &input, Label::None, &["None"]);

        input[Feature::MobileMenuDownloadManager as usize] = 3.0;
        input[Feature::MobileMenuShare as usize] = 4.0;
        input[Feature::MobileMenuAllBookmarks as usize] = 4.0;
        input[Feature::MobileOmniboxVoiceSearch as usize] = 20.0;
        expect_result(&model, &metadata, &input, Label::Low, &["Low"]);

        input[Feature::MediaControlsCast as usize] = 2.0;
        input[Feature::AutofillKeyMetricsFillingAcceptanceAddress as usize] = 5.0;
        input[Feature::AndroidPhotoPickerDialogAction as usize] = 6.0;
        expect_result(&model, &metadata, &input, Label::Medium, &["Medium"]);

        input[Feature::SessionTotalDuration as usize] = 20.0 * 60.0 * 1000.0;
        input[Feature::MediaOutputStreamDuration as usize] = 60000.0;
        input[Feature::DataUseTrafficSizeUserUpstreamForegroundNotCellular as usize] = 50000.0;
        expect_result(&model, &metadata, &input, Label::High, &["High"]);

        // Invalid inputs.
        assert_eq!(execute(&model, &[]), None);
        assert_eq!(execute(&model, &[1.0, 2.0]), None);
    }

    #[test]
    fn get_config_follows_the_feature_flag() {
        let features = FeatureList::default();
        let config = PowerUserSegment::get_config(&features);
        assert!(config.is_some());
        let config = config.unwrap_or_default();
        assert!(config.auto_execute_and_cache);
        assert_eq!(config.segmentation_key, POWER_USER_KEY);
        assert_eq!(config.segmentation_uma_name, POWER_USER_UMA_NAME);
    }
}
