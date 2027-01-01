// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cache_storage/cache_storage_histogram_utils.h` and
//! `.cc`.
//!
//! The histograms of the Cache Storage scheduler and of the storage errors. The
//! samples are recorded with the `Histograms` that the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::third_party::blink::public::mojom::cache_storage::cache_storage::CacheStorageError;

use crate::cache_storage_scheduler_types::{CacheStorageSchedulerClient, CacheStorageSchedulerOp};

/// `ErrorStorageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ErrorStorageType {
    DidCreateNullCache = 0,
    DeleteCacheFailed = 1,
    MatchBackendClosed = 2,
    MatchAllBackendClosed = 3,
    WriteSideDataBackendClosed = 4,
    BatchBackendClosed = 5,
    BatchInvalidSpace = 6,
    BatchDidGetUsageAndQuotaInvalidSpace = 7,
    BatchDidGetUsageAndQuotaUndefinedOp = 8,
    KeysBackendClosed = 9,
    QueryCacheBackendClosed = 10,
    QueryCacheFilterEntryFailed = 11,
    QueryCacheDidReadMetadataNullBlobContext = 12,
    StorageMatchAllBackendClosed = 13,
    WriteSideDataImplBackendClosed = 14,
    PutImplBackendClosed = 15,
    PutDidDeleteEntryBackendClosed = 16,
    MetadataSerializationFailed = 17,
    PutDidWriteHeadersWrongBytes = 18,
    PutDidWriteBlobToCacheFailed = 19,
    DeleteImplBackendClosed = 20,
    KeysImplBackendClosed = 21,
    CreateBackendDidCreateFailed = 22,
    StorageGetAllMatchedEntriesBackendClosed = 23,
    StorageHandleNull = 24,
    WriteSideDataDidWriteMetadataWrongBytes = 25,
    DefaultBucketError = 26,
}
impl ErrorStorageType {
    /// `ErrorStorageType::kMaxValue`.
    pub const MAX_VALUE: Self = Self::DefaultBucketError;
}

/// `CacheStorageSchedulerUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CacheStorageSchedulerUma {
    OperationDuration = 0,
    QueueDuration = 1,
    QueueLength = 2,
}

/// The histogram that `MakeErrorStorage` records the error type in.
pub const ERROR_STORAGE_TYPE_HISTOGRAM: &str = "ServiceWorkerCache.ErrorStorageType";

/// `MakeErrorStorage`: records `error_type` and returns `kErrorStorage`.
pub fn make_error_storage(
    histograms: &Histograms,
    error_type: ErrorStorageType,
) -> CacheStorageError {
    histograms.record(ERROR_STORAGE_TYPE_HISTOGRAM, error_type as i64);
    CacheStorageError::kErrorStorage
}

/// `UMAToName`: the name of the measurement, with a leading dot.
fn uma_to_name(uma_type: CacheStorageSchedulerUma) -> &'static str {
    match uma_type {
        CacheStorageSchedulerUma::OperationDuration => ".OperationDuration2",
        CacheStorageSchedulerUma::QueueDuration => ".QueueDuration2",
        CacheStorageSchedulerUma::QueueLength => ".QueueLength",
    }
}

/// `ClientToName`: the name of the client, with a leading dot.
fn client_to_name(client_type: CacheStorageSchedulerClient) -> &'static str {
    match client_type {
        CacheStorageSchedulerClient::Cache => ".Cache",
        CacheStorageSchedulerClient::Storage => ".CacheStorage",
    }
}

/// `ShouldRecordOpUMA`: the test operation is not recorded.
fn should_record_op_uma(op_type: CacheStorageSchedulerOp) -> bool {
    op_type != CacheStorageSchedulerOp::Test
}

/// `OpToName`: the name of the operation, with a leading dot.
///
/// # Panics
///
/// For the test operation, which [`should_record_op_uma`] excludes, as the
/// `NOTREACHED` of the C++ does.
fn op_to_name(op_type: CacheStorageSchedulerOp) -> &'static str {
    match op_type {
        CacheStorageSchedulerOp::Delete => ".Delete",
        CacheStorageSchedulerOp::GetAllMatched => ".GetAllMatched",
        CacheStorageSchedulerOp::Has => ".Has",
        CacheStorageSchedulerOp::Init => ".Init",
        CacheStorageSchedulerOp::Keys => ".Keys",
        CacheStorageSchedulerOp::Match => ".Match",
        CacheStorageSchedulerOp::MatchAll => ".MatchAll",
        CacheStorageSchedulerOp::Open => ".Open",
        CacheStorageSchedulerOp::Put => ".Put",
        CacheStorageSchedulerOp::Size => ".Size",
        CacheStorageSchedulerOp::Test => unreachable!("the test operation is not recorded"),
        CacheStorageSchedulerOp::WriteIndex => ".WriteIndex",
        CacheStorageSchedulerOp::WriteSideData => ".WriteSideData",
    }
}

/// `GetClientHistogramName`: "ServiceWorkerCache" and the client, then
/// ".Scheduler" and the measurement.
fn get_client_histogram_name(
    uma_type: CacheStorageSchedulerUma,
    client_type: CacheStorageSchedulerClient,
) -> String {
    format!(
        "ServiceWorkerCache{}.Scheduler{}",
        client_to_name(client_type),
        uma_to_name(uma_type)
    )
}

/// `RecordCacheStorageSchedulerUMA(uma_type, client_type, int value)`: the
/// queue length.
///
/// # Panics
///
/// When `uma_type` is not `QueueLength`, as the `CHECK` of the C++ does.
pub fn record_cache_storage_scheduler_uma_count(
    histograms: &Histograms,
    uma_type: CacheStorageSchedulerUma,
    client_type: CacheStorageSchedulerClient,
    value: i32,
) {
    assert!(
        uma_type == CacheStorageSchedulerUma::QueueLength,
        "only the queue length is recorded as a count"
    );
    let histogram_name = get_client_histogram_name(uma_type, client_type);
    histograms.record(&histogram_name, i64::from(value));
}

/// `RecordCacheStorageSchedulerUMA(uma_type, client_type, op_type, TimeDelta)`.
/// The time is recorded in milliseconds.
///
/// # Panics
///
/// When `uma_type` is neither `OperationDuration` nor `QueueDuration`, as the
/// `CHECK` of the C++ does.
pub fn record_cache_storage_scheduler_uma_time(
    histograms: &Histograms,
    uma_type: CacheStorageSchedulerUma,
    client_type: CacheStorageSchedulerClient,
    op_type: CacheStorageSchedulerOp,
    value: TimeDelta,
) {
    assert!(
        uma_type == CacheStorageSchedulerUma::OperationDuration
            || uma_type == CacheStorageSchedulerUma::QueueDuration,
        "only the durations are recorded with an operation"
    );
    if !should_record_op_uma(op_type) {
        return;
    }
    let mut histogram_name = get_client_histogram_name(uma_type, client_type);
    histogram_name.push_str(op_to_name(op_type));
    histograms.record(&histogram_name, value.in_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_error_is_recorded_and_returned() {
        let histograms = Histograms::default();
        let error = make_error_storage(&histograms, ErrorStorageType::DefaultBucketError);
        assert!(matches!(error, CacheStorageError::kErrorStorage));
        assert_eq!(
            histograms.samples("ServiceWorkerCache.ErrorStorageType"),
            vec![26]
        );
    }

    #[test]
    fn queue_length_is_a_count_per_client() {
        let histograms = Histograms::default();
        record_cache_storage_scheduler_uma_count(
            &histograms,
            CacheStorageSchedulerUma::QueueLength,
            CacheStorageSchedulerClient::Cache,
            5,
        );
        assert_eq!(
            histograms.samples("ServiceWorkerCache.Cache.Scheduler.QueueLength"),
            vec![5]
        );
    }

    #[test]
    #[should_panic]
    fn only_the_queue_length_is_a_count() {
        let histograms = Histograms::default();
        record_cache_storage_scheduler_uma_count(
            &histograms,
            CacheStorageSchedulerUma::QueueDuration,
            CacheStorageSchedulerClient::Cache,
            5,
        );
    }

    #[test]
    fn durations_are_recorded_in_milliseconds_per_operation() {
        let histograms = Histograms::default();
        record_cache_storage_scheduler_uma_time(
            &histograms,
            CacheStorageSchedulerUma::QueueDuration,
            CacheStorageSchedulerClient::Storage,
            CacheStorageSchedulerOp::Match,
            TimeDelta::from_millis(1500),
        );
        assert_eq!(
            histograms.samples("ServiceWorkerCache.CacheStorage.Scheduler.QueueDuration2.Match"),
            vec![1500]
        );
    }

    #[test]
    fn the_test_operation_is_not_recorded() {
        let histograms = Histograms::default();
        record_cache_storage_scheduler_uma_time(
            &histograms,
            CacheStorageSchedulerUma::OperationDuration,
            CacheStorageSchedulerClient::Cache,
            CacheStorageSchedulerOp::Test,
            TimeDelta::from_millis(10),
        );
        assert_eq!(
            histograms.total("ServiceWorkerCache.Cache.Scheduler.OperationDuration2.Test"),
            0
        );
    }
}
