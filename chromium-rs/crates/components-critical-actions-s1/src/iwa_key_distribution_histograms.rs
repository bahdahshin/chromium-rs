// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/key_distribution/iwa_key_distribution_histograms.h`.
//! It holds only histogram names and the enums that are recorded in them.

/// `kIwaKeyDistributionManagedUpdateAllowedHistogramName`.
pub const IWA_KEY_DISTRIBUTION_MANAGED_UPDATE_ALLOWED_HISTOGRAM_NAME: &str =
    "WebApp.Isolated.KeyDistributionComponent.ManagedUpdateAllowed";

/// `kIwaKeyDistributionManagedUpdateCheckInfoSourceHistogramName`.
pub const IWA_KEY_DISTRIBUTION_MANAGED_UPDATE_CHECK_INFO_SOURCE_HISTOGRAM_NAME: &str =
    "WebApp.Isolated.KeyDistributionComponent.ManagedUpdateCheckInfoSource";

/// `kIwaKeyDistributionManagedInstallAllowedHistogramName`.
pub const IWA_KEY_DISTRIBUTION_MANAGED_INSTALL_ALLOWED_HISTOGRAM_NAME: &str =
    "WebApp.Isolated.KeyDistributionComponent.ManagedInstallAllowed";

/// `kIwaKeyDistributionManagedInstallCheckInfoSourceHistogramName`.
pub const IWA_KEY_DISTRIBUTION_MANAGED_INSTALL_CHECK_INFO_SOURCE_HISTOGRAM_NAME: &str =
    "WebApp.Isolated.KeyDistributionComponent.ManagedInstallCheckInfoSource";

/// `web_app::KeyDistributionComponentSource`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyDistributionComponentSource {
    /// No key distribution component loaded.
    #[default]
    None = 0,
    /// Data comes from a preloaded version of the component.
    Preloaded = 1,
    /// Data comes from a downloaded up-to-date version of the component.
    Downloaded = 2,
}

impl KeyDistributionComponentSource {
    /// `KeyDistributionComponentSource::kMaxValue`.
    pub const MAX_VALUE: KeyDistributionComponentSource =
        KeyDistributionComponentSource::Downloaded;
}

/// `kIwaKeyRotationInfoSource`.
pub const IWA_KEY_ROTATION_INFO_SOURCE: &str =
    "WebApp.Isolated.KeyDistributionComponent.KeyRotationInfoSource";

/// `web_app::IwaComponentUpdateError`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IwaComponentUpdateError {
    #[default]
    StaleVersion = 0,
    FileNotFound = 1,
    ProtoParsingFailure = 2,
    MalformedBase64Key = 3,
}

impl IwaComponentUpdateError {
    /// `IwaComponentUpdateError::kMaxValue`.
    pub const MAX_VALUE: IwaComponentUpdateError = IwaComponentUpdateError::MalformedBase64Key;
}

/// `kIwaKeyDistributionComponentUpdateError`.
pub const IWA_KEY_DISTRIBUTION_COMPONENT_UPDATE_ERROR: &str =
    "WebApp.Isolated.KeyDistributionComponent.UpdateError";

/// `web_app::IwaComponentUpdateSource`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IwaComponentUpdateSource {
    /// Data comes from a preloaded version of the component.
    #[default]
    Preloaded = 0,
    /// Data comes from a downloaded up-to-date version of the component.
    Downloaded = 1,
}

impl IwaComponentUpdateSource {
    /// `IwaComponentUpdateSource::kMaxValue`.
    pub const MAX_VALUE: IwaComponentUpdateSource = IwaComponentUpdateSource::Downloaded;
}

/// `kIwaKeyDistributionComponentUpdateSource`.
pub const IWA_KEY_DISTRIBUTION_COMPONENT_UPDATE_SOURCE: &str =
    "WebApp.Isolated.KeyDistributionComponent.UpdateSource";

/// `web_app::IwaComponentBestEffortWaitOutcome`. The values are persisted to
/// logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IwaComponentBestEffortWaitOutcome {
    #[default]
    NoWaitComponentAlreadyReady = 0,
    WaitTimeoutFellBackToPreload = 1,
    WaitCompletedLoadedCachedComponent = 2,
    WaitCompletedDownloadedNewComponent = 3,
}

impl IwaComponentBestEffortWaitOutcome {
    /// `IwaComponentBestEffortWaitOutcome::kMaxValue`.
    pub const MAX_VALUE: IwaComponentBestEffortWaitOutcome =
        IwaComponentBestEffortWaitOutcome::WaitCompletedDownloadedNewComponent;
}

/// `kIwaComponentBestEffortWaitOutcome`.
pub const IWA_COMPONENT_BEST_EFFORT_WAIT_OUTCOME: &str =
    "WebApp.Isolated.KeyDistributionComponent.BestEffortWaitOutcome";
