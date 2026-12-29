// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/metrics.{h,cc}`: the UMA enums and the
//! functions that record them.
//!
//! The `base::UmaHistogramEnumeration` calls are [`Histograms::record`] calls on
//! the `Histograms` the caller passes in. The enum values are recorded as their
//! discriminants.

use chromium_base::metrics::Histograms;

/// The result of importing a seed during first run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRunSeedImportResult {
    Success = 0,
    FailNoCallback = 1,
    FailNoFirstRunSeed = 2,
    FailStoreFailed = 3,
    FailInvalidResponseDate = 4,
    SkippedSeedAlreadyStored = 5,
}

impl FirstRunSeedImportResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SkippedSeedAlreadyStored;
}

/// The result of attempting to load a variations seed during startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadSeedResult {
    Success = 0,
    Empty = 1,
    // kCorrupt = 2 is deprecated.
    InvalidSignature = 3,
    CorruptBase64 = 4,
    CorruptProtobuf = 5,
    CorruptGzip = 6,
    LoadTimedOut = 7,
    LoadInterrupted = 8,
    LoadOtherFailure = 9,
    ExceedsUncompressedSizeLimit = 10,
    ErrorReadingFile = 11,
    SeedInfoParseToProtoError = 12,
    ZstdContentSizeError = 13,
    CorruptZstd = 14,
    FileNotFound = 15,
}

impl LoadSeedResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FileNotFound;
}

/// The result of attempting to store a variations seed received from the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreSeedResult {
    Success = 0,
    // kFailedEmpty = 1 is deprecated.
    FailedParse = 2,
    FailedSignature = 3,
    FailedGzip = 4,
    // kDeltaCount = 5 is deprecated.
    FailedDeltaReadSeed = 6,
    FailedDeltaApply = 7,
    FailedDeltaStore = 8,
    FailedUngzip = 9,
    FailedEmptyGzipContents = 10,
    FailedUnsupportedSeedFormat = 11,
    // The following count the types of seeds that the store saw. They share the
    // histogram with the results above.
    GzipDeltaCount = 12,
    NonGzipDeltaCount = 13,
    GzipFullCount = 14,
    NonGzipFullCount = 15,
    /// The uncompressed size of the seed exceeded the limit.
    UncompressedSizeLimitExceeded = 16,
}

impl StoreSeedResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UncompressedSizeLimitExceeded;
}

/// The result of updating the date associated with an existing stored seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateSeedDateResult {
    NoOldDate = 0,
    NewDateIsOlder = 1,
    SameDay = 2,
    NewDay = 3,
    /// The response did not provide a trusted server date. Takes precedence over
    /// `NoOldDate`.
    NoNewDate = 4,
}

impl UpdateSeedDateResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoNewDate;
}

/// The result of verifying a variation seed's signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifySignatureResult {
    MissingSignature = 0,
    DecodeFailed = 1,
    // kInvalidPublicKey = 2 is no longer used.
    InvalidSeedSignature = 3,
    ValidSignature = 4,
    LegacyKeyDistrusted = 5,
}

impl VerifySignatureResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::LegacyKeyDistrusted;
}

/// The result of attempting to prepare runtime mutable changes from a new seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareRuntimeMutableChangesResult {
    /// Reserved for the default value. Not recorded.
    Unknown = 0,
    Success = 1,
    SimulatedGroupIsNull = 2,
    SimulatedGroupNotFound = 3,
    // kNotStrictKillswitch = 4, kNotStartsActive = 5 are deprecated.
    NotPermanentConsistency = 6,
    AlreadyApplied = 7,
    NonRuntimeMutableFeature = 8,
    FeatureOverriddenFromCommandLine = 9,
    FeaturesNotControlledBySameTrial = 10,
    ControllingTrialHasOtherFeatures = 11,
    TrialNameCollision = 12,
    ControllingTrialNotFound = 13,
    // kPrepareFeatureStateUpdateFailed = 14 is deprecated.
    RuntimeExperimentHasGoogleWebId = 15,
    OverriddenTrialHasGoogleWebId = 16,
    // kRuntimeExperimentHasParams = 17 is deprecated.
    FeatureBothEnabledAndDisabled = 18,
    InvalidActivationType = 19,
    LowAnonymityStudy = 20,
    ControllingTrialIsOverridden = 21,
}

impl PrepareRuntimeMutableChangesResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ControllingTrialIsOverridden;
}

/// Describes instance manipulations applied to data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstanceManipulations {
    pub gzip_compressed: bool,
    pub delta_compressed: bool,
}

/// Records the result of importing a seed during first run.
pub fn record_first_run_seed_import_result(
    histograms: &Histograms,
    result: FirstRunSeedImportResult,
) {
    histograms.record("Variations.FirstRunResult", result as i64);
}

/// Records the result of attempting to load the latest variations seed on startup.
pub fn record_load_seed_result(histograms: &Histograms, state: LoadSeedResult) {
    histograms.record("Variations.SeedLoadResult", state as i64);
}

/// Records the result of attempting to load the safe variations seed on startup.
pub fn record_load_safe_seed_result(histograms: &Histograms, state: LoadSeedResult) {
    histograms.record("Variations.SafeMode.LoadSafeSeed.Result", state as i64);
}

/// Records the result of attempting to store a variations seed received from the
/// server.
pub fn record_store_seed_result(histograms: &Histograms, result: StoreSeedResult) {
    histograms.record("Variations.SeedStoreResult", result as i64);
}

/// Records the result of attempting to store a seed as the safe seed.
pub fn record_store_safe_seed_result(histograms: &Histograms, result: StoreSeedResult) {
    histograms.record("Variations.SafeMode.StoreSafeSeed.Result", result as i64);
}

/// Reports to UMA that the seed format specified by the server is unsupported.
pub fn report_unsupported_seed_format_error(histograms: &Histograms) {
    record_store_seed_result(histograms, StoreSeedResult::FailedUnsupportedSeedFormat);
}

/// Records the instance manipulations a seed was received with.
pub fn record_seed_instance_manipulations(histograms: &Histograms, im: InstanceManipulations) {
    if im.delta_compressed && im.gzip_compressed {
        record_store_seed_result(histograms, StoreSeedResult::GzipDeltaCount);
    } else if im.delta_compressed {
        record_store_seed_result(histograms, StoreSeedResult::NonGzipDeltaCount);
    } else if im.gzip_compressed {
        record_store_seed_result(histograms, StoreSeedResult::GzipFullCount);
    } else {
        record_store_seed_result(histograms, StoreSeedResult::NonGzipFullCount);
    }
}
