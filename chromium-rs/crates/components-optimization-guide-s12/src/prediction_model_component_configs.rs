// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/prediction_model_component_configs.h`
//! and `.cc`.
//!
//! The C++ code reads `base::FeatureList::IsEnabled()` and the feature
//! parameter from the global feature list. Here the caller passes the
//! [`FeatureList`] to read.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use chromium_proto::wire::EnumType;
use components_autofill_s13::id_util::{generate_id_from_hash, ID_SIZE};

/// `kPredictionModelComponentDelivery`: the feature flag that controls model
/// delivery through Component Updater. Enabled by default.
pub static PREDICTION_MODEL_COMPONENT_DELIVERY: Feature = Feature {
    name: "PredictionModelComponentDelivery",
    enabled_by_default: true,
};

/// `kPredictionModelTargets`: the `targets` parameter of
/// [`PREDICTION_MODEL_COMPONENT_DELIVERY`], a comma-separated list of
/// optimization target numbers. The default is `"9,20"`.
pub static PREDICTION_MODEL_TARGETS: FeatureParam<&'static str> = FeatureParam {
    feature: &PREDICTION_MODEL_COMPONENT_DELIVERY,
    name: "targets",
    default: "9,20",
};

/// The configuration of a prediction model that is delivered through
/// Component Updater.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PredictionModelComponentConfig {
    component_name: String,
    public_key_sha256: Vec<u8>,
    component_id: String,
}

impl PredictionModelComponentConfig {
    /// Makes a configuration. The component id is generated from the public
    /// key hash.
    ///
    /// # Panics
    ///
    /// Panics if `public_key_sha256` has fewer than `ID_SIZE` bytes.
    pub fn new(name: String, public_key_sha256: Vec<u8>) -> Self {
        assert!(
            public_key_sha256.len() >= ID_SIZE,
            "the public key hash must have at least {ID_SIZE} bytes"
        );
        let component_id = generate_id_from_hash(&public_key_sha256);
        Self {
            component_name: name,
            public_key_sha256,
            component_id,
        }
    }

    /// The component name.
    pub fn component_name(&self) -> &str {
        &self.component_name
    }

    /// The SHA-256 hash of the public key of the component.
    pub fn public_key_sha256(&self) -> &[u8] {
        &self.public_key_sha256
    }

    /// The component id, generated from the public key hash.
    pub fn component_id(&self) -> &str {
        &self.component_id
    }
}

/// One supported target: its component name and public key hash.
struct ComponentConfigEntry {
    target: OptimizationTarget,
    component_name: &'static str,
    public_key_sha256: [u8; 32],
}

const GEOLOCATION_PERMISSION_PREDICTIONS_PUBLIC_KEY_SHA256: [u8; 32] = [
    0xaf, 0x54, 0x45, 0x0b, 0x34, 0x12, 0x2a, 0xfa, 0x04, 0x4b, 0xf8, 0x42, 0x19, 0x5f, 0x1c, 0xb4,
    0xcd, 0xac, 0x78, 0x1e, 0xb9, 0xdf, 0xf4, 0x51, 0x83, 0x56, 0x3f, 0x5f, 0x9a, 0x25, 0x91, 0x55,
];

const NOTIFICATION_PERMISSION_PREDICTIONS_PUBLIC_KEY_SHA256: [u8; 32] = [
    0x5c, 0xa4, 0x63, 0x5b, 0x85, 0x0a, 0xce, 0xb5, 0x2c, 0xf1, 0xe7, 0x97, 0x6f, 0x82, 0x51, 0xeb,
    0xe1, 0x95, 0x60, 0xc6, 0xd7, 0x91, 0xe6, 0x9f, 0xdc, 0x40, 0xce, 0x38, 0x30, 0xd2, 0x1a, 0x30,
];

const CLIENT_SIDE_PHISHING_PUBLIC_KEY_SHA256: [u8; 32] = [
    0xec, 0x22, 0xd3, 0x7b, 0xe4, 0xb8, 0xca, 0x40, 0x26, 0x95, 0x90, 0x8f, 0x97, 0xdd, 0xe6, 0xc1,
    0x01, 0x6e, 0x7a, 0xc3, 0x0c, 0x61, 0xa6, 0xcd, 0xa6, 0xa6, 0x95, 0xa3, 0x5a, 0xc4, 0x14, 0xe3,
];

const CLIENT_SIDE_PHISHING_IMAGE_EMBEDDER_PUBLIC_KEY_SHA256: [u8; 32] = [
    0x27, 0x95, 0x4b, 0x35, 0x18, 0x93, 0x13, 0x4e, 0x99, 0x7e, 0x3d, 0x81, 0x9d, 0x0e, 0x7f, 0x37,
    0x4f, 0x32, 0xc2, 0x3d, 0x1c, 0x4d, 0x4b, 0x2f, 0x9e, 0xb8, 0x1d, 0xff, 0xf7, 0xa1, 0xf2, 0x50,
];

const CONFIGS: [ComponentConfigEntry; 4] = [
    ComponentConfigEntry {
        target: OptimizationTarget::OPTIMIZATION_TARGET_GEOLOCATION_PERMISSION_PREDICTIONS,
        component_name: "Optimization Guide Geolocation Permission Predictions",
        public_key_sha256: GEOLOCATION_PERMISSION_PREDICTIONS_PUBLIC_KEY_SHA256,
    },
    ComponentConfigEntry {
        target: OptimizationTarget::OPTIMIZATION_TARGET_NOTIFICATION_PERMISSION_PREDICTIONS,
        component_name: "Optimization Guide Notification Permission Predictions",
        public_key_sha256: NOTIFICATION_PERMISSION_PREDICTIONS_PUBLIC_KEY_SHA256,
    },
    ComponentConfigEntry {
        target: OptimizationTarget::OPTIMIZATION_TARGET_CLIENT_SIDE_PHISHING,
        component_name: "Optimization Guide Client Side Phishing",
        public_key_sha256: CLIENT_SIDE_PHISHING_PUBLIC_KEY_SHA256,
    },
    ComponentConfigEntry {
        target: OptimizationTarget::OPTIMIZATION_TARGET_CLIENT_SIDE_PHISHING_IMAGE_EMBEDDER,
        component_name: "Optimization Guide Client Side Phishing Image Embedder",
        public_key_sha256: CLIENT_SIDE_PHISHING_IMAGE_EMBEDDER_PUBLIC_KEY_SHA256,
    },
];

/// `FindConfigEntry()`: the entry of `target`, if it is supported.
fn find_config_entry(target: OptimizationTarget) -> Option<&'static ComponentConfigEntry> {
    CONFIGS.iter().find(|entry| entry.target == target)
}

/// `ParseOptimizationTarget()`: a valid optimization target number, or `None`.
fn parse_optimization_target(target_str: &str) -> Option<OptimizationTarget> {
    let target_num: i32 = chromium_base::strings::string_to_int(target_str)?;
    let target = OptimizationTarget(target_num);
    if !target.is_valid() {
        return None;
    }
    Some(target)
}

/// `IsTargetEnabledForComponentDelivery()`.
fn is_target_enabled_for_component_delivery(
    features: &FeatureList,
    target: OptimizationTarget,
) -> bool {
    get_prediction_model_targets(features).contains(&target)
}

/// `GetPredictionModelComponentConfig()`: the configuration of `target` if it
/// is supported for Component Updater delivery, or `None` otherwise.
pub fn get_prediction_model_component_config(
    features: &FeatureList,
    target: OptimizationTarget,
) -> Option<PredictionModelComponentConfig> {
    if !is_target_enabled_for_component_delivery(features, target) {
        return None;
    }
    let entry = find_config_entry(target)?;
    Some(PredictionModelComponentConfig::new(
        entry.component_name.to_owned(),
        entry.public_key_sha256.to_vec(),
    ))
}

/// `GetPredictionModelTargets()`: all optimization targets that are
/// configured for Component Updater delivery, in the order of the table.
pub fn get_prediction_model_targets(features: &FeatureList) -> Vec<OptimizationTarget> {
    let mut targets = Vec::new();
    if !features.is_enabled(&PREDICTION_MODEL_COMPONENT_DELIVERY) {
        return targets;
    }

    let targets_param = PREDICTION_MODEL_TARGETS.get_string(features);
    if targets_param.is_empty() {
        return targets;
    }

    // `SplitStringPiece(..., TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`: the
    // pieces are trimmed, and the pieces that are empty afterwards are dropped.
    let parsed_targets: Vec<OptimizationTarget> = targets_param
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .filter_map(parse_optimization_target)
        .collect();

    for entry in &CONFIGS {
        if parsed_targets.contains(&entry.target) {
            targets.push(entry.target);
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The feature list of `ScopedFeatureList::InitAndDisableFeature`.
    fn disabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&PREDICTION_MODEL_COMPONENT_DELIVERY, false);
        features
    }

    /// The feature list of `InitAndEnableFeatureWithParameters` with `targets`.
    fn features_with_targets(targets: &str) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&PREDICTION_MODEL_COMPONENT_DELIVERY, true);
        features.set_param(&PREDICTION_MODEL_COMPONENT_DELIVERY, "targets", targets);
        features
    }

    const GEOLOCATION: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_GEOLOCATION_PERMISSION_PREDICTIONS;
    const NOTIFICATION: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_NOTIFICATION_PERMISSION_PREDICTIONS;
    const CLIENT_SIDE_PHISHING: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_CLIENT_SIDE_PHISHING;
    const IMAGE_EMBEDDER: OptimizationTarget =
        OptimizationTarget::OPTIMIZATION_TARGET_CLIENT_SIDE_PHISHING_IMAGE_EMBEDDER;

    #[test]
    fn feature_disabled() {
        let features = disabled_features();
        assert!(get_prediction_model_component_config(&features, GEOLOCATION).is_none());
        assert!(get_prediction_model_targets(&features).is_empty());
    }

    #[test]
    fn feature_enabled_with_targets() {
        let features = features_with_targets(&format!(
            "{},{},{},{}",
            GEOLOCATION.0, NOTIFICATION.0, CLIENT_SIDE_PHISHING.0, IMAGE_EMBEDDER.0
        ));

        // Test supported targets.
        let config = get_prediction_model_component_config(&features, GEOLOCATION);
        let config = config.expect("geolocation config");
        assert_eq!(
            config.component_name(),
            "Optimization Guide Geolocation Permission Predictions"
        );
        assert_eq!(config.component_id(), "kpfeefaldebcckpkaeelpiecbjfpbmle");
        // Check public key hash length.
        assert_eq!(config.public_key_sha256().len(), 32);

        let config2 = get_prediction_model_component_config(&features, NOTIFICATION);
        let config2 = config2.expect("notification config");
        assert_eq!(
            config2.component_name(),
            "Optimization Guide Notification Permission Predictions"
        );
        assert_eq!(config2.component_id(), "fmkegdflifakmolfcmpbohjhgpicfbol");

        let config3 = get_prediction_model_component_config(&features, IMAGE_EMBEDDER);
        let config3 = config3.expect("image embedder config");
        assert_eq!(
            config3.component_name(),
            "Optimization Guide Client Side Phishing Image Embedder"
        );
        assert_eq!(config3.component_id(), "chjfeldfbijdbdeojjhodnibjnaohpdh");

        // Test unsupported targets.
        assert!(get_prediction_model_component_config(
            &features,
            OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD
        )
        .is_none());
        assert!(get_prediction_model_component_config(
            &features,
            OptimizationTarget::OPTIMIZATION_TARGET_MODEL_VALIDATION
        )
        .is_none());

        // Test target list.
        let targets = get_prediction_model_targets(&features);
        assert_eq!(targets.len(), 4);
        for target in targets {
            assert!(
                get_prediction_model_component_config(&features, target).is_some(),
                "Missing config for target: {}",
                target.0
            );
        }
    }

    #[test]
    fn feature_enabled_with_single_target() {
        let features = features_with_targets(&GEOLOCATION.0.to_string());

        assert!(get_prediction_model_component_config(&features, GEOLOCATION).is_some());
        assert!(get_prediction_model_component_config(&features, NOTIFICATION).is_none());
        assert!(get_prediction_model_component_config(&features, CLIENT_SIDE_PHISHING).is_none());

        let targets = get_prediction_model_targets(&features);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0], GEOLOCATION);
    }

    #[test]
    fn feature_enabled_invalid_target() {
        let features =
            features_with_targets(&format!("999999, invalid, {}", CLIENT_SIDE_PHISHING.0));

        assert!(get_prediction_model_component_config(&features, GEOLOCATION).is_none());
        assert!(get_prediction_model_component_config(&features, CLIENT_SIDE_PHISHING).is_some());

        let targets = get_prediction_model_targets(&features);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0], CLIENT_SIDE_PHISHING);
    }

    #[test]
    fn default_targets_without_param() {
        // The default value of the parameter is "9,20".
        let mut features = FeatureList::default();
        features.set_enabled(&PREDICTION_MODEL_COMPONENT_DELIVERY, true);
        assert_eq!(
            get_prediction_model_targets(&features),
            vec![GEOLOCATION, NOTIFICATION]
        );
    }
}
