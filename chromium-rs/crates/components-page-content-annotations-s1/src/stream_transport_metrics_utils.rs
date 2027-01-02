// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/metrics_utils.h`.
//!
//! The histograms go to a [`Histograms`] that the caller passes in. Each sample
//! is the value that the C++ records: enum values, 0 or 1 for booleans,
//! milliseconds for times, and the count with saturation to the `int` range for
//! the counts.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::stream_transport_common::PayloadType;

/// The sample of a count that C++ passes as `base::saturated_cast<int>`.
fn saturated_int(value: usize) -> i64 {
    i64::from(i32::try_from(value).unwrap_or(i32::MAX))
}

/// `PayloadTypeToMetricSuffix()`.
///
/// # Panics
///
/// Panics for [`PayloadType::Unspecified`], which the C++ rejects with `NOTREACHED()`.
pub fn payload_type_to_metric_suffix(payload_type: PayloadType) -> &'static str {
    match payload_type {
        PayloadType::Control => "Control",
        PayloadType::ExperimentalTriggering => "ExperimentalTriggering",
        PayloadType::Actuation => "Actuation",
        PayloadType::TaskIngress => "TaskIngress",
        PayloadType::Probe => "Probe",
        PayloadType::Unspecified => unreachable!("NOTREACHED: unspecified payload type"),
    }
}

/// `DownstreamPayloadDropReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownstreamPayloadDropReason {
    /// The wire enum was UNSPECIFIED or an unknown payload type.
    UnknownType = 0,
    /// `Any.type_url` did not match the expected URL for `payload_type`.
    TypeUrlMismatch = 1,
    /// Nothing registered a factory for this payload type. This is the steady
    /// state when the owning feature is disabled.
    NoHandler = 2,
    /// A handler exists in principle, and the payload could not be delivered: the
    /// channel was gone, the session had been destroyed, or the factory declined
    /// to build a handler. Unlike `kNoHandler`, this is always unexpected.
    DispatchFailed = 3,
}

impl DownstreamPayloadDropReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DispatchFailed;
}

/// `RecordDownstreamPayloadDropped()`.
pub fn record_downstream_payload_dropped(
    histograms: &Histograms,
    reason: DownstreamPayloadDropReason,
) {
    histograms.record("StreamTransport.Downstream.PayloadDropped", reason as i64);
}

/// `DownstreamControlCommand`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownstreamControlCommand {
    Unspecified = 0,
    CloseChannel = 1,
    CloseSession = 2,
    StartSession = 3,
    StartSessionAck = 4,
    ResendUpstream = 5,
    UpstreamUnavailable = 6,
    DownstreamUnavailable = 7,
    ReconnectSession = 8,
    ReconnectSessionAck = 9,
}

impl DownstreamControlCommand {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ReconnectSessionAck;
}

/// `RecordDownstreamControlCommand()`.
pub fn record_downstream_control_command(
    histograms: &Histograms,
    command: DownstreamControlCommand,
) {
    histograms.record("StreamTransport.Downstream.ControlCommand", command as i64);
}

/// `RecordInitIngressSource()`.
pub fn record_init_ingress_source(
    histograms: &Histograms,
    ingress_source: crate::stream_transport_common::InitIngressSource,
) {
    histograms.record("StreamTransport.InitIngressSource", ingress_source as i64);
}

/// `UpstreamReplayEvictionReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpstreamReplayEvictionReason {
    CountCap = 0,
    ByteCap = 1,
    Age = 2,
    Oversized = 3,
    Acked = 4,
}

impl UpstreamReplayEvictionReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Acked;
}

/// `RecordUpstreamReplayEviction()`.
pub fn record_upstream_replay_eviction(
    histograms: &Histograms,
    reason: UpstreamReplayEvictionReason,
) {
    histograms.record(
        "StreamTransport.UpstreamReplay.EvictionReason",
        reason as i64,
    );
}

/// `RecordUpstreamReplayBufferSize()`.
pub fn record_upstream_replay_buffer_size(histograms: &Histograms, entries: usize, bytes: usize) {
    histograms.record(
        "StreamTransport.UpstreamReplay.BufferEntries",
        saturated_int(entries),
    );
    histograms.record(
        "StreamTransport.UpstreamReplay.BufferBytes",
        saturated_int(bytes),
    );
}

/// `UpstreamReplayItemType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpstreamReplayItemType {
    Resend = 0,
    Tombstone = 1,
}

impl UpstreamReplayItemType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Tombstone;
}

/// `RecordUpstreamReplayItemDispatched()`.
pub fn record_upstream_replay_item_dispatched(
    histograms: &Histograms,
    item_type: UpstreamReplayItemType,
) {
    histograms.record(
        "StreamTransport.UpstreamReplay.DispatchedItem",
        item_type as i64,
    );
}

/// `UpstreamReplayTombstoneReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpstreamReplayTombstoneReason {
    Unspecified = 0,
    Evicted = 1,
    Oversized = 2,
    NotBuffered = 3,
    ReplayDisabled = 4,
}

impl UpstreamReplayTombstoneReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ReplayDisabled;
}

/// `RecordUpstreamReplayTombstoneReason()`.
pub fn record_upstream_replay_tombstone_reason(
    histograms: &Histograms,
    reason: UpstreamReplayTombstoneReason,
) {
    histograms.record(
        "StreamTransport.UpstreamReplay.TombstoneReason",
        reason as i64,
    );
}

/// `RecordUpstreamReplayRequestCounts()`.
pub fn record_upstream_replay_request_counts(
    histograms: &Histograms,
    resends: usize,
    tombstones: usize,
) {
    histograms.record(
        "StreamTransport.UpstreamReplay.ResendsPerRequest",
        saturated_int(resends),
    );
    histograms.record(
        "StreamTransport.UpstreamReplay.TombstonesPerRequest",
        saturated_int(tombstones),
    );
}

/// `RecordUpstreamReplayResendQueueTruncated()`.
pub fn record_upstream_replay_resend_queue_truncated(histograms: &Histograms, truncated: bool) {
    histograms.record(
        "StreamTransport.UpstreamReplay.ResendQueueTruncated",
        i64::from(truncated),
    );
}

/// `RecordUpstreamReplayResendHttpStatus()`. Only a positive status is recorded.
pub fn record_upstream_replay_resend_http_status(histograms: &Histograms, http_status_code: i32) {
    if http_status_code > 0 {
        histograms.record(
            "StreamTransport.UpstreamReplay.ResendHttpStatus",
            i64::from(http_status_code),
        );
    }
}

/// `UpstreamRequestLog`: times one upload from its start to its response.
pub struct UpstreamRequestLog {
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    histogram_suffix: &'static str,
    start_time: TimeTicks,
}

impl UpstreamRequestLog {
    /// `UpstreamRequestLog(PayloadType)`: starts the clock now.
    ///
    /// # Panics
    ///
    /// Panics for [`PayloadType::Unspecified`], as [`payload_type_to_metric_suffix`].
    pub fn new(histograms: Histograms, clock: Rc<dyn Clock>, payload_type: PayloadType) -> Self {
        let start_time = clock.now_ticks();
        Self {
            histograms,
            clock,
            histogram_suffix: payload_type_to_metric_suffix(payload_type),
            start_time,
        }
    }

    /// `RecordPayloadSize()`.
    pub fn record_payload_size(&self, size_bytes: usize) {
        self.histograms.record(
            &format!(
                "StreamTransport.Upstream.PayloadSize.{}",
                self.histogram_suffix
            ),
            saturated_int(size_bytes),
        );
    }

    /// `RecordResponse()`: the latency since the start, and the HTTP status when
    /// there is one.
    pub fn record_response(&self, http_status_code: Option<i32>) {
        let latency: TimeDelta = self.clock.now_ticks() - self.start_time;
        self.histograms.record(
            &format!(
                "StreamTransport.Upstream.UploadLatency.{}",
                self.histogram_suffix
            ),
            latency.in_millis(),
        );
        if let Some(status) = http_status_code {
            self.histograms
                .record("StreamTransport.Upstream.HttpStatus", i64::from(status));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[test]
    fn payload_type_suffixes() {
        assert_eq!(
            "Control",
            payload_type_to_metric_suffix(PayloadType::Control)
        );
        assert_eq!(
            "ExperimentalTriggering",
            payload_type_to_metric_suffix(PayloadType::ExperimentalTriggering)
        );
        assert_eq!(
            "Actuation",
            payload_type_to_metric_suffix(PayloadType::Actuation)
        );
        assert_eq!(
            "TaskIngress",
            payload_type_to_metric_suffix(PayloadType::TaskIngress)
        );
        assert_eq!("Probe", payload_type_to_metric_suffix(PayloadType::Probe));
    }

    #[test]
    #[should_panic(expected = "unspecified payload type")]
    fn unspecified_payload_type_is_not_reached() {
        let _ = payload_type_to_metric_suffix(PayloadType::Unspecified);
    }

    #[test]
    fn counts_saturate_to_int() {
        let histograms = Histograms::default();
        record_upstream_replay_buffer_size(&histograms, 3, usize::MAX);
        assert_eq!(
            vec![3],
            histograms.samples("StreamTransport.UpstreamReplay.BufferEntries")
        );
        assert_eq!(
            vec![i64::from(i32::MAX)],
            histograms.samples("StreamTransport.UpstreamReplay.BufferBytes")
        );
        record_upstream_replay_request_counts(&histograms, 2, 0);
        assert_eq!(
            vec![2],
            histograms.samples("StreamTransport.UpstreamReplay.ResendsPerRequest")
        );
        assert_eq!(
            vec![0],
            histograms.samples("StreamTransport.UpstreamReplay.TombstonesPerRequest")
        );
    }

    #[test]
    fn resend_http_status_is_recorded_only_when_positive() {
        let histograms = Histograms::default();
        record_upstream_replay_resend_http_status(&histograms, 0);
        record_upstream_replay_resend_http_status(&histograms, -1);
        assert_eq!(
            0,
            histograms.total("StreamTransport.UpstreamReplay.ResendHttpStatus")
        );
        record_upstream_replay_resend_http_status(&histograms, 503);
        assert_eq!(
            vec![503],
            histograms.samples("StreamTransport.UpstreamReplay.ResendHttpStatus")
        );
    }

    #[test]
    fn upstream_request_log_records_latency_size_and_status() {
        let histograms = Histograms::default();
        let clock = Rc::new(TestClock::default());
        let log = UpstreamRequestLog::new(histograms.clone(), clock.clone(), PayloadType::Control);
        log.record_payload_size(42);
        clock.advance(TimeDelta::from_millis(120));
        log.record_response(Some(200));
        assert_eq!(
            vec![42],
            histograms.samples("StreamTransport.Upstream.PayloadSize.Control")
        );
        assert_eq!(
            vec![120],
            histograms.samples("StreamTransport.Upstream.UploadLatency.Control")
        );
        assert_eq!(
            vec![200],
            histograms.samples("StreamTransport.Upstream.HttpStatus")
        );
    }

    #[test]
    fn upstream_request_log_without_status_skips_http_sample() {
        let histograms = Histograms::default();
        let clock = Rc::new(TestClock::default());
        let log = UpstreamRequestLog::new(histograms.clone(), clock, PayloadType::Probe);
        log.record_response(None);
        assert_eq!(
            1,
            histograms.total("StreamTransport.Upstream.UploadLatency.Probe")
        );
        assert_eq!(0, histograms.total("StreamTransport.Upstream.HttpStatus"));
    }

    #[test]
    fn enum_samples_match_the_values() {
        let histograms = Histograms::default();
        record_downstream_payload_dropped(&histograms, DownstreamPayloadDropReason::DispatchFailed);
        record_downstream_control_command(
            &histograms,
            DownstreamControlCommand::ReconnectSessionAck,
        );
        record_upstream_replay_eviction(&histograms, UpstreamReplayEvictionReason::Acked);
        record_upstream_replay_item_dispatched(&histograms, UpstreamReplayItemType::Tombstone);
        record_upstream_replay_tombstone_reason(
            &histograms,
            UpstreamReplayTombstoneReason::ReplayDisabled,
        );
        record_upstream_replay_resend_queue_truncated(&histograms, true);
        assert_eq!(
            vec![3],
            histograms.samples("StreamTransport.Downstream.PayloadDropped")
        );
        assert_eq!(
            vec![9],
            histograms.samples("StreamTransport.Downstream.ControlCommand")
        );
        assert_eq!(
            vec![4],
            histograms.samples("StreamTransport.UpstreamReplay.EvictionReason")
        );
        assert_eq!(
            vec![1],
            histograms.samples("StreamTransport.UpstreamReplay.DispatchedItem")
        );
        assert_eq!(
            vec![4],
            histograms.samples("StreamTransport.UpstreamReplay.TombstoneReason")
        );
        assert_eq!(
            vec![1],
            histograms.samples("StreamTransport.UpstreamReplay.ResendQueueTruncated")
        );
    }
}
