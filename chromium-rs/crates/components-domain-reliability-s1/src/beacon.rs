// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/beacon.{h,cc}.

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::net_error_list::OK;
use net_base_s2::net_errors::error_to_string;
use net_base_s4::isolation_info::IsolationInfo;
use url_s2::gurl::GURL;

use crate::support::Support;

thread_local! {
    /// The histogram sink for this thread. `UmaHistogramEnumeration` in C++.
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that beacons record to on this thread. Clones share samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

/// `DomainReliabilityBeacon::Outcome`. The numeric values are persisted to
/// logs and must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    /// Default value. This should not be recorded to the histogram.
    #[default]
    Unknown = 0,
    /// Successfully uploaded.
    Uploaded = 1,
    /// Removed for being expired.
    Expired = 2,
    /// Evicted to make room for newer beacons.
    Evicted = 3,
    /// Deleted for user clearing browsing data.
    Cleared = 4,
    /// Beacon was deleted upon context shutdown.
    ContextShutDown = 5,
}

impl Outcome {
    /// `kMaxValue`. Keep last.
    pub const MAX_VALUE: Outcome = Outcome::ContextShutDown;
}

/// `DomainReliabilityBeacon`. Copies share everything, including the outcome,
/// so a copy records its outcome when it is dropped too, as in C++.
#[derive(Clone)]
pub struct Beacon {
    /// The URL that the beacon is reporting on, if included. The scheme can be
    /// non-secure.
    pub url: GURL,
    /// The IsolationInfo that must be used when uploading the report. Not
    /// part of the uploaded report.
    pub isolation_info: IsolationInfo,
    /// Status string (e.g. "ok", "dns.nxdomain", "http.403").
    pub status: String,
    /// Granular QUIC error string (e.g. "quic.peer_going_away").
    pub quic_error: String,
    /// Net error code. Encoded as a string in the final JSON.
    pub chrome_error: i32,
    /// IP address of the server the request went to.
    pub server_ip: String,
    /// Whether the request went through a proxy. If true, `server_ip` is empty.
    pub was_proxied: bool,
    /// Protocol used to make the request.
    pub protocol: String,
    /// Network error details for the request.
    pub details: NetErrorDetails,
    /// HTTP response code returned by the server, or -1 if none was received.
    pub http_response_code: i32,
    /// Elapsed time between starting and completing the request.
    pub elapsed: TimeDelta,
    /// Start time of the request. Encoded as the request age in the final JSON.
    pub start_time: TimeTicks,
    /// Length of the chain of Domain Reliability uploads leading to this report.
    pub upload_depth: i32,
    /// The probability that this request had of being reported.
    pub sample_rate: f64,
    /// Records the ultimate outcome of this beacon, for metrics.
    pub outcome: Outcome,
}

impl Default for Beacon {
    /// The C++ default constructor leaves most fields indeterminate. Here they
    /// are zero, empty or invalid.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            isolation_info: IsolationInfo::new_empty(),
            status: String::new(),
            quic_error: String::new(),
            chrome_error: OK,
            server_ip: String::new(),
            was_proxied: false,
            protocol: String::new(),
            details: NetErrorDetails::default(),
            http_response_code: 0,
            elapsed: TimeDelta::ZERO,
            start_time: TimeTicks::default(),
            upload_depth: 0,
            sample_rate: 0.0,
            outcome: Outcome::Unknown,
        }
    }
}

impl Drop for Beacon {
    /// Records the outcome, if one was set.
    fn drop(&mut self) {
        if self.outcome != Outcome::Unknown {
            let outcome = self.outcome as i64;
            let _ = HISTOGRAMS.try_with(|histograms| {
                histograms.record("Net.DomainReliability.BeaconOutcome", outcome);
            });
        }
    }
}

fn set(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_string(), value.into());
}

impl Beacon {
    /// Converts the beacon to the JSON format for uploading. The age is
    /// relative to an upload time of `upload_time`.
    ///
    /// `last_network_change_time` decides which beacons are labeled as from a
    /// previous network connection. `collector_url` and `path_prefixes`
    /// decide what part of the URL is included (see
    /// `Support::sanitize_url_for_report`).
    pub fn to_value(
        &self,
        upload_time: TimeTicks,
        last_network_change_time: TimeTicks,
        collector_url: &GURL,
        path_prefixes: &[String],
        support: &dyn Support,
    ) -> Dict {
        let mut beacon_value = Dict::new();
        debug_assert!(self.url.is_valid());

        let sanitized_url =
            support.sanitize_url_for_report(&self.url, collector_url, path_prefixes);
        set(
            &mut beacon_value,
            "url",
            String::from_utf8_lossy(sanitized_url.spec()).into_owned(),
        );
        set(&mut beacon_value, "status", self.status.clone());
        if !self.quic_error.is_empty() {
            set(&mut beacon_value, "quic_error", self.quic_error.clone());
        }
        if self.chrome_error != OK {
            let mut failure_value = Dict::new();
            set(
                &mut failure_value,
                "custom_error",
                error_to_string(self.chrome_error),
            );
            set(
                &mut beacon_value,
                "failure_data",
                Value::Dict(failure_value),
            );
        }
        set(&mut beacon_value, "server_ip", self.server_ip.clone());
        set(&mut beacon_value, "was_proxied", self.was_proxied);
        set(&mut beacon_value, "protocol", self.protocol.clone());
        if self.details.quic_broken {
            set(&mut beacon_value, "quic_broken", true);
        }
        if self.details.quic_port_migration_detected {
            set(&mut beacon_value, "quic_port_migration_detected", true);
        }
        if self.http_response_code >= 0 {
            set(
                &mut beacon_value,
                "http_response_code",
                self.http_response_code,
            );
        }
        // static_cast<int> of the milliseconds: the value wraps, as in C++.
        set(
            &mut beacon_value,
            "request_elapsed_ms",
            self.elapsed.in_millis() as i32,
        );
        let request_age = upload_time - self.start_time;
        set(
            &mut beacon_value,
            "request_age_ms",
            request_age.in_millis() as i32,
        );
        let network_changed = last_network_change_time > self.start_time;
        set(&mut beacon_value, "network_changed", network_changed);
        set(&mut beacon_value, "sample_rate", self.sample_rate);
        beacon_value
    }
}
