// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/constants.{h,cc}`.

/// The pref that stores the segmentation result.
pub const SEGMENTATION_RESULT_PREF: &str = "segmentation_platform.segmentation_result";

/// The prefs that store the results of all the clients, for multi output
/// models.
pub const SEGMENTATION_CLIENT_RESULT_PREFS: &str = "segmentation_platform.client_result_prefs";

/// The pref that stores when UKM were last allowed.
pub const SEGMENTATION_UKM_MOST_RECENT_ALLOWED_TIME_KEY: &str =
    "segmentation_platform.ukm_most_recent_allowed_time_key";

/// The last metrics collection time of the segmentation platform.
pub const SEGMENTATION_LAST_COLLECTION_TIME_PREF: &str =
    "segmentation_platform.last_collection_time";

/// The switch that ignores the valid results of earlier model executions, and
/// runs all the models again.
pub const SEGMENTATION_PLATFORM_REFRESH_RESULTS_SWITCH: &str =
    "segmentation-platform-refresh-results";

/// The switch that runs all the models at startup without any delay.
pub const SEGMENTATION_PLATFORM_DISABLE_MODEL_EXECUTION_DELAY_SWITCH: &str =
    "segmentation-platform-disable-model-execution-delay";

/// The timestamp before which all samples were compacted.
pub const SEGMENTATION_LAST_DB_COMPACTION_TIME_PREF: &str =
    "segmentation_platform.last_db_compaction_time";

/// The timestamp since which the UMA signals are stored in the SQL database.
pub const SEGMENTATION_UMA_SQL_DATABASE_START_TIME_PREF: &str =
    "segmentation_platform.uma_in_sql_start_time";
