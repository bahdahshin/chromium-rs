//! Port of `components/metrics/early_safe_metrics_provider.h`.

use components_metrics_s1::metrics_provider::MetricsProvider;

/// `metrics::EarlySafeMetricsProvider`: a marker for metrics providers that
/// are safe to run during the early startup phase. A provider that implements
/// it must not do blocking disk I/O, must not query late-initialized globals
/// or UI-thread services, must check the early metrics guard before it emits
/// lifecycle histograms, and must not start threads or do heavy work.
pub trait EarlySafeMetricsProvider: MetricsProvider {}
