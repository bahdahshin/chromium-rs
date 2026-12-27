// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/update_client_metrics.h` and
//! `update_client_metrics.cc`.
//!
//! The C++ functions record to the global UMA system. Here each function takes
//! the [`Histograms`] to record to. The histogram names are the C++ names, and
//! the samples are the values that C++ records: booleans as 0 or 1, enums as
//! their value, times in milliseconds, and sizes in MiB.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

use crate::crx_downloader::{DownloadMetrics, Downloader};

/// `UrlFetcherResumeOutcome`. The values are persisted to logs, so they are not
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlFetcherResumeOutcome {
    FreshDownload = 0,
    Resumed206 = 1,
    Restarted200 = 2,
    RangeMismatch416 = 3,
    CachePurged = 4,
    AlreadyComplete416 = 5,
}

/// The histogram variant name for `downloader`. Empty if the downloader has no
/// token in `histograms.xml`.
fn downloader_to_variant(downloader: Downloader) -> &'static str {
    match downloader {
        Downloader::None => "",
        Downloader::UrlFetcher => "UrlFetcher",
        Downloader::Bits => "Bits",
        Downloader::BackgroundMac => "BackgroundMac",
        Downloader::DeliveryOptimization => "DeliveryOptimization",
    }
}

/// `RecordCRXDownloadTime(time, app_id)`.
pub fn record_crx_download_time(histograms: &Histograms, time: TimeDelta, app_id: &str) {
    histograms.record(
        &format!("UpdateClient.DownloadTime2.{app_id}"),
        time.in_millis(),
    );
    histograms.record("UpdateClient.DownloadTime2", time.in_millis());
}

/// `RecordCRXUnzipTime(time, app_id)`.
pub fn record_crx_unzip_time(histograms: &Histograms, time: TimeDelta, app_id: &str) {
    histograms.record(
        &format!("UpdateClient.UnzipTime.{app_id}"),
        time.in_millis(),
    );
    histograms.record("UpdateClient.UnzipTime", time.in_millis());
}

/// `RecordCupValidationResult(valid)`.
pub fn record_cup_validation_result(histograms: &Histograms, valid: bool) {
    histograms.record("UpdateClient.CupValidationResult", i64::from(valid));
}

/// `RecordCupValidationTime(time)`.
pub fn record_cup_validation_time(histograms: &Histograms, time: TimeDelta) {
    histograms.record("UpdateClient.CupValidationTime", time.in_millis());
}

/// `RecordCrxDownloadAttempt(metrics)`: the result of one attempt, by the
/// downloader that made it.
pub fn record_crx_download_attempt(histograms: &Histograms, metrics: &DownloadMetrics) {
    let variant = downloader_to_variant(metrics.downloader);
    if variant.is_empty() {
        return;
    }
    let prefix = format!("UpdateClient.CrxDownloader.{variant}");
    let success = metrics.error == 0;
    histograms.record(&format!("{prefix}.Result"), i64::from(success));
    if success {
        histograms.record(
            &format!("{prefix}.DownloadTime"),
            i64::try_from(metrics.download_time_ms).unwrap_or(i64::MAX),
        );
        return;
    }
    // The time a failed attempt took is the delay it added before the next URL
    // or the next downloader in the chain could be tried.
    histograms.record(
        &format!("{prefix}.FailureTime"),
        i64::try_from(metrics.download_time_ms).unwrap_or(i64::MAX),
    );
    // Only the Windows-style downloaders report an error that fits an enum: the
    // others report a mix of net errors, HTTP status codes and
    // CrxDownloaderError values, which are not recorded here.
    match metrics.downloader {
        Downloader::Bits | Downloader::DeliveryOptimization => {
            histograms.record(&format!("{prefix}.Error"), i64::from(metrics.error));
        }
        Downloader::None | Downloader::UrlFetcher | Downloader::BackgroundMac => {}
    }
}

/// `RecordCrxDownloadFinalDownloader(downloader)`: which downloader produced
/// the file, or `None` if every downloader failed.
pub fn record_crx_download_final_downloader(histograms: &Histograms, downloader: Downloader) {
    histograms.record(
        "UpdateClient.CrxDownloader.FinalDownloader",
        downloader.value(),
    );
}

/// `RecordUrlFetcherResumeOutcome(outcome)`.
pub fn record_url_fetcher_resume_outcome(
    histograms: &Histograms,
    outcome: UrlFetcherResumeOutcome,
) {
    histograms.record(
        "UpdateClient.UrlFetcherDownloader.ResumeOutcome",
        outcome as i64,
    );
}

/// `RecordUrlFetcherResumedBytes(resumed_bytes)`. Ignores non-positive values.
/// The sample is in MiB, rounded down, as `UmaHistogramMemoryLargeMB` records.
pub fn record_url_fetcher_resumed_bytes(histograms: &Histograms, resumed_bytes: i64) {
    if resumed_bytes <= 0 {
        return;
    }
    let mebibytes = resumed_bytes / (1024 * 1024);
    histograms.record("UpdateClient.UrlFetcherDownloader.ResumedBytes", mebibytes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_s2::gurl::GURL;

    fn metrics(downloader: Downloader, error: i32, time_ms: u64) -> DownloadMetrics {
        DownloadMetrics {
            url: GURL::default(),
            downloader,
            error,
            extra_code1: 0,
            downloaded_bytes: -1,
            total_bytes: -1,
            download_time_ms: time_ms,
        }
    }

    #[test]
    fn download_attempt_success_and_failure_are_recorded() {
        let histograms = Histograms::default();
        record_crx_download_attempt(&histograms, &metrics(Downloader::UrlFetcher, 0, 250));
        assert_eq!(
            histograms.samples("UpdateClient.CrxDownloader.UrlFetcher.Result"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("UpdateClient.CrxDownloader.UrlFetcher.DownloadTime"),
            vec![250]
        );

        record_crx_download_attempt(&histograms, &metrics(Downloader::Bits, -7, 40));
        assert_eq!(
            histograms.samples("UpdateClient.CrxDownloader.Bits.FailureTime"),
            vec![40]
        );
        assert_eq!(
            histograms.samples("UpdateClient.CrxDownloader.Bits.Error"),
            vec![-7]
        );
        // The URL fetcher does not record an error.
        record_crx_download_attempt(&histograms, &metrics(Downloader::UrlFetcher, 404, 5));
        assert!(histograms
            .samples("UpdateClient.CrxDownloader.UrlFetcher.Error")
            .is_empty());
    }

    #[test]
    fn no_downloader_records_nothing() {
        let histograms = Histograms::default();
        record_crx_download_attempt(&histograms, &metrics(Downloader::None, 0, 1));
        assert_eq!(
            histograms.total("UpdateClient.CrxDownloader.None.Result"),
            0
        );
    }

    #[test]
    fn resumed_bytes_ignore_non_positive_values() {
        let histograms = Histograms::default();
        record_url_fetcher_resumed_bytes(&histograms, 0);
        record_url_fetcher_resumed_bytes(&histograms, -5);
        assert_eq!(
            histograms.total("UpdateClient.UrlFetcherDownloader.ResumedBytes"),
            0
        );
        record_url_fetcher_resumed_bytes(&histograms, 3 * 1024 * 1024 + 1);
        assert_eq!(
            histograms.samples("UpdateClient.UrlFetcherDownloader.ResumedBytes"),
            vec![3]
        );
    }

    #[test]
    fn resume_outcome_values() {
        let histograms = Histograms::default();
        record_url_fetcher_resume_outcome(&histograms, UrlFetcherResumeOutcome::AlreadyComplete416);
        assert_eq!(
            histograms.samples("UpdateClient.UrlFetcherDownloader.ResumeOutcome"),
            vec![5]
        );
    }
}
