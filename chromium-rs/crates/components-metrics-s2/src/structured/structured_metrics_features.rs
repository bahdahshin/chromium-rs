// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/structured_metrics_features.{h,cc}`.
//!
//! The C++ code reads the parameters from the global `FeatureList`. Here each
//! getter takes the [`FeatureList`] to read from.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `metrics::features::kStructuredMetrics`, which the C++ defines in
/// `components/metrics/metrics_features.cc`. Enabled by default.
pub const STRUCTURED_METRICS: Feature = Feature {
    name: "EnableStructuredMetrics",
    enabled_by_default: true,
};

/// `metrics::structured::kPhoneHubStructuredMetrics`. Enabled by default.
pub const PHONE_HUB_STRUCTURED_METRICS: Feature = Feature {
    name: "PhoneHubStructuredMetrics",
    enabled_by_default: true,
};

const LIMIT_FILES_PER_SCAN_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "file_limit",
    default: 100,
};

const FILE_SIZE_BYTE_LIMIT_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "file_byte_limit",
    default: 50000,
};

const DISALLOWED_PROJECTS_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "disabled_projects",
    default: "",
};

/// Seconds. 3 * 60, which the C++ comment says is 10 minutes.
const EXTERNAL_METRICS_COLLECTION_INTERVAL_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "external_metrics_collection_interval_in_seconds",
    default: 3 * 60,
};

const UPLOAD_CADENCE_MINUTES_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "sm_upload_cadence_minutes",
    default: 45,
};

const MAX_PROTO_KIB_SIZE_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "max_proto_size_kib",
    default: 25,
};

/// Seconds. 3 * 60, which the C++ comment says is 3 minutes.
const EVENT_BACKUP_TIME_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "event_backup_time_s",
    default: 3 * 60,
};

const MAX_BUFFER_SIZE_QUOTA_PARAM: FeatureParam<f64> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "max_buffer_size_quota",
    default: 0.0001,
};

const MAX_DISK_SIZE_QUOTA_PARAM: FeatureParam<f64> = FeatureParam {
    feature: &STRUCTURED_METRICS,
    name: "max_disk_size_quota",
    default: 0.001,
};

/// The number of files read into memory before events are discarded.
pub fn get_file_limit_per_scan(features: &FeatureList) -> i32 {
    LIMIT_FILES_PER_SCAN_PARAM.get(features)
}

/// The largest size of an event in bytes. Larger events are discarded.
pub fn get_file_size_byte_limit(features: &FeatureList) -> i32 {
    FILE_SIZE_BYTE_LIMIT_PARAM.get(features)
}

/// The upload cadence, in minutes, for the events sent to UMA.
pub fn get_upload_cadence_minutes(features: &FeatureList) -> i32 {
    UPLOAD_CADENCE_MINUTES_PARAM.get(features)
}

/// The size limit of a log, in KiB. Events are dropped once it is exceeded.
pub fn get_proto_kib_limit(features: &FeatureList) -> i32 {
    MAX_PROTO_KIB_SIZE_PARAM.get(features)
}

/// The projects that are not recorded, as the text of the parameter.
pub fn get_disabled_projects(features: &FeatureList) -> String {
    DISALLOWED_PROJECTS_PARAM.get_string(features)
}

/// The collection interval for external metrics. Defaults to 3 minutes.
pub fn get_external_metrics_collection_interval(features: &FeatureList) -> TimeDelta {
    TimeDelta::from_secs(i64::from(
        EXTERNAL_METRICS_COLLECTION_INTERVAL_PARAM.get(features),
    ))
}

/// The interval in which events are backed up to disk. Defaults to 3 minutes.
pub fn get_backup_time_delta(features: &FeatureList) -> TimeDelta {
    TimeDelta::from_secs(i64::from(EVENT_BACKUP_TIME_PARAM.get(features)))
}

/// The share of the memory that in-memory events can use.
pub fn get_max_buffer_size_ratio(features: &FeatureList) -> f64 {
    MAX_BUFFER_SIZE_QUOTA_PARAM.get(features)
}

/// The share of the writable disk space that flushed events can use.
pub fn get_max_disk_size_ratio(features: &FeatureList) -> f64 {
    MAX_DISK_SIZE_QUOTA_PARAM.get(features)
}
