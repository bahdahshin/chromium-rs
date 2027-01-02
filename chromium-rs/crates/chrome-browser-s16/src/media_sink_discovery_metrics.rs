// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/router/discovery/media_sink_discovery_metrics.{h,cc}`.
//!
//! The histograms are thread-local, as in the other ports of `metrics`. Read
//! them with [`histograms()`]. `UMA_HISTOGRAM_COUNTS_100` puts counts above 100
//! in the last bucket, so those samples are recorded as 100.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// `MediaRouterChannelConnectResults`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaRouterChannelConnectResults {
    Failure = 0,
    Success = 1,
}

impl MediaRouterChannelConnectResults {
    /// `TOTAL_COUNT`.
    pub const TOTAL_COUNT: i64 = 2;
}

/// `MediaRouterChannelError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaRouterChannelError {
    Unknown = 0,
    Authentication = 1,
    Connect = 2,
    GeneralCertificate = 3,
    CertificateTiming = 4,
    Network = 5,
    ConnectTimeout = 6,
    PingTimeout = 7,
}

impl MediaRouterChannelError {
    /// `TOTAL_COUNT`.
    pub const TOTAL_COUNT: i64 = 8;
}

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histogram samples that this thread has recorded. The clone shares the
/// same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// `UMA_HISTOGRAM_COUNTS_100`: samples above 100 go in the last bucket.
fn record_counts_100(name: &str, sample: usize) {
    record(name, i64::try_from(sample.min(100)).unwrap_or(100));
}

/// `base::DefaultClock`: the system time and a monotonic tick clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `DeviceCountMetrics`: the part that records the counts at most once an hour.
pub struct DeviceCountMetrics {
    device_count_metrics_record_time: Time,
    clock: Rc<dyn Clock>,
}

impl Default for DeviceCountMetrics {
    fn default() -> Self {
        Self {
            device_count_metrics_record_time: Time::default(),
            clock: Rc::new(DefaultClock),
        }
    }
}

impl DeviceCountMetrics {
    /// `kDeviceCountMetricThresholdMins`.
    const THRESHOLD: TimeDelta = TimeDelta::from_minutes(60);

    /// `RecordDeviceCountsIfNeeded`. Calls `record_device_counts` if the last
    /// record was more than one hour ago. Returns whether it was called.
    pub fn record_device_counts_if_needed(
        &mut self,
        available_device_count: usize,
        known_device_count: usize,
        record_device_counts: impl FnOnce(usize, usize),
    ) -> bool {
        let now = self.clock.now();
        if now - self.device_count_metrics_record_time < Self::THRESHOLD {
            return false;
        }
        record_device_counts(available_device_count, known_device_count);
        self.device_count_metrics_record_time = now;
        true
    }

    /// `SetClockForTest`.
    pub fn set_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.clock = clock;
    }
}

/// `DialDeviceCountMetrics`.
#[derive(Default)]
pub struct DialDeviceCountMetrics {
    base: DeviceCountMetrics,
}

impl DialDeviceCountMetrics {
    /// `kHistogramDialAvailableDeviceCount`.
    pub const HISTOGRAM_DIAL_AVAILABLE_DEVICE_COUNT: &'static str =
        "MediaRouter.Dial.AvailableDevicesCount";
    /// `kHistogramDialKnownDeviceCount`.
    pub const HISTOGRAM_DIAL_KNOWN_DEVICE_COUNT: &'static str =
        "MediaRouter.Dial.KnownDevicesCount";

    pub fn set_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.base.set_clock_for_test(clock);
    }

    /// `RecordDeviceCountsIfNeeded`.
    pub fn record_device_counts_if_needed(&mut self, available: usize, known: usize) -> bool {
        self.base
            .record_device_counts_if_needed(available, known, Self::record_device_counts)
    }

    /// `RecordDeviceCounts`.
    pub fn record_device_counts(available: usize, known: usize) {
        record_counts_100(Self::HISTOGRAM_DIAL_AVAILABLE_DEVICE_COUNT, available);
        record_counts_100(Self::HISTOGRAM_DIAL_KNOWN_DEVICE_COUNT, known);
    }
}

/// `CastDeviceCountMetrics`.
#[derive(Default)]
pub struct CastDeviceCountMetrics {
    base: DeviceCountMetrics,
}

/// `CastDeviceCountMetrics::SinkSource`. Its values are the UMA enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SinkSource {
    NetworkCache = 0,
    Mdns = 1,
    Dial = 2,
    ConnectionRetry = 3,
    /// Device was first discovered via mDNS, then by DIAL.
    MdnsDial = 4,
    /// Device was first discovered via DIAL, then by mDNS.
    DialMdns = 5,
    ConnectionRetryOnError = 6,
    AccessCode = 7,
}

impl SinkSource {
    /// `kTotalCount`.
    pub const TOTAL_COUNT: i64 = 8;
}

impl CastDeviceCountMetrics {
    /// `kHistogramCastKnownDeviceCount`.
    pub const HISTOGRAM_CAST_KNOWN_DEVICE_COUNT: &'static str =
        "MediaRouter.Cast.Discovery.KnownDevicesCount";
    /// `kHistogramCastConnectedDeviceCount`.
    pub const HISTOGRAM_CAST_CONNECTED_DEVICE_COUNT: &'static str =
        "MediaRouter.Cast.Discovery.ConnectedDevicesCount";
    /// `kHistogramCastDiscoverySinkSource`.
    pub const HISTOGRAM_CAST_DISCOVERY_SINK_SOURCE: &'static str =
        "MediaRouter.Cast.Discovery.SinkSource";

    pub fn set_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.base.set_clock_for_test(clock);
    }

    /// `RecordDeviceCountsIfNeeded`.
    pub fn record_device_counts_if_needed(&mut self, available: usize, known: usize) -> bool {
        self.base
            .record_device_counts_if_needed(available, known, Self::record_device_counts)
    }

    /// `RecordDeviceCounts`.
    pub fn record_device_counts(available: usize, known: usize) {
        record_counts_100(Self::HISTOGRAM_CAST_CONNECTED_DEVICE_COUNT, available);
        record_counts_100(Self::HISTOGRAM_CAST_KNOWN_DEVICE_COUNT, known);
    }

    /// `RecordCastSinkDiscoverySource`.
    pub fn record_cast_sink_discovery_source(&self, sink_source: SinkSource) {
        record(
            Self::HISTOGRAM_CAST_DISCOVERY_SINK_SOURCE,
            sink_source as i64,
        );
    }
}

/// `CastAnalytics`: static recording functions.
pub struct CastAnalytics;

impl CastAnalytics {
    /// `kHistogramCastChannelConnectResult`.
    pub const HISTOGRAM_CAST_CHANNEL_CONNECT_RESULT: &'static str =
        "MediaRouter.Cast.Channel.ConnectResult";
    /// `kHistogramCastChannelError`.
    pub const HISTOGRAM_CAST_CHANNEL_ERROR: &'static str = "MediaRouter.Cast.Channel.Error";
    /// `kHistogramCastMdnsChannelOpenSuccess`.
    pub const HISTOGRAM_CAST_MDNS_CHANNEL_OPEN_SUCCESS: &'static str =
        "MediaRouter.Cast.Mdns.Channel.Open_Success";
    /// `kHistogramCastMdnsChannelOpenFailure`.
    pub const HISTOGRAM_CAST_MDNS_CHANNEL_OPEN_FAILURE: &'static str =
        "MediaRouter.Cast.Mdns.Channel.Open_Failure";

    /// `RecordCastChannelConnectResult`.
    pub fn record_cast_channel_connect_result(result: MediaRouterChannelConnectResults) {
        record(Self::HISTOGRAM_CAST_CHANNEL_CONNECT_RESULT, result as i64);
    }

    /// `RecordDeviceChannelError`.
    pub fn record_device_channel_error(channel_error: MediaRouterChannelError) {
        record(Self::HISTOGRAM_CAST_CHANNEL_ERROR, channel_error as i64);
    }

    /// `RecordDeviceChannelOpenDuration`. UMA_HISTOGRAM_TIMES records milliseconds.
    pub fn record_device_channel_open_duration(success: bool, duration: TimeDelta) {
        let name = if success {
            Self::HISTOGRAM_CAST_MDNS_CHANNEL_OPEN_SUCCESS
        } else {
            Self::HISTOGRAM_CAST_MDNS_CHANNEL_OPEN_FAILURE
        };
        record(name, duration.in_millis());
    }
}

/// `WiredDisplayDeviceCountMetrics`.
#[derive(Default)]
pub struct WiredDisplayDeviceCountMetrics {
    base: DeviceCountMetrics,
}

impl WiredDisplayDeviceCountMetrics {
    /// `kHistogramWiredDisplayDeviceCount`.
    pub const HISTOGRAM_WIRED_DISPLAY_DEVICE_COUNT: &'static str =
        "MediaRouter.WiredDisplay.AvailableDevicesCount";

    pub fn set_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.base.set_clock_for_test(clock);
    }

    /// `RecordDeviceCountsIfNeeded`.
    pub fn record_device_counts_if_needed(&mut self, available: usize, known: usize) -> bool {
        self.base
            .record_device_counts_if_needed(available, known, Self::record_device_counts)
    }

    /// `RecordDeviceCounts`: only the available count, since for wired
    /// displays all the known displays are available.
    fn record_device_counts(available: usize, _known: usize) {
        record_counts_100(Self::HISTOGRAM_WIRED_DISPLAY_DEVICE_COUNT, available);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn samples(name: &str) -> Vec<i64> {
        histograms().samples(name)
    }

    #[test]
    fn dial_device_counts_are_recorded_once_an_hour() {
        let mut metrics = DialDeviceCountMetrics::default();
        let clock = TestClock::default();
        metrics.set_clock_for_test(Rc::new(clock.clone()));
        assert!(samples(DialDeviceCountMetrics::HISTOGRAM_DIAL_AVAILABLE_DEVICE_COUNT).is_empty());

        assert!(metrics.record_device_counts_if_needed(6, 10));
        assert!(!metrics.record_device_counts_if_needed(7, 10));
        assert_eq!(
            samples(DialDeviceCountMetrics::HISTOGRAM_DIAL_AVAILABLE_DEVICE_COUNT),
            vec![6]
        );
        assert_eq!(
            samples(DialDeviceCountMetrics::HISTOGRAM_DIAL_KNOWN_DEVICE_COUNT),
            vec![10]
        );

        clock.advance(TimeDelta::from_hours(2));
        assert!(metrics.record_device_counts_if_needed(7, 10));
        assert_eq!(
            samples(DialDeviceCountMetrics::HISTOGRAM_DIAL_AVAILABLE_DEVICE_COUNT),
            vec![6, 7]
        );
        assert_eq!(
            samples(DialDeviceCountMetrics::HISTOGRAM_DIAL_KNOWN_DEVICE_COUNT),
            vec![10, 10]
        );
    }

    #[test]
    fn cast_device_counts_are_recorded_once_an_hour() {
        let mut metrics = CastDeviceCountMetrics::default();
        let clock = TestClock::default();
        metrics.set_clock_for_test(Rc::new(clock.clone()));

        assert!(metrics.record_device_counts_if_needed(6, 10));
        assert!(!metrics.record_device_counts_if_needed(7, 10));
        assert_eq!(
            samples(CastDeviceCountMetrics::HISTOGRAM_CAST_CONNECTED_DEVICE_COUNT),
            vec![6]
        );
        assert_eq!(
            samples(CastDeviceCountMetrics::HISTOGRAM_CAST_KNOWN_DEVICE_COUNT),
            vec![10]
        );

        clock.advance(TimeDelta::from_hours(2));
        assert!(metrics.record_device_counts_if_needed(7, 10));
        assert_eq!(
            samples(CastDeviceCountMetrics::HISTOGRAM_CAST_CONNECTED_DEVICE_COUNT),
            vec![6, 7]
        );
        assert_eq!(
            samples(CastDeviceCountMetrics::HISTOGRAM_CAST_KNOWN_DEVICE_COUNT),
            vec![10, 10]
        );
    }

    #[test]
    fn cast_sink_source_is_recorded_as_its_value() {
        let metrics = CastDeviceCountMetrics::default();
        metrics.record_cast_sink_discovery_source(SinkSource::DialMdns);
        assert_eq!(
            samples(CastDeviceCountMetrics::HISTOGRAM_CAST_DISCOVERY_SINK_SOURCE).last(),
            Some(&5)
        );
        assert_eq!(SinkSource::TOTAL_COUNT, 8);
    }

    #[test]
    fn cast_channel_connect_result_is_recorded() {
        CastAnalytics::record_cast_channel_connect_result(
            MediaRouterChannelConnectResults::Failure,
        );
        CastAnalytics::record_cast_channel_connect_result(
            MediaRouterChannelConnectResults::Success,
        );
        CastAnalytics::record_cast_channel_connect_result(
            MediaRouterChannelConnectResults::Success,
        );
        let name = CastAnalytics::HISTOGRAM_CAST_CHANNEL_CONNECT_RESULT;
        let h = histograms();
        assert_eq!(h.total(name), 3);
        assert_eq!(h.count(name, 0), 1);
        assert_eq!(h.count(name, 1), 2);
    }

    #[test]
    fn device_channel_error_is_recorded() {
        CastAnalytics::record_device_channel_error(MediaRouterChannelError::Authentication);
        CastAnalytics::record_device_channel_error(MediaRouterChannelError::Connect);
        CastAnalytics::record_device_channel_error(MediaRouterChannelError::Connect);
        CastAnalytics::record_device_channel_error(MediaRouterChannelError::GeneralCertificate);
        let name = CastAnalytics::HISTOGRAM_CAST_CHANNEL_ERROR;
        assert_eq!(samples(name), vec![1, 2, 2, 3]);
        assert_eq!(MediaRouterChannelError::TOTAL_COUNT, 8);
    }

    #[test]
    fn channel_open_duration_is_in_milliseconds() {
        let delta = TimeDelta::from_millis(10);
        CastAnalytics::record_device_channel_open_duration(true, delta);
        CastAnalytics::record_device_channel_open_duration(false, delta);
        assert_eq!(
            samples(CastAnalytics::HISTOGRAM_CAST_MDNS_CHANNEL_OPEN_SUCCESS),
            vec![10]
        );
        assert_eq!(
            samples(CastAnalytics::HISTOGRAM_CAST_MDNS_CHANNEL_OPEN_FAILURE),
            vec![10]
        );
    }

    #[test]
    fn wired_display_records_only_available_count() {
        let name = WiredDisplayDeviceCountMetrics::HISTOGRAM_WIRED_DISPLAY_DEVICE_COUNT;
        // Only the first argument, the available sink count, is recorded.
        WiredDisplayDeviceCountMetrics::record_device_counts(1, 1);
        WiredDisplayDeviceCountMetrics::record_device_counts(200, 200);
        WiredDisplayDeviceCountMetrics::record_device_counts(0, 0);
        WiredDisplayDeviceCountMetrics::record_device_counts(25, 30);
        WiredDisplayDeviceCountMetrics::record_device_counts(1, 0);
        let h = histograms();
        assert_eq!(h.total(name), 5);
        assert_eq!(h.count(name, 0), 1);
        assert_eq!(h.count(name, 1), 2);
        assert_eq!(h.count(name, 25), 1);
        // Counts over 100 are all put in the 100 bucket.
        assert_eq!(h.count(name, 100), 1);
    }
}
