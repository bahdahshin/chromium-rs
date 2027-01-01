// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/chromebox_for_meetings/artemis/artemis_features.{h,cc}`.
//!
//! The feature names are the C++ identifiers without the leading `k`, as in
//! `BASE_FEATURE`. The C++ `base::FeatureList` is passed explicitly: call
//! `FeatureParam::get` with the list of the caller.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kArtemisDynamicCloudLogging`: enables dynamic cloud logging for Artemis.
pub const ARTEMIS_DYNAMIC_CLOUD_LOGGING: Feature = Feature {
    name: "ArtemisDynamicCloudLogging",
    enabled_by_default: false,
};

/// `kSupplementaryLogs`: a list of supplementary logs to collect, separated by
/// the `|` symbol. Forward slashes and periods must be %-encoded, i.e. %2F and
/// %2E, respectively.
pub const SUPPLEMENTARY_LOGS: FeatureParam<&'static str> = FeatureParam {
    feature: &ARTEMIS_DYNAMIC_CLOUD_LOGGING,
    name: "SupplementaryLogs",
    default: "",
};

/// `TelemetryVerbosity`: the verbosity level for telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelemetryVerbosity {
    Watchdog,
    Info,
    Verbose,
}

const TELEMETRY_VERBOSITY_OPTIONS: &[(&str, TelemetryVerbosity)] = &[
    ("WATCHDOG", TelemetryVerbosity::Watchdog),
    ("INFO", TelemetryVerbosity::Info),
    ("VERBOSE", TelemetryVerbosity::Verbose),
];

/// `kTelemetryVerbosity`: defaults to `Watchdog`.
pub const TELEMETRY_VERBOSITY: EnumFeatureParam<TelemetryVerbosity> = EnumFeatureParam {
    feature: &ARTEMIS_DYNAMIC_CLOUD_LOGGING,
    name: "TelemetryVerbosity",
    default: TelemetryVerbosity::Watchdog,
    options: TELEMETRY_VERBOSITY_OPTIONS,
};

/// `kArtemisConfig`: configures various fetch and upload parameters in Artemis.
pub const ARTEMIS_CONFIG: Feature = Feature {
    name: "ArtemisConfig",
    enabled_by_default: false,
};

/// `kFetchFrequency`: how often the data aggregator fetches data from each
/// source.
pub const FETCH_FREQUENCY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ARTEMIS_CONFIG,
    name: "FetchFrequency",
    default: TimeDelta::from_minutes(1),
};

/// `kLogPollFrequency`: how often each log source ingests a new batch of logs.
pub const LOG_POLL_FREQUENCY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ARTEMIS_CONFIG,
    name: "LogPollFrequency",
    default: TimeDelta::from_secs(10),
};

/// `kLogBatchSize`: the number of lines ingested in each log batch.
pub const LOG_BATCH_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &ARTEMIS_CONFIG,
    name: "LogBatchSize",
    default: 100,
};

/// `kPayloadMaxSizeBytes`: the size at which payloads are queued for upload.
pub const PAYLOAD_MAX_SIZE_BYTES: FeatureParam<usize> = FeatureParam {
    feature: &ARTEMIS_CONFIG,
    name: "PayloadMaxSizeBytes",
    default: 50 * 1000,
};

/// `kPayloadQueueMaxSize`: the max internal payload queue size. The aggregator
/// temporarily halts fetches if this size is reached.
pub const PAYLOAD_QUEUE_MAX_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &ARTEMIS_CONFIG,
    name: "PayloadQueueMaxSize",
    default: 10,
};
