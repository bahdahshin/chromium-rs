// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/background_task_scheduler/task_ids.h`: the ids of the background tasks.

/// `background_task::TaskIds`. The values are the job ids of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TaskIds {
    /// `TaskIds::TEST`.
    Test = 0x00008378,
    /// `TaskIds::OMAHA_JOB_ID`.
    OmahaJobId = 0x00011684,
    /// `TaskIds::GCM_BACKGROUND_TASK_JOB_ID`.
    GcmBackgroundTaskJobId = 1,
    /// `TaskIds::NOTIFICATION_SERVICE_JOB_ID`.
    NotificationServiceJobId = 21,
    /// `TaskIds::NOTIFICATION_SERVICE_PRE_UNSUBSCRIBE_JOB_ID`.
    NotificationServicePreUnsubscribeJobId = 221,
    /// `TaskIds::WEBVIEW_MINIDUMP_UPLOADING_JOB_ID`.
    WebviewMinidumpUploadingJobId = 42,
    /// `TaskIds::CHROME_MINIDUMP_UPLOADING_JOB_ID`.
    ChromeMinidumpUploadingJobId = 43,
    /// `TaskIds::OFFLINE_PAGES_BACKGROUND_JOB_ID`.
    OfflinePagesBackgroundJobId = 77,
    /// `TaskIds::DOWNLOAD_SERVICE_JOB_ID`.
    DownloadServiceJobId = 53,
    /// `TaskIds::DOWNLOAD_CLEANUP_JOB_ID`.
    DownloadCleanupJobId = 54,
    /// `TaskIds::WEBVIEW_VARIATIONS_SEED_FETCH_JOB_ID`.
    WebviewVariationsSeedFetchJobId = 83,
    /// `TaskIds::WEBAPK_UPDATE_JOB_ID`.
    WebapkUpdateJobId = 91,
    /// `TaskIds::DEPRECATED_DOWNLOAD_RESUMPTION_JOB_ID`.
    DeprecatedDownloadResumptionJobId = 55,
    /// `TaskIds::DOWNLOAD_AUTO_RESUMPTION_JOB_ID`.
    DownloadAutoResumptionJobId = 56,
    /// `TaskIds::DOWNLOAD_LATER_JOB_ID`.
    DownloadLaterJobId = 57,
    /// `TaskIds::DOWNLOAD_AUTO_RESUMPTION_UNMETERED_JOB_ID`.
    DownloadAutoResumptionUnmeteredJobId = 58,
    /// `TaskIds::DOWNLOAD_AUTO_RESUMPTION_ANY_NETWORK_JOB_ID`.
    DownloadAutoResumptionAnyNetworkJobId = 59,
    /// `TaskIds::FEED_REFRESH_JOB_ID`.
    FeedRefreshJobId = 22,
    /// `TaskIds::DEPRECATED_COMPONENT_UPDATE_JOB_ID`.
    DeprecatedComponentUpdateJobId = 2,
    /// `TaskIds::BACKGROUND_SYNC_ONE_SHOT_JOB_ID`.
    BackgroundSyncOneShotJobId = 102,
    /// `TaskIds::NOTIFICATION_SCHEDULER_JOB_ID`.
    NotificationSchedulerJobId = 103,
    /// `TaskIds::NOTIFICATION_TRIGGER_JOB_ID`.
    NotificationTriggerJobId = 104,
    /// `TaskIds::PERIODIC_BACKGROUND_SYNC_CHROME_WAKEUP_TASK_JOB_ID`.
    PeriodicBackgroundSyncChromeWakeupTaskJobId = 105,
    /// `TaskIds::QUERY_TILE_JOB_ID`.
    QueryTileJobId = 106,
    /// `TaskIds::FEEDV2_REFRESH_JOB_ID`.
    Feedv2RefreshJobId = 107,
    /// `TaskIds::WEBVIEW_COMPONENT_UPDATE_JOB_ID`.
    WebviewComponentUpdateJobId = 110,
    /// `TaskIds::SAFETY_HUB_JOB_ID`.
    SafetyHubJobId = 112,
    /// `TaskIds::AUXILIARY_SEARCH_DONATE_JOB_ID`.
    AuxiliarySearchDonateJobId = 113,
    /// `TaskIds::CHROME_SIGNALS_REPORTING_JOB_ID`.
    ChromeSignalsReportingJobId = 114,
    /// `TaskIds::UMA_UPLOAD_JOB_ID`.
    UmaUploadJobId = 115,
    /// `TaskIds::UKM_UPLOAD_JOB_ID`.
    UkmUploadJobId = 116,
    /// `TaskIds::DEPRECATED_DWA_UPLOAD_JOB_ID`.
    DeprecatedDwaUploadJobId = 117,
    /// `TaskIds::DEPRECATED_PUMA_UPLOAD_JOB_ID`.
    DeprecatedPumaUploadJobId = 118,
    /// `TaskIds::STRUCTURED_METRICS_UPLOAD_JOB_ID`.
    StructuredMetricsUploadJobId = 119,
    /// `TaskIds::IN_APP_UPDATE_RESTART_JOB_ID`.
    InAppUpdateRestartJobId = 120,
    /// `TaskIds::GLIC_NETWORK_WARMUP_JOB_ID`.
    GlicNetworkWarmupJobId = 121,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(0x00008378, TaskIds::Test as i32);
        assert_eq!(0x00011684, TaskIds::OmahaJobId as i32);
        assert_eq!(1, TaskIds::GcmBackgroundTaskJobId as i32);
        assert_eq!(21, TaskIds::NotificationServiceJobId as i32);
        assert_eq!(221, TaskIds::NotificationServicePreUnsubscribeJobId as i32);
        assert_eq!(42, TaskIds::WebviewMinidumpUploadingJobId as i32);
    }
}
