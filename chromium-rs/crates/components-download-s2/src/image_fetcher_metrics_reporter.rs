// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/image_fetcher/core/image_fetcher_metrics_reporter.h` and
//! `image_fetcher_metrics_reporter.cc`.
//!
//! Every `UMA_HISTOGRAM_*` call of the C++ records into a `Histograms` that the
//! caller passes in, with the same name and the value that C++ records. Time
//! samples are milliseconds. The bucket layout of each histogram is not kept:
//! `Histograms` records the raw samples.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeTicks};

use crate::image_store_types::CacheOption;
use crate::system_clock::{now_ticks, now_time};

/// `ImageFetcherCacheResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ImageFetcherCacheResult {
    DataStoreInitializationSucceeded = 0,
    DataStoreInitializationFailed = 1,
    DataStoreReadSucceeded = 2,
    DataStoreReadNotFound = 3,
    DataStoreReadFailed = 4,
    DataStoreWriteSucceeded = 5,
    DataStoreWriteFailed = 6,
    DataStoreDeleteSucceeded = 7,
    DataStoreDeleteFailed = 8,
    MetadataStoreInitializationSucceeded = 9,
    MetadataStoreInitializationFailed = 10,
    MetadataStoreReadSucceeded = 11,
    MetadataStoreReadMiss = 12,
    MetadataStoreReadFailed = 13,
    MetadataStoreUpdateSucceeded = 14,
    MetadataStoreUpdateFailed = 15,
}

/// `ImageFetcherEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ImageFetcherEvent {
    ImageRequest = 0,
    CacheHit = 1,
    CacheMiss = 2,
    CacheDecodingError = 3,
    TranscodingError = 4,
    TotalFailure = 5,
    CacheStartupEvictionStarted = 6,
    CacheStartupEvictionFinished = 7,
    JavaInMemoryCacheHit = 8,
    JavaDiskCacheHit = 9,
    ImageQueuedForTranscodingDecoded = 10,
    ImageQueuedForTranscodingStoredBack = 11,
    LoadImageMetadata = 12,
    CacheDataStoreInitializationFailed = 13,
    CacheMetadataStoreInitializationFailed = 14,
}

/// `ImageFetcherMetricsReporter::kCachedImageFetcherInternalUmaClientName`.
pub const CACHED_IMAGE_FETCHER_INTERNAL_UMA_CLIENT_NAME: &str = "Internal";

const MAX_REPORT_TIME_MS: i64 = 10 * 1000;

const EVENTS_HISTOGRAM: &str = "ImageFetcher.Events";
const EVENTS_CLIENT_HISTOGRAM: &str = "ImageFetcher.Events2";
const IMAGE_LOAD_FROM_CACHE_HISTOGRAM: &str = "ImageFetcher.ImageLoadFromCacheTime";
const IMAGE_LOAD_FROM_CACHE_JAVA_HISTOGRAM: &str = "ImageFetcher.ImageLoadFromCacheTimeJava";
const TOTAL_FETCH_FROM_NATIVE_TIME_JAVA_HISTOGRAM: &str =
    "ImageFetcher.ImageLoadFromNativeTimeJava";
const IMAGE_LOAD_FROM_NETWORK_HISTOGRAM: &str = "ImageFetcher.ImageLoadFromNetworkTime";
const IMAGE_LOAD_FROM_NETWORK_AFTER_CACHE_HIT_HISTOGRAM: &str =
    "ImageFetcher.ImageLoadFromNetworkAfterCacheHit";
const TIME_SINCE_LAST_LRU_EVICTION_HISTOGRAM: &str = "ImageFetcher.TimeSinceLastCacheLRUEviction";
const LOAD_IMAGE_METADATA: &str = "ImageFetcher.LoadImageMetadata";
const NETWORK_REQUEST_STATUS_CODES: &str = "ImageFetcher.RequestStatusCode";
const IMAGE_CACHE_SIZE: &str = "ImageFetcher.CacheSize";
const IMAGE_CACHE_METADATA_COUNT: &str = "ImageFetcher.CacheMetadataCount";
const CACHE_RESULT_HISTOGRAM: &str = "ImageFetcher.CacheResult";

/// The bucket count that the C++ time histograms use (one every 20 ms). Kept
/// for the layout of the histograms, which `Histograms` does not record.
pub const TIME_HISTOGRAM_BUCKET_COUNT: i64 = MAX_REPORT_TIME_MS / 20;

/// `ImageFetcherMetricsReporter`. The C++ class has only static functions, so
/// this is a namespace for them.
pub struct ImageFetcherMetricsReporter;

fn append_suffix(cache_option: CacheOption, name: &mut String) {
    match cache_option {
        CacheOption::BestEffort => name.push_str(".BestEffort"),
        CacheOption::HoldUntilExpired => name.push_str(".HoldUntilExpired"),
    }
}

/// `GetTimeHistogram(name, client)`, which records the sample under the name
/// with the client suffix.
fn record_client_time(histograms: &Histograms, histogram_name: &str, client_name: &str, ms: i64) {
    histograms.record(&format!("{histogram_name}.{client_name}"), ms);
}

impl ImageFetcherMetricsReporter {
    /// Reports cache events, used by `CachedImageFetcher` and composing classes.
    pub fn report_event(histograms: &Histograms, client_name: &str, event: ImageFetcherEvent) {
        debug_assert!(!client_name.is_empty());
        histograms.record(EVENTS_HISTOGRAM, event as i64);
        histograms.record(
            &format!("{EVENTS_CLIENT_HISTOGRAM}.{client_name}"),
            event as i64,
        );
    }

    /// Reports one completed backing-store operation.
    pub fn report_cache_result(histograms: &Histograms, result: ImageFetcherCacheResult) {
        histograms.record(CACHE_RESULT_HISTOGRAM, result as i64);
    }

    /// Reports the time it takes to load an image from the cache in native code.
    pub fn report_image_load_from_cache_time(
        histograms: &Histograms,
        client_name: &str,
        start_time: TimeTicks,
    ) {
        debug_assert!(!client_name.is_empty());
        let time_delta = now_ticks() - start_time;
        histograms.record(IMAGE_LOAD_FROM_CACHE_HISTOGRAM, time_delta.in_millis());
        record_client_time(
            histograms,
            IMAGE_LOAD_FROM_CACHE_HISTOGRAM,
            client_name,
            time_delta.in_millis(),
        );
    }

    /// Reports the time it takes to load an image from the cache in Java code.
    pub fn report_image_load_from_cache_time_java(
        histograms: &Histograms,
        client_name: &str,
        start_time: Time,
    ) {
        debug_assert!(!client_name.is_empty());
        let time_delta = now_time() - start_time;
        histograms.record(IMAGE_LOAD_FROM_CACHE_JAVA_HISTOGRAM, time_delta.in_millis());
        record_client_time(
            histograms,
            IMAGE_LOAD_FROM_CACHE_JAVA_HISTOGRAM,
            client_name,
            time_delta.in_millis(),
        );
    }

    /// Reports the time it takes to load an image from native code, as seen by
    /// Java.
    pub fn report_total_fetch_from_native_time_java(
        histograms: &Histograms,
        client_name: &str,
        start_time: Time,
    ) {
        debug_assert!(!client_name.is_empty());
        let time_delta = now_time() - start_time;
        histograms.record(
            TOTAL_FETCH_FROM_NATIVE_TIME_JAVA_HISTOGRAM,
            time_delta.in_millis(),
        );
        record_client_time(
            histograms,
            TOTAL_FETCH_FROM_NATIVE_TIME_JAVA_HISTOGRAM,
            client_name,
            time_delta.in_millis(),
        );
    }

    /// Reports the time it takes to load an image from the network.
    pub fn report_image_load_from_network_time(
        histograms: &Histograms,
        client_name: &str,
        start_time: TimeTicks,
    ) {
        debug_assert!(!client_name.is_empty());
        let time_delta = now_ticks() - start_time;
        histograms.record(IMAGE_LOAD_FROM_NETWORK_HISTOGRAM, time_delta.in_millis());
        record_client_time(
            histograms,
            IMAGE_LOAD_FROM_NETWORK_HISTOGRAM,
            client_name,
            time_delta.in_millis(),
        );
    }

    /// Reports the time it takes to load an image from the network after a
    /// cache hit.
    pub fn report_image_load_from_network_after_cache_hit(
        histograms: &Histograms,
        client_name: &str,
        start_time: TimeTicks,
    ) {
        debug_assert!(!client_name.is_empty());
        let time_delta = now_ticks() - start_time;
        histograms.record(
            IMAGE_LOAD_FROM_NETWORK_AFTER_CACHE_HIT_HISTOGRAM,
            time_delta.in_millis(),
        );
        record_client_time(
            histograms,
            IMAGE_LOAD_FROM_NETWORK_AFTER_CACHE_HIT_HISTOGRAM,
            client_name,
            time_delta.in_millis(),
        );
    }

    /// Reports the time between cache evictions.
    pub fn report_time_since_last_cache_lru_eviction(histograms: &Histograms, start_time: Time) {
        let time_delta = now_time() - start_time;
        histograms.record(
            TIME_SINCE_LAST_LRU_EVICTION_HISTOGRAM,
            time_delta.in_millis(),
        );
    }

    /// Reports the time it takes to load metadata.
    pub fn report_load_image_metadata(histograms: &Histograms, start_time: TimeTicks) {
        let time_delta = now_ticks() - start_time;
        histograms.record(LOAD_IMAGE_METADATA, time_delta.in_millis());
    }

    /// Reports the network error of the network fetch.
    pub fn report_request_status_code(histograms: &Histograms, client_name: &str, code: i32) {
        debug_assert!(!client_name.is_empty());
        histograms.record(NETWORK_REQUEST_STATUS_CODES, i64::from(code));
        histograms.record(
            &format!("{NETWORK_REQUEST_STATUS_CODES}.{client_name}"),
            i64::from(code),
        );
    }

    /// Reports the total cache size and the number of metadata entries for a
    /// given `CacheOption`.
    pub fn report_cache_status(
        histograms: &Histograms,
        cache_option: CacheOption,
        total_bytes: usize,
        metadata_count: i32,
    ) {
        let mut cache_size_name = IMAGE_CACHE_SIZE.to_owned();
        append_suffix(cache_option, &mut cache_size_name);
        // `saturated_cast<int>`.
        let total_size_kb = i32::try_from(total_bytes / 1024).unwrap_or(i32::MAX);
        histograms.record(&cache_size_name, i64::from(total_size_kb));

        let mut metadata_count_name = IMAGE_CACHE_METADATA_COUNT.to_owned();
        append_suffix(cache_option, &mut metadata_count_name);
        histograms.record(&metadata_count_name, i64::from(metadata_count));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// `base::Time()`, the null time.
    fn null_time() -> Time {
        Time::from_origin(TimeDelta::ZERO)
    }

    #[test]
    fn cache_result_values_match_cpp() {
        assert_eq!(
            ImageFetcherCacheResult::MetadataStoreUpdateFailed as i32,
            15
        );
        assert_eq!(
            ImageFetcherEvent::CacheMetadataStoreInitializationFailed as i32,
            14
        );
    }

    #[test]
    fn cache_suffixes_are_appended() {
        let mut name = String::from("x");
        append_suffix(CacheOption::BestEffort, &mut name);
        assert_eq!(name, "x.BestEffort");
        let mut name = String::from("x");
        append_suffix(CacheOption::HoldUntilExpired, &mut name);
        assert_eq!(name, "x.HoldUntilExpired");
    }

    #[test]
    fn report_event_records_both_histograms() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_event(
            &histograms,
            "Client",
            ImageFetcherEvent::CacheHit,
        );
        assert_eq!(histograms.count(EVENTS_HISTOGRAM, 1), 1);
        assert_eq!(histograms.count("ImageFetcher.Events2.Client", 1), 1);
    }

    #[test]
    fn report_cache_result_records_value() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_cache_result(
            &histograms,
            ImageFetcherCacheResult::DataStoreReadNotFound,
        );
        assert_eq!(histograms.samples(CACHE_RESULT_HISTOGRAM), vec![3]);
    }

    #[test]
    fn report_request_status_code_records_global_and_client() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_request_status_code(&histograms, "C", -201);
        assert_eq!(histograms.samples(NETWORK_REQUEST_STATUS_CODES), vec![-201]);
        assert_eq!(
            histograms.samples("ImageFetcher.RequestStatusCode.C"),
            vec![-201]
        );
    }

    #[test]
    fn report_cache_status_records_size_in_kilobytes_and_count() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_cache_status(
            &histograms,
            CacheOption::BestEffort,
            5 * 1024 + 7,
            42,
        );
        assert_eq!(
            histograms.samples("ImageFetcher.CacheSize.BestEffort"),
            vec![5]
        );
        assert_eq!(
            histograms.samples("ImageFetcher.CacheMetadataCount.BestEffort"),
            vec![42]
        );
    }

    const UMA_CLIENT_NAME: &str = "foo";
    const UMA_CLIENT_NAME_OTHER: &str = "bar";

    fn with_mock_clock() -> chromium_base::time::TestClock {
        let clock = chromium_base::time::TestClock::default();
        crate::system_clock::set_test_clock(Some(clock.clone()));
        clock
    }

    #[test]
    fn report_cache_result() {
        let histograms = Histograms::default();
        let results = [
            ImageFetcherCacheResult::DataStoreInitializationSucceeded,
            ImageFetcherCacheResult::DataStoreInitializationFailed,
            ImageFetcherCacheResult::DataStoreReadSucceeded,
            ImageFetcherCacheResult::DataStoreReadNotFound,
            ImageFetcherCacheResult::DataStoreReadFailed,
            ImageFetcherCacheResult::DataStoreWriteSucceeded,
            ImageFetcherCacheResult::DataStoreWriteFailed,
            ImageFetcherCacheResult::DataStoreDeleteSucceeded,
            ImageFetcherCacheResult::DataStoreDeleteFailed,
            ImageFetcherCacheResult::MetadataStoreInitializationSucceeded,
            ImageFetcherCacheResult::MetadataStoreInitializationFailed,
            ImageFetcherCacheResult::MetadataStoreReadSucceeded,
            ImageFetcherCacheResult::MetadataStoreReadMiss,
            ImageFetcherCacheResult::MetadataStoreReadFailed,
            ImageFetcherCacheResult::MetadataStoreUpdateSucceeded,
            ImageFetcherCacheResult::MetadataStoreUpdateFailed,
        ];
        for result in results {
            ImageFetcherMetricsReporter::report_cache_result(&histograms, result);
            assert_eq!(
                histograms.count("ImageFetcher.CacheResult", result as i64),
                1
            );
        }
        assert_eq!(histograms.total("ImageFetcher.CacheResult"), 16);
    }

    #[test]
    fn test_report_event() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_event(
            &histograms,
            UMA_CLIENT_NAME,
            ImageFetcherEvent::CacheHit,
        );
        ImageFetcherMetricsReporter::report_event(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            ImageFetcherEvent::CacheHit,
        );
        let hit = ImageFetcherEvent::CacheHit as i64;
        assert_eq!(histograms.count("ImageFetcher.Events", hit), 2);
        assert_eq!(histograms.count("ImageFetcher.Events2.foo", hit), 1);
        assert_eq!(histograms.count("ImageFetcher.Events2.bar", hit), 1);
    }

    #[test]
    fn test_report_image_load_from_cache_time() {
        let clock = with_mock_clock();
        let histograms = Histograms::default();
        let start_time = now_ticks_for_test();
        clock.advance(TimeDelta::from_millis(200));
        ImageFetcherMetricsReporter::report_image_load_from_cache_time(
            &histograms,
            UMA_CLIENT_NAME,
            start_time,
        );
        clock.advance(TimeDelta::from_millis(300));
        ImageFetcherMetricsReporter::report_image_load_from_cache_time(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            start_time,
        );
        let name = "ImageFetcher.ImageLoadFromCacheTime";
        assert_eq!(histograms.count(name, 200), 1);
        assert_eq!(histograms.count(name, 500), 1);
        assert_eq!(histograms.total(name), 2);
        assert_eq!(histograms.samples(&format!("{name}.foo")), vec![200]);
        assert_eq!(histograms.samples(&format!("{name}.bar")), vec![500]);
        crate::system_clock::set_test_clock(None);
    }

    #[test]
    fn test_report_image_load_from_cache_time_java() {
        let _clock = with_mock_clock();
        let histograms = Histograms::default();
        let name = "ImageFetcher.ImageLoadFromCacheTimeJava";
        ImageFetcherMetricsReporter::report_image_load_from_cache_time_java(
            &histograms,
            UMA_CLIENT_NAME,
            null_time(),
        );
        ImageFetcherMetricsReporter::report_image_load_from_cache_time_java(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            null_time(),
        );
        assert_eq!(histograms.total(name), 2);
        assert_eq!(histograms.total(&format!("{name}.foo")), 1);
        assert_eq!(histograms.total(&format!("{name}.bar")), 1);
        crate::system_clock::set_test_clock(None);
    }

    #[test]
    fn test_report_total_fetch_from_native_time_java() {
        let _clock = with_mock_clock();
        let histograms = Histograms::default();
        let name = "ImageFetcher.ImageLoadFromNativeTimeJava";
        ImageFetcherMetricsReporter::report_total_fetch_from_native_time_java(
            &histograms,
            UMA_CLIENT_NAME,
            null_time(),
        );
        ImageFetcherMetricsReporter::report_total_fetch_from_native_time_java(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            null_time(),
        );
        assert_eq!(histograms.total(name), 2);
        assert_eq!(histograms.total(&format!("{name}.foo")), 1);
        assert_eq!(histograms.total(&format!("{name}.bar")), 1);
        crate::system_clock::set_test_clock(None);
    }

    #[test]
    fn test_report_image_load_from_network_time() {
        let clock = with_mock_clock();
        let histograms = Histograms::default();
        let start_time = now_ticks_for_test();
        clock.advance(TimeDelta::from_millis(200));
        ImageFetcherMetricsReporter::report_image_load_from_network_time(
            &histograms,
            UMA_CLIENT_NAME,
            start_time,
        );
        clock.advance(TimeDelta::from_millis(300));
        ImageFetcherMetricsReporter::report_image_load_from_network_time(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            start_time,
        );
        let name = "ImageFetcher.ImageLoadFromNetworkTime";
        assert_eq!(histograms.count(name, 200), 1);
        assert_eq!(histograms.count(name, 500), 1);
        assert_eq!(histograms.total(name), 2);
        assert_eq!(histograms.samples(&format!("{name}.foo")), vec![200]);
        assert_eq!(histograms.samples(&format!("{name}.bar")), vec![500]);
        crate::system_clock::set_test_clock(None);
    }

    #[test]
    fn test_report_image_load_from_network_after_cache_hit() {
        let clock = with_mock_clock();
        let histograms = Histograms::default();
        let start_time = now_ticks_for_test();
        clock.advance(TimeDelta::from_millis(200));
        ImageFetcherMetricsReporter::report_image_load_from_network_after_cache_hit(
            &histograms,
            UMA_CLIENT_NAME,
            start_time,
        );
        clock.advance(TimeDelta::from_millis(300));
        ImageFetcherMetricsReporter::report_image_load_from_network_after_cache_hit(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            start_time,
        );
        let name = "ImageFetcher.ImageLoadFromNetworkAfterCacheHit";
        assert_eq!(histograms.count(name, 200), 1);
        assert_eq!(histograms.count(name, 500), 1);
        assert_eq!(histograms.total(name), 2);
        assert_eq!(histograms.samples(&format!("{name}.foo")), vec![200]);
        assert_eq!(histograms.samples(&format!("{name}.bar")), vec![500]);
        crate::system_clock::set_test_clock(None);
    }

    #[test]
    fn test_report_time_since_last_cache_lru_eviction() {
        let _clock = with_mock_clock();
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_time_since_last_cache_lru_eviction(
            &histograms,
            null_time(),
        );
        assert_eq!(
            histograms.total("ImageFetcher.TimeSinceLastCacheLRUEviction"),
            1
        );
        crate::system_clock::set_test_clock(None);
    }

    #[test]
    fn test_report_response_status_code() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_request_status_code(
            &histograms,
            UMA_CLIENT_NAME_OTHER,
            200,
        );
        assert_eq!(histograms.total("ImageFetcher.RequestStatusCode"), 1);
    }

    #[test]
    fn report_cache_status_hold_until_expired() {
        let histograms = Histograms::default();
        ImageFetcherMetricsReporter::report_cache_status(
            &histograms,
            CacheOption::HoldUntilExpired,
            1024 * 1024,
            10,
        );
        assert_eq!(
            histograms.count("ImageFetcher.CacheSize.HoldUntilExpired", 1024),
            1
        );
        assert_eq!(
            histograms.count("ImageFetcher.CacheMetadataCount.HoldUntilExpired", 10),
            1
        );
    }

    fn now_ticks_for_test() -> TimeTicks {
        crate::system_clock::now_ticks()
    }
}
