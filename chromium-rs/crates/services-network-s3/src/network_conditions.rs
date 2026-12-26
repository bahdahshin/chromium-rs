// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/throttling/network_conditions.h` and `.cc`.

use chromium_base::token::UnguessableToken;

/// `network::NetworkConditions`: the network conditions that are wanted.
///
/// The speeds and loss are 0 when the corresponding throttle is off, and
/// greater than 0 otherwise. Negative values are clamped to 0 by the
/// constructor with all the fields.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkConditions {
    offline: bool,
    latency: f64,
    download_throughput: f64,
    upload_throughput: f64,
    packet_loss: f64,
    packet_queue_length: i32,
    packet_reordering: bool,
    rule_id: Option<UnguessableToken>,
}

impl Default for NetworkConditions {
    /// `NetworkConditions()`: online, with no throttling.
    fn default() -> Self {
        Self::new(false)
    }
}

impl NetworkConditions {
    /// `explicit NetworkConditions(bool offline)`.
    pub fn new(offline: bool) -> Self {
        Self::with_all(offline, 0.0, 0.0, 0.0, 0.0, 0, false, None)
    }

    /// `NetworkConditions(bool offline, double latency, double download_throughput,
    /// double upload_throughput)`.
    pub fn with_speeds(
        offline: bool,
        latency: f64,
        download_throughput: f64,
        upload_throughput: f64,
    ) -> Self {
        Self::with_all(
            offline,
            latency,
            download_throughput,
            upload_throughput,
            0.0,
            0,
            false,
            None,
        )
    }

    /// The constructor with all the fields. Latency, throughputs and packet loss
    /// are raised to at least 0, with the `std::max` of C++.
    #[allow(clippy::too_many_arguments)]
    pub fn with_all(
        offline: bool,
        latency: f64,
        download_throughput: f64,
        upload_throughput: f64,
        packet_loss: f64,
        packet_queue_length: i32,
        packet_reordering: bool,
        rule_id: Option<UnguessableToken>,
    ) -> Self {
        Self {
            offline,
            latency: cpp_max_zero(latency),
            download_throughput: cpp_max_zero(download_throughput),
            upload_throughput: cpp_max_zero(upload_throughput),
            packet_loss: cpp_max_zero(packet_loss),
            packet_queue_length,
            packet_reordering,
            rule_id,
        }
    }

    /// `NetworkConditions::IsThrottling()`: true if online and some throttle is
    /// on.
    pub fn is_throttling(&self) -> bool {
        !self.offline
            && (self.latency != 0.0
                || self.download_throughput != 0.0
                || self.upload_throughput != 0.0
                || self.packet_loss != 0.0
                || self.packet_queue_length != 0
                || self.packet_reordering)
    }

    /// `offline()`: true if the network is emulated as offline.
    pub fn offline(&self) -> bool {
        self.offline
    }

    /// `rule_id()`: the ID of the rule that gave these conditions, if any.
    pub fn rule_id(&self) -> Option<UnguessableToken> {
        self.rule_id
    }

    /// `latency()`, in milliseconds.
    pub fn latency(&self) -> f64 {
        self.latency
    }

    /// `download_throughput()`.
    pub fn download_throughput(&self) -> f64 {
        self.download_throughput
    }

    /// `upload_throughput()`.
    pub fn upload_throughput(&self) -> f64 {
        self.upload_throughput
    }

    /// `packet_loss()`.
    pub fn packet_loss(&self) -> f64 {
        self.packet_loss
    }

    /// `packet_queue_length()`.
    pub fn packet_queue_length(&self) -> i32 {
        self.packet_queue_length
    }

    /// `packet_reordering()`.
    pub fn packet_reordering(&self) -> bool {
        self.packet_reordering
    }
}

/// `std::max(value, 0.0)`: returns `value` unless `value < 0.0`, so a NaN stays
/// NaN, as in C++.
fn cpp_max_zero(value: f64) -> f64 {
    if value < 0.0 {
        0.0
    } else {
        value
    }
}
