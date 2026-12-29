// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/model_util.h` and
//! `model_util.cc`.
//!
//! The C++ `base::FilePath` is `std::path::PathBuf`. `GURL` is
//! [`url_s2::gurl::GURL`]. The CityHash function of `base::legacy` is a
//! third-party library, so the caller supplies it (see
//! [`get_model_cache_key_hash`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_encode;
use chromium_proto::components::optimization_guide::proto::models::{
    ModelCacheKey, ModelInfo, OptimizationTarget,
};
use chromium_proto::wire::Message;
use url_s2::gurl::GURL;

use crate::model_enums::PredictionModelStoreModelRemovalReason;

/// Returns the string that can be used to record histograms for the
/// optimization target.
///
/// These names are persisted to histograms, so don't change them. A value that
/// the enum does not name returns `"Unknown"`. The C++ reaches `NOTREACHED()`
/// for such a value and returns nothing.
pub fn get_string_name_for_optimization_target(
    optimization_target: OptimizationTarget,
) -> &'static str {
    use OptimizationTarget as T;
    match optimization_target {
        T::OPTIMIZATION_TARGET_UNKNOWN => "Unknown",
        T::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD => "PainfulPageLoad",
        T::OPTIMIZATION_TARGET_LANGUAGE_DETECTION => "LanguageDetection",
        T::OPTIMIZATION_TARGET_PAGE_TOPICS => "PageTopics",
        T::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB => "SegmentationNewTab",
        T::OPTIMIZATION_TARGET_SEGMENTATION_SHARE => "SegmentationShare",
        T::OPTIMIZATION_TARGET_SEGMENTATION_VOICE => "SegmentationVoice",
        T::OPTIMIZATION_TARGET_MODEL_VALIDATION => "ModelValidation",
        T::OPTIMIZATION_TARGET_PAGE_ENTITIES => "PageEntities",
        T::OPTIMIZATION_TARGET_NOTIFICATION_PERMISSION_PREDICTIONS => "NotificationPermissions",
        T::OPTIMIZATION_TARGET_SEGMENTATION_DUMMY => "SegmentationDummyFeature",
        T::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_START_ANDROID => {
            "SegmentationChromeStartAndroid"
        }
        T::OPTIMIZATION_TARGET_SEGMENTATION_QUERY_TILES => "SegmentationQueryTiles",
        T::OPTIMIZATION_TARGET_PAGE_VISIBILITY => "PageVisibility",
        T::OPTIMIZATION_TARGET_PAGE_TOPICS_V2 => "PageTopicsV2",
        T::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_LOW_USER_ENGAGEMENT => {
            "SegmentationChromeLowUserEngagement"
        }
        T::OPTIMIZATION_TARGET_SEGMENTATION_FEED_USER => "SegmentationFeedUser",
        T::OPTIMIZATION_TARGET_CONTEXTUAL_PAGE_ACTION_PRICE_TRACKING => {
            "ContextualPageActionPriceTracking"
        }
        T::OPTIMIZATION_TARGET_TEXT_CLASSIFIER => "TextClassifier",
        T::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER => "SegmentationShoppingUser",
        T::OPTIMIZATION_TARGET_GEOLOCATION_PERMISSION_PREDICTIONS => "GeolocationPermissions",
        T::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_START_ANDROID_V2 => {
            "SegmentationChromeStartAndroidV2"
        }
        T::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER => "SegmentationSearchUser",
        T::OPTIMIZATION_TARGET_OMNIBOX_ON_DEVICE_TAIL_SUGGEST => "OmniboxOnDeviceTailSuggest",
        T::OPTIMIZATION_TARGET_CLIENT_SIDE_PHISHING => "ClientSidePhishing",
        T::OPTIMIZATION_TARGET_OMNIBOX_URL_SCORING => "OmniboxUrlScoring",
        T::OPTIMIZATION_TARGET_SEGMENTATION_DEVICE_SWITCHER => "SegmentationDeviceSwitcher",
        T::OPTIMIZATION_TARGET_SEGMENTATION_ADAPTIVE_TOOLBAR => "SegmentationAdaptiveToolbar",
        T::OPTIMIZATION_TARGET_SEGMENTATION_TABLET_PRODUCTIVITY_USER => {
            "SegmentationTabletProductivityUser"
        }
        T::OPTIMIZATION_TARGET_CLIENT_SIDE_PHISHING_IMAGE_EMBEDDER => {
            "ClientSidePhishingImageEmbedder"
        }
        T::OPTIMIZATION_TARGET_NEW_TAB_PAGE_HISTORY_CLUSTERS_MODULE_RANKING => {
            "NewTabPageHistoryClustersModuleRanking"
        }
        T::OPTIMIZATION_TARGET_WEB_APP_INSTALLATION_PROMO => "WebAppInstallationPromo",
        T::OPTIMIZATION_TARGET_TEXT_EMBEDDER => "TextEmbedder",
        T::OPTIMIZATION_TARGET_VISUAL_SEARCH_CLASSIFICATION => "VisualSearchClassification",
        T::OPTIMIZATION_TARGET_SEGMENTATION_BOTTOM_TOOLBAR => "SegmentationBottomToolbar",
        T::OPTIMIZATION_TARGET_AUTOFILL_FIELD_CLASSIFICATION => "AutofillFieldTypeClassification",
        T::OPTIMIZATION_TARGET_SEGMENTATION_IOS_MODULE_RANKER => "SegmentationIosModuleRanker",
        T::OPTIMIZATION_TARGET_SEGMENTATION_DESKTOP_NTP_MODULE => "SegmentationDesktopNtpModule",
        T::DEPRECATED_OPTIMIZATION_TARGET_PRELOADING_HEURISTICS => "PreloadingHeuristics",
        T::OPTIMIZATION_TARGET_TEXT_SAFETY => "TextSafety",
        T::OPTIMIZATION_TARGET_SEGMENTATION_ANDROID_HOME_MODULE_RANKER => {
            "SegmentationAndroidHomeModuleRanker"
        }
        T::OPTIMIZATION_TARGET_PASSAGE_EMBEDDER => "PassageEmbedder",
        T::OPTIMIZATION_TARGET_PHRASE_SEGMENTATION => "PhraseSegmentation",
        T::OPTIMIZATION_TARGET_SEGMENTATION_COMPOSE_PROMOTION => "SegmentationComposePromotion",
        T::OPTIMIZATION_TARGET_URL_VISIT_RESUMPTION_RANKER => "URLVisitResumptionRanker",
        T::OPTIMIZATION_TARGET_CAMERA_BACKGROUND_SEGMENTATION => "CameraBackgroundSegmentation",
        T::OPTIMIZATION_TARGET_SEGMENTATION_METRICS_CLUSTERING => "SegmentationMetricsClustering",
        T::OPTIMIZATION_TARGET_PASSWORD_MANAGER_FORM_CLASSIFICATION => {
            "PasswordManagerFormClassification"
        }
        T::OPTIMIZATION_TARGET_NOTIFICATION_CONTENT_DETECTION => "NotificationContentDetection",
        T::OPTIMIZATION_TARGET_EXPERIMENTAL_EMBEDDER => "ExperimentalEmbedder",
        T::OPTIMIZATION_TARGET_SEGMENTATION_FEDCM_USER => "SegmentationFedCmUser",
        T::OPTIMIZATION_TARGET_GEOLOCATION_IMAGE_PERMISSION_RELEVANCE => "GeolocationPermissionsV3",
        T::OPTIMIZATION_TARGET_NOTIFICATION_IMAGE_PERMISSION_RELEVANCE => {
            "NotificationPermissionsV3"
        }
        T::OPTIMIZATION_TARGET_SEGMENTATION_IOS_DEFAULT_BROWSER_PROMO => {
            "SegmentationIosDefaultBrowserPromo"
        }
        T::OPTIMIZATION_TARGET_EDU_CLASSIFIER => "EduClassifier",
        T::OPTIMIZATION_TARGET_PERMISSIONS_AIV4_GEOLOCATION_DESKTOP => {
            "PermissionsAiv4GeolocationDesktop"
        }
        T::OPTIMIZATION_TARGET_PERMISSIONS_AIV4_NOTIFICATIONS_DESKTOP => {
            "PermissionsAiv4NotificationsDesktop"
        }
        T::OPTIMIZATION_TARGET_PERMISSIONS_AIV4_GEOLOCATION_ANDROID => {
            "PermissionsAiv4GeolocationAndroid"
        }
        T::OPTIMIZATION_TARGET_PERMISSIONS_AIV4_NOTIFICATIONS_ANDROID => {
            "PermissionsAiv4NotificationsAndroid"
        }
        T::OPTIMIZATION_TARGET_GENERALIZED_SAFETY => "GeneralizedSafety",
        T::OPTIMIZATION_TARGET_WEBRTC_NEURAL_RESIDUAL_ECHO_ESTIMATOR => {
            "WebRTCNeuralResidualEchoEstimator"
        }
        T::OPTIMIZATION_TARGET_WEBRTC_VOICE_ISOLATION_DENOISER => "WebRTCVoiceIsolationDenoiser",
        T::OPTIMIZATION_TARGET_CONTEXTUAL_TASKS_TAB_RELEVANCE => "ContextualTasksTabRelevance",
        T::OPTIMIZATION_TARGET_CONTEXTUAL_TASKS_MULTI_TURN_TAB_RELEVANCE => {
            "ContextualTasksMultiTurnTabRelevance"
        }
        T::OPTIMIZATION_TARGET_SHOPPING_CLASSIFIER => "ShoppingClassifier",
        T::OPTIMIZATION_TARGET_TRAVEL_CLASSIFIER => "TravelClassifier",
        _ => "Unknown",
    }
}

/// `StringToFilePath`: the path in `str_path`, or `None` if it is empty.
pub fn string_to_file_path(str_path: &str) -> Option<PathBuf> {
    if str_path.is_empty() {
        return None;
    }
    Some(PathBuf::from(str_path))
}

/// `FilePathToString`: the path as a string. A path that is not UTF-8 is
/// converted with replacement characters.
pub fn file_path_to_string(file_path: &Path) -> String {
    file_path.to_string_lossy().into_owned()
}

/// `GetBaseFileNameForModels`: the file name of the model.
pub fn get_base_file_name_for_models() -> PathBuf {
    PathBuf::from("model.tflite")
}

/// `GetBaseFileNameForModelInfo`: the file name of the model info.
pub fn get_base_file_name_for_model_info() -> PathBuf {
    PathBuf::from("model-info.pb")
}

/// `GetModelFilePaths`: all the model file paths for `model_info` in
/// `base_model_dir`.
///
/// An additional file with an absolute path is used as it is, for backward
/// compatibility with versions up to 127. Additional files with an empty path
/// are skipped.
pub fn get_model_file_paths(model_info: &ModelInfo, base_model_dir: &Path) -> Vec<PathBuf> {
    let mut model_file_paths = Vec::new();
    model_file_paths.push(base_model_dir.join(get_base_file_name_for_models()));
    model_file_paths.push(base_model_dir.join(get_base_file_name_for_model_info()));
    for additional_file in &model_info.additional_files {
        let Some(additional_filepath) = string_to_file_path(additional_file.file_path()) else {
            continue;
        };
        if !additional_filepath.is_absolute() {
            model_file_paths.push(base_model_dir.join(additional_filepath));
        } else {
            model_file_paths.push(additional_filepath);
        }
    }
    model_file_paths
}

/// `CheckAllPathsExist`: whether every path in `file_paths_to_check` exists.
pub fn check_all_paths_exist(file_paths_to_check: &[PathBuf]) -> bool {
    file_paths_to_check.iter().all(|path| path.exists())
}

/// `ConvertToRelativePath`: the path of `child` relative to `parent`. For
/// example, with `child="/foo/bar/baz/abc.txt"` and `parent="/foo/bar/"`, this
/// returns `baz/abc.txt`.
///
/// The C++ checks that `parent` is an absolute parent of `child` with DCHECKs.
/// Those are `debug_assert!`s here.
pub fn convert_to_relative_path(parent: &Path, child: &Path) -> PathBuf {
    debug_assert!(parent.is_absolute());
    debug_assert!(child.is_absolute());
    debug_assert!(child.starts_with(parent));
    let parent_components: Vec<Component<'_>> = parent.components().collect();
    let child_components: Vec<Component<'_>> = child.components().collect();
    let mut relative_path = PathBuf::new();
    for component in child_components.iter().skip(parent_components.len()) {
        relative_path.push(component.as_os_str());
    }
    relative_path
}

/// `GetModelCacheKeyHash`: the hash of `model_cache_key`, as a hex string that
/// can be used as a key in a persistent dict or as a file name.
///
/// `city_hash64` is `base::legacy::CityHash64`, a third-party hash that the
/// caller supplies. The serialized key is passed to it.
pub fn get_model_cache_key_hash(
    model_cache_key: &ModelCacheKey,
    city_hash64: impl Fn(&[u8]) -> u64,
) -> String {
    let bytes = model_cache_key.encode();
    let hash = city_hash64(&bytes);
    // Hex encoding and not base64, since it is used in file names.
    hex_encode(&hash.to_ne_bytes())
}

/// `RecordPredictionModelStoreModelRemovalVersionHistogram`: records the
/// general histogram and the histogram for `optimization_target`.
pub fn record_prediction_model_store_model_removal_version_histogram(
    histograms: &Histograms,
    optimization_target: OptimizationTarget,
    model_removal_reason: PredictionModelStoreModelRemovalReason,
) {
    histograms.record(
        "OptimizationGuide.PredictionModelStore.ModelRemovalReason",
        model_removal_reason.as_sample(),
    );
    let name = format!(
        "OptimizationGuide.PredictionModelStore.ModelRemovalReason.{}",
        get_string_name_for_optimization_target(optimization_target)
    );
    histograms.record(&name, model_removal_reason.as_sample());
}

/// `IsPredictionModelVersionInKillSwitch`: whether the model for `opt_target`
/// with `model_version` is in `killswitch_model_versions`.
pub fn is_prediction_model_version_in_kill_switch(
    killswitch_model_versions: &BTreeMap<OptimizationTarget, BTreeSet<i64>>,
    opt_target: OptimizationTarget,
    model_version: i64,
) -> bool {
    killswitch_model_versions
        .get(&opt_target)
        .is_some_and(|versions| versions.contains(&model_version))
}

/// `ParseModelInfoFromFile`: the model info parsed from `model_info_path`, or
/// `None` if the file cannot be read or does not parse.
///
/// The C++ DCHECKs that the parsed info has a version and an optimization
/// target. Those are `debug_assert!`s here.
pub fn parse_model_info_from_file(model_info_path: &Path) -> Option<ModelInfo> {
    let binary_model_info = std::fs::read(model_info_path).ok()?;
    let model_info = ModelInfo::decode(&binary_model_info).ok()?;
    debug_assert!(model_info.has_version());
    debug_assert!(model_info.has_optimization_target());
    Some(model_info)
}

/// `IsValidModelDownloadURL`: whether `url` is a valid HTTPS URL.
pub fn is_valid_model_download_url(url: &GURL) -> bool {
    url.is_valid() && url.scheme_is(b"https")
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::optimization_guide::proto::models::ModelCacheKey;

    use super::*;

    fn create_model_cache_key(locale: &str) -> ModelCacheKey {
        ModelCacheKey {
            locale: Some(locale.to_owned()),
            ..Default::default()
        }
    }

    /// A stand-in for CityHash64, used only by these tests. It is FNV-1a, so
    /// the tests check the serialization and the hex form, not the value.
    fn fnv1a(data: &[u8]) -> u64 {
        data.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    #[test]
    fn model_cache_key_hash() {
        assert_eq!(
            get_model_cache_key_hash(&create_model_cache_key("en-US"), fnv1a),
            get_model_cache_key_hash(&create_model_cache_key("en-US"), fnv1a)
        );
        assert_ne!(
            get_model_cache_key_hash(&create_model_cache_key("en-US"), fnv1a),
            get_model_cache_key_hash(&create_model_cache_key("en-UK"), fnv1a)
        );
        assert!(
            get_model_cache_key_hash(&create_model_cache_key("en-US"), fnv1a)
                .bytes()
                .all(|ch| ch.is_ascii_hexdigit())
        );
    }

    #[test]
    fn prediction_model_version_in_kill_switch() {
        let mut test_killswitch_model_versions = BTreeMap::new();
        test_killswitch_model_versions.insert(
            OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
            BTreeSet::from([1, 3]),
        );
        test_killswitch_model_versions.insert(
            OptimizationTarget::OPTIMIZATION_TARGET_MODEL_VALIDATION,
            BTreeSet::from([5]),
        );
        assert!(!is_prediction_model_version_in_kill_switch(
            &BTreeMap::new(),
            OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
            1
        ));
        assert!(is_prediction_model_version_in_kill_switch(
            &test_killswitch_model_versions,
            OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
            1
        ));
        assert!(is_prediction_model_version_in_kill_switch(
            &test_killswitch_model_versions,
            OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
            3
        ));
        assert!(is_prediction_model_version_in_kill_switch(
            &test_killswitch_model_versions,
            OptimizationTarget::OPTIMIZATION_TARGET_MODEL_VALIDATION,
            5
        ));
        assert!(!is_prediction_model_version_in_kill_switch(
            &test_killswitch_model_versions,
            OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
            2
        ));
        assert!(!is_prediction_model_version_in_kill_switch(
            &test_killswitch_model_versions,
            OptimizationTarget::OPTIMIZATION_TARGET_MODEL_VALIDATION,
            1
        ));
        assert!(!is_prediction_model_version_in_kill_switch(
            &test_killswitch_model_versions,
            OptimizationTarget::OPTIMIZATION_TARGET_PAGE_TOPICS,
            1
        ));
    }

    #[test]
    fn is_valid_model_download_url_cases() {
        let check = |spec: &str| is_valid_model_download_url(&url_parse_s1::gurl(spec));
        assert!(check("https://example.com/model.crx3"));
        assert!(!check("http://example.com/model.crx3"));
        assert!(!check("file:///tmp/model.crx3"));
        assert!(!check("data:text/plain,model"));
        assert!(!check("blob:https://example.com/model-id"));
        assert!(!check(
            "filesystem:https://example.com/temporary/model.crx3"
        ));
        assert!(!check("wss://example.com/model.crx3"));
        assert!(!check("https://"));
        assert!(!is_valid_model_download_url(&GURL::default()));
    }

    #[test]
    fn optimization_target_names() {
        assert_eq!(
            "TravelClassifier",
            get_string_name_for_optimization_target(
                OptimizationTarget::OPTIMIZATION_TARGET_TRAVEL_CLASSIFIER
            )
        );
    }
}
