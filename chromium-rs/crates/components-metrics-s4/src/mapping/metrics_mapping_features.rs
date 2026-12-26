//! Port of `components/metrics/mapping/metrics_mapping_features.{h,cc}`.

use chromium_base::feature::{Feature, FeatureParam};

/// `metrics::features::kWebiumMetricsMapping`: whether Webium (Initial WebUI)
/// telemetry is separated from general web browsing metrics. Disabled by
/// default.
pub const WEBIUM_METRICS_MAPPING: Feature = Feature {
    name: "WebiumMetricsMapping",
    enabled_by_default: false,
};

/// `metrics::features::kWebiumMetricsMappingConfig`: the base64-encoded binary
/// proto configuration of the Webium metrics mapping feature. The parameter is
/// named `config` and is empty by default.
pub const WEBIUM_METRICS_MAPPING_CONFIG: FeatureParam<&'static str> = FeatureParam {
    feature: &WEBIUM_METRICS_MAPPING,
    name: "config",
    default: "",
};
