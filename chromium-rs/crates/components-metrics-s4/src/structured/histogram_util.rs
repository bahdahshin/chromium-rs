//! Port of `components/metrics/structured/histogram_util.{h,cc}`.
//!
//! The C++ functions record into the global UMA system. Here each function
//! records into the [`Histograms`] it is given, with the histogram name and
//! sample of the C++ macro. The bucket layout of each macro is not modeled.

use chromium_base::metrics::Histograms;

/// `kExternalMetricsProducedHistogramPrefix`.
pub const EXTERNAL_METRICS_PRODUCED_HISTOGRAM_PREFIX: &str =
    "StructuredMetrics.ExternalMetricsProduced2.";

/// `kExternalMetricsDroppedHistogramPrefix`.
pub const EXTERNAL_METRICS_DROPPED_HISTOGRAM_PREFIX: &str =
    "StructuredMetrics.ExternalMetricsDropped2.";

/// `StorageManagerFlushStatus`: the status of the Storage Manager when flushing
/// a buffer to disk. The values are persisted in
/// `tools/metrics/histograms/metadata/structured_metrics/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum StorageManagerFlushStatus {
    Successful = 0,
    WriteError = 1,
    DiskFull = 2,
    EventSerializationError = 3,
    QuotaExceeded = 4,
}

/// `StorageManagerFlushStatus::kMaxValue`.
pub const STORAGE_MANAGER_FLUSH_STATUS_MAX_VALUE: StorageManagerFlushStatus =
    StorageManagerFlushStatus::QuotaExceeded;

/// `RecordStatus`: the status when an event is recorded to the Storage
/// Manager. The values are persisted in
/// `tools/metrics/histograms/metadata/structured_metrics/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum RecordStatus {
    Ok = 0,
    Flushed = 1,
    Full = 2,
    Error = 3,
}

/// `RecordStatus::kMaxValue`.
pub const RECORD_STATUS_MAX_VALUE: RecordStatus = RecordStatus::Error;

/// `LogNumEventsInUpload`: how many structured metrics events were contained
/// in a call to `ProvideCurrentSessionData`.
pub fn log_num_events_in_upload(histograms: &Histograms, num_events: i32) {
    histograms.record(
        "UMA.StructuredMetrics.NumEventsInUpload",
        i64::from(num_events),
    );
}

/// `LogNumFilesPerExternalMetricsScan`.
pub fn log_num_files_per_external_metrics_scan(histograms: &Histograms, num_files: i32) {
    histograms.record(
        "UMA.StructuredMetrics.NumFilesPerExternalMetricsScan",
        i64::from(num_files),
    );
}

/// `LogEventFileSizeKB`.
pub fn log_event_file_size_kb(histograms: &Histograms, file_size_kb: i64) {
    histograms.record("UMA.StructuredMetrics.EventFileSize", file_size_kb);
}

/// `LogUploadSizeBytes`: the uploaded size of the structured metrics.
pub fn log_upload_size_bytes(histograms: &Histograms, upload_size_bytes: i64) {
    histograms.record("StructuredMetrics.UploadSize", upload_size_bytes);
}

/// `LogExternalMetricsScanInUpload`: how many external metrics scans were
/// made for an upload. The histogram is exact-linear with 10 buckets.
pub fn log_external_metrics_scan_in_upload(histograms: &Histograms, num_scans: i32) {
    histograms.record(
        "UMA.StructuredMetrics.ExternalMetricScansPerUpload",
        i64::from(num_scans),
    );
}

/// `LogDroppedExternalMetrics`.
pub fn log_dropped_external_metrics(histograms: &Histograms, num_dropped: i32) {
    histograms.record(
        "StructuredMetrics.ExternalMetricsDropped",
        i64::from(num_dropped),
    );
}

/// `LogDroppedProjectExternalMetrics`: the histogram name includes the project.
pub fn log_dropped_project_external_metrics(
    histograms: &Histograms,
    project_name: &str,
    num_dropped: i32,
) {
    let histogram_name = format!("{EXTERNAL_METRICS_DROPPED_HISTOGRAM_PREFIX}{project_name}");
    histograms.record(&histogram_name, i64::from(num_dropped));
}

/// `LogProducedProjectExternalMetrics`: the histogram name includes the
/// project.
pub fn log_produced_project_external_metrics(
    histograms: &Histograms,
    project_name: &str,
    num_produced: i32,
) {
    let histogram_name = format!("{EXTERNAL_METRICS_PRODUCED_HISTOGRAM_PREFIX}{project_name}");
    histograms.record(&histogram_name, i64::from(num_produced));
}

/// `LogStorageManagerFlushStatus`.
pub fn log_storage_manager_flush_status(
    histograms: &Histograms,
    status: StorageManagerFlushStatus,
) {
    histograms.record("StructuredMetrics.StorageManager.Flush", status as i64);
}

/// `LogDiskQuotaExceededDelta`: the number of bytes the disk quota has been
/// exceeded by. It should be proportional to the number of buffers deleted.
pub fn log_disk_quota_exceeded_delta(histograms: &Histograms, delta_kb: i32) {
    histograms.record(
        "StructuredMetrics.StorageManager.DiskQuotaExceededDelta",
        i64::from(delta_kb),
    );
}

/// `LogFlushedBuffersAtUpload`: the number of flushed buffers when an upload
/// occurs, which is the number of buffers read for the uploaded log.
pub fn log_flushed_buffers_at_upload(histograms: &Histograms, count: i32) {
    histograms.record(
        "StructuredMetrics.StorageManager.FlushedBuffersAtUpload",
        i64::from(count),
    );
}

/// `LogMaxDiskSizeKb`: the max disk size in kb that the Storage Manager can
/// consume.
pub fn log_max_disk_size_kb(histograms: &Histograms, size_kb: i32) {
    histograms.record(
        "StructuredMetrics.StorageManager.MaxDiskSizeKB",
        i64::from(size_kb),
    );
}

/// `LogMaxMemorySizeKb`: the max memory in kb that the in-memory events can
/// consume.
pub fn log_max_memory_size_kb(histograms: &Histograms, size_kb: i32) {
    histograms.record(
        "StructuredMetrics.StorageManager.MaxMemorySizeKB",
        i64::from(size_kb),
    );
}

/// `LogStorageManagerRecordStatus`.
pub fn log_storage_manager_record_status(histograms: &Histograms, status: RecordStatus) {
    histograms.record(
        "StructuredMetrics.StorageManager.RecordStatus",
        status as i64,
    );
}
