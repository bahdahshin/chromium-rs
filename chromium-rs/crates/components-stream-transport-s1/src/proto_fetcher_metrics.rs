// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/proto_fetcher_metrics.{h,cc}`.
//!
//! `ProtoFetcherMetrics` records the UMA metrics of one proto fetch: its
//! status, its latency, and for single fetches the auth error and the HTTP
//! status or net error. `CumulativeProtoFetcherMetrics` records the overall
//! status and latency of a fetch that retries, and the number of retries.
//!
//! The C++ `UmaHistogram*` calls record into the histograms of the process.
//! Here they record into the histograms of the current thread, which
//! [`histograms`] returns. The C++ `base::ElapsedTimer` reads the clock of the
//! process; here it reads a [`Clock`], which [`SystemClock`] or a test clock
//! provides.

use std::ops::Deref;
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use components_dbus_s2::proto_fetcher_status::{ProtoFetcherStatus, State};
use components_performance_manager_s1::fetcher_config::FetcherConfig;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

thread_local! {
    /// The histograms of the thread, for the `UmaHistogram*` calls of this file.
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that this file records to. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}

/// The clock of the process: the wall clock for [`Clock::now`] and a
/// monotonic clock for [`Clock::now_ticks`], as `base::Time::Now()` and
/// `base::TimeTicks::Now()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch)
    }

    fn now_ticks(&self) -> TimeTicks {
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `base::ElapsedTimer`: the time since it was made, on a clock.
#[derive(Clone)]
struct ElapsedTimer {
    clock: Rc<dyn Clock>,
    start: TimeTicks,
}

impl ElapsedTimer {
    fn new(clock: Rc<dyn Clock>) -> Self {
        let start = clock.now_ticks();
        Self { clock, start }
    }

    fn elapsed(&self) -> TimeDelta {
        self.clock.now_ticks() - self.start
    }
}

/// `ProtoFetcherMetrics::MetricsTrackingMode`: the kind of tracking that the
/// configuration asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MetricsTrackingMode {
    Single = 0,
    Overall = 1,
}

/// `ProtoFetcherMetrics::Type`: the metric that is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MetricType {
    Status = 1,
    Latency = 2,
    HttpStatusOrNetError = 3,
    RetryCount = 4,
    AuthError = 5,
}

/// `ProtoFetcherMetrics`: the metrics of one proto fetch.
#[derive(Clone)]
pub struct ProtoFetcherMetrics {
    metrics_tracking_mode: MetricsTrackingMode,
    /// The config owns the basename and has static lifetime, as in C++.
    basename: &'static str,
    elapsed_timer: ElapsedTimer,
}

impl ProtoFetcherMetrics {
    /// `ProtoFetcherMetrics::FromConfig`, with the clock of the process. Gives
    /// `None` when the config has no histogram basename.
    pub fn from_config(config: &FetcherConfig) -> Option<Self> {
        Self::from_config_with_clock(config, Rc::new(SystemClock))
    }

    /// `ProtoFetcherMetrics::FromConfig`, with the clock that the latency is
    /// measured on. Gives `None` when the config has no histogram basename.
    pub fn from_config_with_clock(config: &FetcherConfig, clock: Rc<dyn Clock>) -> Option<Self> {
        config
            .histogram_basename
            .map(|basename| Self::new(basename, MetricsTrackingMode::Single, clock))
    }

    /// The protected constructor of the C++ class. The timer starts now.
    fn new(
        basename: &'static str,
        metrics_tracking_mode: MetricsTrackingMode,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            metrics_tracking_mode,
            basename,
            elapsed_timer: ElapsedTimer::new(clock),
        }
    }

    /// `RecordMetrics`: records the status and the latency. A single fetch
    /// also records the latency of its status, and the auth error or the HTTP
    /// status or net error of the status.
    pub fn record_metrics(&self, status: &ProtoFetcherStatus) {
        self.record_status(status);
        self.record_latency();
        if self.metrics_tracking_mode == MetricsTrackingMode::Overall {
            return;
        }
        self.record_status_latency(status);
        if status.state() == State::GoogleServiceAuthError {
            self.record_auth_error(&status.google_service_auth_error());
        }
        if status.state() == State::HttpStatusOrNetError {
            self.record_http_status_or_net_error(status);
        }
    }

    /// `RecordStatus`: the count of the state of the status.
    fn record_status(&self, status: &ProtoFetcherStatus) {
        histograms().record(
            &self.full_histogram_name(MetricType::Status),
            status.state() as i64,
        );
    }

    /// `RecordLatency`: the time since the instance was made, in milliseconds.
    fn record_latency(&self) {
        histograms().record(
            &self.full_histogram_name(MetricType::Latency),
            self.elapsed_timer.elapsed().in_millis(),
        );
    }

    /// `RecordStatusLatency`: the time since the instance was made, per
    /// status.
    ///
    /// # Panics
    ///
    /// If the tracking mode is not [`MetricsTrackingMode::Single`].
    fn record_status_latency(&self, status: &ProtoFetcherStatus) {
        assert!(
            self.metrics_tracking_mode == MetricsTrackingMode::Single,
            "Status latency metric not supported for overall metrics"
        );
        histograms().record(
            &self.full_histogram_name_for_status(MetricType::Latency, status),
            self.elapsed_timer.elapsed().in_millis(),
        );
    }

    /// `RecordAuthError`: the state of the Google service auth error.
    fn record_auth_error(&self, auth_error: &GoogleServiceAuthError) {
        histograms().record(
            &self.full_histogram_name(MetricType::AuthError),
            auth_error.state() as i64,
        );
    }

    /// `RecordHttpStatusOrNetError`: the net error or the HTTP status.
    ///
    /// # Panics
    ///
    /// If the state of the status is not `HttpStatusOrNetError`.
    fn record_http_status_or_net_error(&self, status: &ProtoFetcherStatus) {
        assert_eq!(status.state(), State::HttpStatusOrNetError);
        histograms().record(
            &self.full_histogram_name(MetricType::HttpStatusOrNetError),
            i64::from(status.http_status_or_net_error().value()),
        );
    }

    /// `GetMetricsTrackingModeLabel`.
    fn metrics_tracking_mode_label(&self) -> &'static str {
        match self.metrics_tracking_mode {
            MetricsTrackingMode::Overall => "Overall",
            MetricsTrackingMode::Single => "",
        }
    }

    /// `GetMetricKey`: the key of a metric type in the histogram name.
    ///
    /// # Panics
    ///
    /// If the metric type is not recorded in the tracking mode of the instance.
    fn metric_key(&self, metric_type: MetricType) -> String {
        match metric_type {
            MetricType::Status => format!("{}Status", self.metrics_tracking_mode_label()),
            MetricType::Latency => format!("{}Latency", self.metrics_tracking_mode_label()),
            MetricType::HttpStatusOrNetError => {
                assert!(self.metrics_tracking_mode == MetricsTrackingMode::Single);
                "HttpStatusOrNetError".to_owned()
            }
            MetricType::AuthError => {
                assert!(self.metrics_tracking_mode == MetricsTrackingMode::Single);
                "AuthError".to_owned()
            }
            MetricType::RetryCount => {
                assert!(self.metrics_tracking_mode == MetricsTrackingMode::Overall);
                "RetryCount".to_owned()
            }
        }
    }

    /// `GetFullHistogramName(Type)`: the basename, then the key.
    fn full_histogram_name(&self, metric_type: MetricType) -> String {
        format!("{}.{}", self.basename, self.metric_key(metric_type))
    }

    /// `GetFullHistogramName(Type, ProtoFetcherStatus)`: the basename, the
    /// label of the status, then the key.
    fn full_histogram_name_for_status(
        &self,
        metric_type: MetricType,
        status: &ProtoFetcherStatus,
    ) -> String {
        format!(
            "{}.{}.{}",
            self.basename,
            to_metric_enum_label(status),
            self.metric_key(metric_type)
        )
    }
}

/// `CumulativeProtoFetcherMetrics`: the metrics of a fetch with a retry
/// policy. It derefs to the [`ProtoFetcherMetrics`] that it extends.
#[derive(Clone)]
pub struct CumulativeProtoFetcherMetrics {
    base: ProtoFetcherMetrics,
}

impl CumulativeProtoFetcherMetrics {
    /// `CumulativeProtoFetcherMetrics::FromConfig`, with the clock of the
    /// process. Gives `None` unless the config has a retry policy and a
    /// histogram basename.
    pub fn from_config(config: &FetcherConfig) -> Option<Self> {
        Self::from_config_with_clock(config, Rc::new(SystemClock))
    }

    /// `CumulativeProtoFetcherMetrics::FromConfig`, with the clock that the
    /// latency is measured on.
    pub fn from_config_with_clock(config: &FetcherConfig, clock: Rc<dyn Clock>) -> Option<Self> {
        if !is_retry_policy_enabled(config) {
            return None;
        }
        config.histogram_basename.map(|basename| Self {
            base: ProtoFetcherMetrics::new(basename, MetricsTrackingMode::Overall, clock),
        })
    }

    /// The part of the metrics that the C++ class inherits. The C++ slices
    /// the object when it is copied to the base class, and so does this.
    pub fn into_base(self) -> ProtoFetcherMetrics {
        self.base
    }

    /// `RecordRetryCount`: the number of retries from transient errors. The
    /// histogram has buckets from 0 to 100, and a count outside that range is
    /// recorded in the bucket at the nearest end.
    ///
    /// # Panics
    ///
    /// Never for instances made by [`Self::from_config`]: those have the
    /// overall tracking mode.
    pub fn record_retry_count(&self, count: i32) {
        assert!(self.base.metrics_tracking_mode == MetricsTrackingMode::Overall);
        histograms().record(
            &self.base.full_histogram_name(MetricType::RetryCount),
            i64::from(count.clamp(0, 100)),
        );
    }
}

impl Deref for CumulativeProtoFetcherMetrics {
    type Target = ProtoFetcherMetrics;

    fn deref(&self) -> &ProtoFetcherMetrics {
        &self.base
    }
}

/// `IsRetryPolicyEnabled`.
fn is_retry_policy_enabled(config: &FetcherConfig) -> bool {
    config.backoff_policy.is_some()
}

/// `ProtoFetcherMetrics::ToMetricEnumLabel`: the label of a status in the
/// histogram names.
fn to_metric_enum_label(status: &ProtoFetcherStatus) -> &'static str {
    match status.state() {
        State::Ok => "NoError",
        State::GoogleServiceAuthError => "AuthError",
        State::HttpStatusOrNetError => "HttpStatusOrNetError",
        State::InvalidResponse => "ParseError",
        State::DataError => "DataError",
    }
}
