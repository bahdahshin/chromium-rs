// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `net/nqe/network_quality_estimator.h` and
//! `net/nqe/network_quality_estimator.cc`.
//!
//! The class `NetworkQualityEstimator` is not ported. Its state needs the
//! observation buffers, the network quality store, the throughput analyzer and
//! the socket watcher factory, and the methods of those classes that the
//! estimator calls are not ported (see the crate documentation). The functions
//! here are the parts of the estimator that depend only on their arguments.
//! Each takes the values that the C++ method reads from the estimator's state.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s3::features;
use net_base_s5::network_change_notifier::ConnectionType;
use net_nqe_s1::network_id::NetworkID;
use net_nqe_s1::network_quality_estimator_params::NetworkQualityEstimatorParams;
use net_nqe_s1::network_quality_observation_source::{
    NetworkQualityObservationSource, ObservationCategory,
};
use net_socket_s1::socket_performance_watcher_factory::Protocol;
use url_s2::gurl::GURL;

/// `NetworkQualityEstimator::RTTObserver`: observes measurements of round trip
/// time. Observers take `&self`, so they can be held as shared values, and keep
/// their state in cells.
pub trait RttObserver {
    /// `OnRTTObservation`: a new RTT observation is available. The round trip
    /// time is in milliseconds.
    fn on_rtt_observation(
        &self,
        rtt_ms: i32,
        timestamp: TimeTicks,
        source: NetworkQualityObservationSource,
    );
}

/// `NetworkQualityEstimator::ThroughputObserver`: observes measurements of
/// throughput.
pub trait ThroughputObserver {
    /// `OnThroughputObservation`: a new throughput observation is available.
    /// The throughput is in kilobits per second.
    fn on_throughput_observation(
        &self,
        throughput_kbps: i32,
        timestamp: TimeTicks,
        source: NetworkQualityObservationSource,
    );
}

/// `ProtocolSourceToObservationSource`: the observation source of a socket
/// protocol.
pub fn protocol_source_to_observation_source(
    protocol: Protocol,
) -> NetworkQualityObservationSource {
    match protocol {
        Protocol::Tcp => NetworkQualityObservationSource::Tcp,
        Protocol::Quic => NetworkQualityObservationSource::Quic,
    }
}

/// `RequestSchemeIsHTTPOrHTTPS`: true if the scheme of the request URL is HTTP
/// or HTTPS.
pub fn request_scheme_is_http_or_https(url: &GURL) -> bool {
    url.is_valid() && url.scheme_is_http_or_https()
}

/// `DoGetCurrentNetworkID`: the network ID of the current connection type. The
/// connection type is passed in, since the platform call is not ported. The
/// network has no name and no signal strength.
pub fn do_get_current_network_id(connection_type: ConnectionType) -> NetworkID {
    NetworkID::new(connection_type, Vec::new(), i32::MIN)
}

/// `CategoryToString`: the name of an observation category, as used in the
/// histogram names.
pub fn category_to_string(category: ObservationCategory) -> &'static str {
    match category {
        ObservationCategory::Http => "HTTP",
        ObservationCategory::Transport => "Transport",
        ObservationCategory::EndToEnd => "EndToEnd",
    }
}

/// `GetStartTimeFromThreshold`: the time `threshold` seconds before `now`. A
/// negative threshold gives the time origin, as `base::TimeTicks()` does.
pub fn get_start_time_from_threshold(threshold: i32, now: TimeTicks) -> TimeTicks {
    if threshold < 0 {
        return TimeTicks::from_origin(TimeDelta::from_micros(0));
    }
    now - TimeDelta::from_secs(i64::from(threshold))
}

/// `GetHTTPStartTime`: the start of the window for HTTP observations, from the
/// `RecentHTTPThresholdInSeconds` parameter. C++ reads the parameter once per
/// process; here it is read on each call, from `features`.
pub fn get_http_start_time(features: &FeatureList, now: TimeTicks) -> TimeTicks {
    get_start_time_from_threshold(
        features::RECENT_HTTP_THRESHOLD_IN_SECONDS.get(features),
        now,
    )
}

/// `GetTransportStartTime`: the start of the window for transport
/// observations, from the `RecentTransportThresholdInSeconds` parameter.
pub fn get_transport_start_time(features: &FeatureList, now: TimeTicks) -> TimeTicks {
    get_start_time_from_threshold(
        features::RECENT_TRANSPORT_THRESHOLD_IN_SECONDS.get(features),
        now,
    )
}

/// `GetEndToEndStartTime`: the start of the window for end to end
/// observations, from the `RecentEndToEndThresholdInSeconds` parameter.
pub fn get_end_to_end_start_time(features: &FeatureList, now: TimeTicks) -> TimeTicks {
    get_start_time_from_threshold(
        features::RECENT_END_TO_END_THRESHOLD_IN_SECONDS.get(features),
        now,
    )
}

/// `RecordFallbackSuccess`: records whether the fallback to a recent
/// observation succeeded, as a boolean histogram named after `category`.
pub fn record_fallback_success(histograms: &Histograms, category: &str, fallback_success: bool) {
    histograms.record(
        &format!("NQE.RTT.HittingThreshold.{category}.FallbackSuccess"),
        i64::from(fallback_success),
    );
}

/// `IsHangingRequest`: true if a request with the observed HTTP RTT
/// `observed_http_rtt` is expected to be a hanging request.
///
/// The estimator's state is passed in: `end_to_end_rtt` with
/// `end_to_end_rtt_observation_count` (the values at the last computation of
/// the effective connection type), `transport_rtt` with
/// `transport_rtt_observation_count`, and `http_rtt` (the values that
/// `GetTransportRTT()` and `GetHttpRTT()` return).
pub fn is_hanging_request(
    observed_http_rtt: TimeDelta,
    params: &NetworkQualityEstimatorParams,
    end_to_end_rtt: Option<TimeDelta>,
    end_to_end_rtt_observation_count: usize,
    transport_rtt: Option<TimeDelta>,
    transport_rtt_observation_count: usize,
    http_rtt: Option<TimeDelta>,
) -> bool {
    // If there are sufficient number of end to end RTT samples available, use
    // the end to end RTT estimate to determine if the request is hanging.
    // If `observed_http_rtt` is within a fixed multiplier of `end_to_end_rtt`,
    // then `observed_http_rtt` is determined to be not a hanging-request RTT.
    if let Some(end_to_end) = end_to_end_rtt {
        if params.use_end_to_end_rtt()
            && end_to_end_rtt_observation_count >= params.http_rtt_transport_rtt_min_count()
            && params.hanging_request_http_rtt_upper_bound_transport_rtt_multiplier() > 0
        {
            let bound = end_to_end.mul(i64::from(
                params.hanging_request_http_rtt_upper_bound_transport_rtt_multiplier(),
            ));
            if observed_http_rtt < bound {
                return false;
            }
        }
    }

    debug_assert!(0 < params.hanging_request_http_rtt_upper_bound_transport_rtt_multiplier());

    if transport_rtt_observation_count >= params.http_rtt_transport_rtt_min_count() {
        let transport = transport_rtt.unwrap_or_else(|| TimeDelta::from_secs(10));
        let bound = transport.mul(i64::from(
            params.hanging_request_http_rtt_upper_bound_transport_rtt_multiplier(),
        ));
        if observed_http_rtt < bound {
            // If there are sufficient number of transport RTT samples available,
            // use the transport RTT estimate to determine if the request is
            // hanging.
            return false;
        }
    }

    debug_assert!(0 < params.hanging_request_http_rtt_upper_bound_http_rtt_multiplier());

    let http = http_rtt.unwrap_or_else(|| TimeDelta::from_secs(10));
    let http_bound = http.mul(i64::from(
        params.hanging_request_http_rtt_upper_bound_http_rtt_multiplier(),
    ));
    if observed_http_rtt < http_bound {
        // Use the HTTP RTT estimate to determine if the request is hanging.
        return false;
    }

    if observed_http_rtt <= params.hanging_request_upper_bound_min_http_rtt() {
        return false;
    }
    true
}

/// `ShouldAddObservation`: false for the default platform observations while a
/// cached estimate is applied, since the cached estimate is more recent.
pub fn should_add_observation(
    source: NetworkQualityObservationSource,
    cached_estimate_applied: bool,
) -> bool {
    !(cached_estimate_applied
        && (source == NetworkQualityObservationSource::DefaultHttpFromPlatform
            || source == NetworkQualityObservationSource::DefaultTransportFromPlatform))
}

/// `ShouldSocketWatcherNotifyRTT`: true if at least the minimum interval has
/// passed since the last RTT notification from a socket watcher.
pub fn should_socket_watcher_notify_rtt(
    now: TimeTicks,
    last_socket_watcher_rtt_notification: TimeTicks,
    socket_watchers_min_notification_interval: TimeDelta,
) -> bool {
    now - last_socket_watcher_rtt_notification >= socket_watchers_min_notification_interval
}

/// `RequestProvidesRTTObservation`, with the facts about the request and the
/// estimator that it reads:
///
/// - `private_network_request`: the result of `IsPrivateHost(request)`.
/// - `use_localhost_requests`: the estimator's flag for tests.
/// - `response_time_is_null`: whether the response time of the response info
///   is null.
/// - `was_cached`: `request.was_cached()`.
/// - `creation_time`: `request.creation_time()`.
/// - `last_connection_change`: the time of the last connection change.
/// - `method`: `request.method()`.
pub fn request_provides_rtt_observation(
    private_network_request: bool,
    use_localhost_requests: bool,
    response_time_is_null: bool,
    was_cached: bool,
    creation_time: TimeTicks,
    last_connection_change: TimeTicks,
    method: &str,
) -> bool {
    (use_localhost_requests || !private_network_request)
        // Verify that response headers are received, so it can be ensured that
        // response is not cached.
        && !response_time_is_null
        && !was_cached
        && creation_time >= last_connection_change
        && method == "GET"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(ms: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_millis(ms))
    }

    #[test]
    fn protocol_maps_to_observation_source() {
        assert_eq!(
            protocol_source_to_observation_source(Protocol::Tcp),
            NetworkQualityObservationSource::Tcp
        );
        assert_eq!(
            protocol_source_to_observation_source(Protocol::Quic),
            NetworkQualityObservationSource::Quic
        );
    }

    #[test]
    fn category_names_match_histogram_names() {
        assert_eq!(category_to_string(ObservationCategory::Http), "HTTP");
        assert_eq!(
            category_to_string(ObservationCategory::Transport),
            "Transport"
        );
        assert_eq!(
            category_to_string(ObservationCategory::EndToEnd),
            "EndToEnd"
        );
    }

    #[test]
    fn negative_threshold_gives_origin() {
        assert_eq!(get_start_time_from_threshold(-1, ticks(5_000)), ticks(0));
        assert_eq!(get_start_time_from_threshold(2, ticks(5_000)), ticks(3_000));
    }

    #[test]
    fn start_times_read_their_thresholds_from_the_features() {
        let mut features = FeatureList::default();
        features.set_enabled(&features::NETWORK_QUALITY_ESTIMATOR, true);
        features.set_param(
            &features::NETWORK_QUALITY_ESTIMATOR,
            "RecentHTTPThresholdInSeconds",
            "5",
        );
        features.set_param(
            &features::NETWORK_QUALITY_ESTIMATOR,
            "RecentTransportThresholdInSeconds",
            "-1",
        );
        features.set_param(
            &features::NETWORK_QUALITY_ESTIMATOR,
            "RecentEndToEndThresholdInSeconds",
            "2",
        );
        let now = ticks(10_000);
        assert_eq!(get_http_start_time(&features, now), ticks(5_000));
        assert_eq!(get_transport_start_time(&features, now), ticks(0));
        assert_eq!(get_end_to_end_start_time(&features, now), ticks(8_000));
    }

    #[test]
    fn fallback_success_is_recorded_per_category() {
        let histograms = Histograms::default();
        record_fallback_success(&histograms, "HTTP", true);
        record_fallback_success(&histograms, "HTTP", false);
        assert_eq!(
            histograms.samples("NQE.RTT.HittingThreshold.HTTP.FallbackSuccess"),
            vec![1, 0]
        );
        assert_eq!(
            histograms.total("NQE.RTT.HittingThreshold.Transport.FallbackSuccess"),
            0
        );
    }

    #[test]
    fn current_network_id_has_no_name_or_signal() {
        let id = do_get_current_network_id(ConnectionType::Wifi);
        assert_eq!(id.signal_strength, i32::MIN);
        assert!(id.id.is_empty());
    }

    #[test]
    fn default_platform_observations_are_dropped_after_cached_estimate() {
        use NetworkQualityObservationSource as S;
        assert!(should_add_observation(S::Http, true));
        assert!(!should_add_observation(S::DefaultHttpFromPlatform, true));
        assert!(!should_add_observation(
            S::DefaultTransportFromPlatform,
            true
        ));
        assert!(should_add_observation(S::DefaultHttpFromPlatform, false));
    }

    #[test]
    fn socket_watcher_notification_needs_the_interval() {
        let interval = TimeDelta::from_millis(100);
        assert!(!should_socket_watcher_notify_rtt(
            ticks(150),
            ticks(100),
            interval
        ));
        assert!(should_socket_watcher_notify_rtt(
            ticks(200),
            ticks(100),
            interval
        ));
    }

    #[test]
    fn rtt_observation_needs_uncached_get_on_public_host() {
        let change = ticks(10);
        let ok = |private, local, null, cached, created, method| {
            request_provides_rtt_observation(
                private,
                local,
                null,
                cached,
                ticks(created),
                change,
                method,
            )
        };
        assert!(ok(false, false, false, false, 20, "GET"));
        assert!(!ok(true, false, false, false, 20, "GET"));
        assert!(ok(true, true, false, false, 20, "GET"));
        assert!(!ok(false, false, true, false, 20, "GET"));
        assert!(!ok(false, false, false, true, 20, "GET"));
        assert!(!ok(false, false, false, false, 5, "GET"));
        assert!(!ok(false, false, false, false, 20, "POST"));
    }
}
