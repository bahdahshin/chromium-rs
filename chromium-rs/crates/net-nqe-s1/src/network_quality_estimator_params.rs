// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the inline members of `net/nqe/network_quality_estimator_params.h`.
//!
//! The constructor and the other methods of `NetworkQualityEstimatorParams` are
//! in `net/nqe/network_quality_estimator_params.cc`, which no crate has. The
//! fields that only those methods read are kept with a leading underscore.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use net_base_s5::network_change_notifier::ConnectionType;

use crate::effective_connection_type::{EffectiveConnectionType, EFFECTIVE_CONNECTION_TYPE_LAST};
use crate::network_quality::NetworkQuality;

/// `kHttpRttEffectiveConnectionTypeThresholds`: the HTTP RTT thresholds of each
/// effective connection type, indexed by the type.
pub const HTTP_RTT_EFFECTIVE_CONNECTION_TYPE_THRESHOLDS: [TimeDelta;
    EFFECTIVE_CONNECTION_TYPE_LAST] = [
    TimeDelta::from_millis(0),
    TimeDelta::from_millis(0),
    TimeDelta::from_millis(2010),
    TimeDelta::from_millis(1420),
    TimeDelta::from_millis(272),
    TimeDelta::from_millis(0),
];

/// `NetworkQualityEstimatorParams`: the tunable parameters of the network
/// quality estimator.
pub struct NetworkQualityEstimatorParams {
    _params: BTreeMap<String, String>,
    _throughput_min_requests_in_flight: usize,
    _throughput_min_transfer_size_kilobytes: i32,
    throughput_hanging_requests_cwnd_size_multiplier: f64,
    weight_multiplier_per_second: f64,
    _forced_effective_connection_type: Option<EffectiveConnectionType>,
    _forced_effective_connection_type_on_cellular_only: bool,
    persistent_cache_reading_enabled: bool,
    min_socket_watcher_notification_interval: TimeDelta,
    lower_bound_http_rtt_transport_rtt_multiplier: f64,
    upper_bound_http_rtt_endtoend_rtt_multiplier: f64,
    hanging_request_http_rtt_upper_bound_transport_rtt_multiplier: i32,
    hanging_request_http_rtt_upper_bound_http_rtt_multiplier: i32,
    hanging_request_upper_bound_min_http_rtt: TimeDelta,
    http_rtt_transport_rtt_min_count: usize,
    increase_in_transport_rtt_logging_interval: TimeDelta,
    recent_time_threshold: TimeDelta,
    historical_time_threshold: TimeDelta,
    hanging_request_duration_http_rtt_multiplier: i32,
    hanging_request_min_duration: TimeDelta,
    add_default_platform_observations: bool,
    count_new_observations_received_compute_ect: usize,
    observation_buffer_size: usize,
    socket_watchers_min_notification_interval: TimeDelta,
    use_end_to_end_rtt: bool,
    upper_bound_typical_kbps_multiplier: f64,
    adjust_rtt_based_on_rtt_counts: bool,
    _use_small_responses: bool,
    _default_observations: [NetworkQuality; ConnectionType::LAST as usize + 1],
    _typical_network_quality: [NetworkQuality; EFFECTIVE_CONNECTION_TYPE_LAST],
    _connection_thresholds: [NetworkQuality; EFFECTIVE_CONNECTION_TYPE_LAST],
}

impl NetworkQualityEstimatorParams {
    /// `weight_multiplier_per_second`.
    pub fn weight_multiplier_per_second(&self) -> f64 {
        self.weight_multiplier_per_second
    }

    /// `SetForcedEffectiveConnectionType`.
    pub fn set_forced_effective_connection_type(
        &mut self,
        forced_effective_connection_type: EffectiveConnectionType,
    ) {
        self._forced_effective_connection_type = Some(forced_effective_connection_type);
    }

    /// `persistent_cache_reading_enabled`.
    pub fn persistent_cache_reading_enabled(&self) -> bool {
        self.persistent_cache_reading_enabled
    }

    /// `set_persistent_cache_reading_enabled`.
    pub fn set_persistent_cache_reading_enabled(&mut self, persistent_cache_reading_enabled: bool) {
        self.persistent_cache_reading_enabled = persistent_cache_reading_enabled;
    }

    /// `min_socket_watcher_notification_interval`.
    pub fn min_socket_watcher_notification_interval(&self) -> TimeDelta {
        self.min_socket_watcher_notification_interval
    }

    /// `throughput_hanging_requests_cwnd_size_multiplier`.
    pub fn throughput_hanging_requests_cwnd_size_multiplier(&self) -> f64 {
        self.throughput_hanging_requests_cwnd_size_multiplier
    }

    /// `lower_bound_http_rtt_transport_rtt_multiplier`.
    pub fn lower_bound_http_rtt_transport_rtt_multiplier(&self) -> f64 {
        self.lower_bound_http_rtt_transport_rtt_multiplier
    }

    /// `upper_bound_http_rtt_endtoend_rtt_multiplier`.
    pub fn upper_bound_http_rtt_endtoend_rtt_multiplier(&self) -> f64 {
        self.upper_bound_http_rtt_endtoend_rtt_multiplier
    }

    /// `hanging_request_http_rtt_upper_bound_transport_rtt_multiplier`.
    pub fn hanging_request_http_rtt_upper_bound_transport_rtt_multiplier(&self) -> i32 {
        self.hanging_request_http_rtt_upper_bound_transport_rtt_multiplier
    }

    /// `hanging_request_http_rtt_upper_bound_http_rtt_multiplier`.
    pub fn hanging_request_http_rtt_upper_bound_http_rtt_multiplier(&self) -> i32 {
        self.hanging_request_http_rtt_upper_bound_http_rtt_multiplier
    }

    /// `hanging_request_upper_bound_min_http_rtt`.
    pub fn hanging_request_upper_bound_min_http_rtt(&self) -> TimeDelta {
        self.hanging_request_upper_bound_min_http_rtt
    }

    /// `http_rtt_transport_rtt_min_count`.
    pub fn http_rtt_transport_rtt_min_count(&self) -> usize {
        self.http_rtt_transport_rtt_min_count
    }

    /// `increase_in_transport_rtt_logging_interval`.
    pub fn increase_in_transport_rtt_logging_interval(&self) -> TimeDelta {
        self.increase_in_transport_rtt_logging_interval
    }

    /// `recent_time_threshold`.
    pub fn recent_time_threshold(&self) -> TimeDelta {
        self.recent_time_threshold
    }

    /// `historical_time_threshold`.
    pub fn historical_time_threshold(&self) -> TimeDelta {
        self.historical_time_threshold
    }

    /// `hanging_request_duration_http_rtt_multiplier`.
    pub fn hanging_request_duration_http_rtt_multiplier(&self) -> i32 {
        self.hanging_request_duration_http_rtt_multiplier
    }

    /// `hanging_request_min_duration`.
    pub fn hanging_request_min_duration(&self) -> TimeDelta {
        self.hanging_request_min_duration
    }

    /// `add_default_platform_observations`.
    pub fn add_default_platform_observations(&self) -> bool {
        self.add_default_platform_observations
    }

    /// `count_new_observations_received_compute_ect`.
    pub fn count_new_observations_received_compute_ect(&self) -> usize {
        self.count_new_observations_received_compute_ect
    }

    /// `observation_buffer_size`.
    pub fn observation_buffer_size(&self) -> usize {
        self.observation_buffer_size
    }

    /// `socket_watchers_min_notification_interval`.
    pub fn socket_watchers_min_notification_interval(&self) -> TimeDelta {
        self.socket_watchers_min_notification_interval
    }

    /// `use_end_to_end_rtt`.
    pub fn use_end_to_end_rtt(&self) -> bool {
        self.use_end_to_end_rtt
    }

    /// `upper_bound_typical_kbps_multiplier`.
    pub fn upper_bound_typical_kbps_multiplier(&self) -> f64 {
        self.upper_bound_typical_kbps_multiplier
    }

    /// `adjust_rtt_based_on_rtt_counts`.
    pub fn adjust_rtt_based_on_rtt_counts(&self) -> bool {
        self.adjust_rtt_based_on_rtt_counts
    }
}

#[cfg(test)]
impl NetworkQualityEstimatorParams {
    /// Builds parameters with zero values, for the tests of the accessors. The
    /// C++ constructor, which reads the field trial parameters, is not ported.
    pub(crate) fn for_testing_without_defaults() -> Self {
        Self {
            _params: BTreeMap::new(),
            _throughput_min_requests_in_flight: 0,
            _throughput_min_transfer_size_kilobytes: 0,
            throughput_hanging_requests_cwnd_size_multiplier: 0.0,
            weight_multiplier_per_second: 0.5,
            _forced_effective_connection_type: None,
            _forced_effective_connection_type_on_cellular_only: false,
            persistent_cache_reading_enabled: false,
            min_socket_watcher_notification_interval: TimeDelta::ZERO,
            lower_bound_http_rtt_transport_rtt_multiplier: 1.0,
            upper_bound_http_rtt_endtoend_rtt_multiplier: 0.0,
            hanging_request_http_rtt_upper_bound_transport_rtt_multiplier: 0,
            hanging_request_http_rtt_upper_bound_http_rtt_multiplier: 0,
            hanging_request_upper_bound_min_http_rtt: TimeDelta::from_millis(500),
            http_rtt_transport_rtt_min_count: 0,
            increase_in_transport_rtt_logging_interval: TimeDelta::ZERO,
            recent_time_threshold: TimeDelta::ZERO,
            historical_time_threshold: TimeDelta::ZERO,
            hanging_request_duration_http_rtt_multiplier: 0,
            hanging_request_min_duration: TimeDelta::from_millis(3000),
            add_default_platform_observations: false,
            count_new_observations_received_compute_ect: 0,
            observation_buffer_size: 0,
            socket_watchers_min_notification_interval: TimeDelta::ZERO,
            use_end_to_end_rtt: true,
            upper_bound_typical_kbps_multiplier: 0.0,
            adjust_rtt_based_on_rtt_counts: false,
            _use_small_responses: false,
            _default_observations: [NetworkQuality::default(); ConnectionType::LAST as usize + 1],
            _typical_network_quality: [NetworkQuality::default(); EFFECTIVE_CONNECTION_TYPE_LAST],
            _connection_thresholds: [NetworkQuality::default(); EFFECTIVE_CONNECTION_TYPE_LAST],
        }
    }
}
