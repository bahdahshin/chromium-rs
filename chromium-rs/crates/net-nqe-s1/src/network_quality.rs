// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/network_quality.h` and `.cc`.

use chromium_base::time::TimeDelta;

/// `INVALID_RTT_THROUGHPUT` of the C++ enum `RttThroughputValues`: the value
/// used when a throughput or RTT estimate is unavailable.
pub const INVALID_RTT_THROUGHPUT: i32 = -1;

/// `InvalidRTT`: the RTT value to use when a valid RTT is unavailable. Readers
/// discard an RTT equal to this value.
pub fn invalid_rtt() -> TimeDelta {
    TimeDelta::from_millis(i64::from(INVALID_RTT_THROUGHPUT))
}

/// `NetworkQuality`: the quality of a network connection, as an HTTP RTT, a
/// transport RTT and a downstream throughput estimate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkQuality {
    /// Estimated round trip time at the HTTP layer.
    http_rtt: TimeDelta,
    /// Estimated round trip time at the transport layer.
    transport_rtt: TimeDelta,
    /// Estimated downstream throughput in kilobits per second.
    downstream_throughput_kbps: i32,
}

impl Default for NetworkQuality {
    /// The default constructor: all estimates are unavailable.
    fn default() -> Self {
        Self::new(invalid_rtt(), invalid_rtt(), INVALID_RTT_THROUGHPUT)
    }
}

impl NetworkQuality {
    /// `http_rtt` is the estimate of the round trip time at the HTTP layer.
    /// `transport_rtt` is the estimate of the round trip time at the transport
    /// layer. `downstream_throughput_kbps` is the estimate of the downstream
    /// throughput in kilobits per second.
    pub fn new(
        http_rtt: TimeDelta,
        transport_rtt: TimeDelta,
        downstream_throughput_kbps: i32,
    ) -> Self {
        let quality = Self {
            http_rtt,
            transport_rtt,
            downstream_throughput_kbps,
        };
        quality.verify_value_correctness();
        quality
    }

    /// Returns true if `self` is at least as fast as `other` for all parameters
    /// (HTTP RTT, transport RTT etc.).
    pub fn is_faster(&self, other: &NetworkQuality) -> bool {
        (self.http_rtt() == invalid_rtt()
            || other.http_rtt() == invalid_rtt()
            || self.http_rtt() <= other.http_rtt())
            && (self.transport_rtt() == invalid_rtt()
                || other.transport_rtt() == invalid_rtt()
                || self.transport_rtt() <= other.transport_rtt())
            && (self.downstream_throughput_kbps() == INVALID_RTT_THROUGHPUT
                || other.downstream_throughput_kbps() == INVALID_RTT_THROUGHPUT
                || self.downstream_throughput_kbps() >= other.downstream_throughput_kbps())
    }

    /// Returns the estimate of the round trip time at the HTTP layer.
    pub fn http_rtt(&self) -> TimeDelta {
        self.http_rtt
    }

    /// Sets the estimate of the round trip time at the HTTP layer.
    pub fn set_http_rtt(&mut self, http_rtt: TimeDelta) {
        self.http_rtt = http_rtt;
        debug_assert!(i64::from(INVALID_RTT_THROUGHPUT) <= self.http_rtt.in_millis());
    }

    /// Returns the estimate of the round trip time at the transport layer.
    pub fn transport_rtt(&self) -> TimeDelta {
        self.transport_rtt
    }

    /// Sets the estimate of the round trip time at the transport layer.
    pub fn set_transport_rtt(&mut self, transport_rtt: TimeDelta) {
        self.transport_rtt = transport_rtt;
        debug_assert!(i64::from(INVALID_RTT_THROUGHPUT) <= self.transport_rtt.in_millis());
    }

    /// Returns the estimate of the downstream throughput in Kbps (kilobits per
    /// second).
    pub fn downstream_throughput_kbps(&self) -> i32 {
        self.downstream_throughput_kbps
    }

    /// Sets the estimate of the downstream throughput in Kbps.
    pub fn set_downstream_throughput_kbps(&mut self, downstream_throughput_kbps: i32) {
        self.downstream_throughput_kbps = downstream_throughput_kbps;
        debug_assert!(INVALID_RTT_THROUGHPUT <= self.downstream_throughput_kbps);
    }

    /// Verifies that the value of network quality is within the expected range.
    fn verify_value_correctness(&self) {
        debug_assert!(i64::from(INVALID_RTT_THROUGHPUT) <= self.http_rtt.in_millis());
        debug_assert!(i64::from(INVALID_RTT_THROUGHPUT) <= self.transport_rtt.in_millis());
        debug_assert!(INVALID_RTT_THROUGHPUT <= self.downstream_throughput_kbps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_estimates() {
        let quality = NetworkQuality::default();
        assert_eq!(quality.http_rtt(), invalid_rtt());
        assert_eq!(quality.transport_rtt(), invalid_rtt());
        assert_eq!(quality.downstream_throughput_kbps(), INVALID_RTT_THROUGHPUT);
        assert_eq!(invalid_rtt(), TimeDelta::from_millis(-1));
    }

    #[test]
    fn is_faster_ignores_unavailable_estimates() {
        let unknown = NetworkQuality::default();
        let fast = NetworkQuality::new(
            TimeDelta::from_millis(100),
            TimeDelta::from_millis(50),
            1000,
        );
        let slow = NetworkQuality::new(
            TimeDelta::from_millis(300),
            TimeDelta::from_millis(150),
            100,
        );
        assert!(fast.is_faster(&slow));
        assert!(!slow.is_faster(&fast));
        // Unavailable values never make a network slower.
        assert!(unknown.is_faster(&slow));
        assert!(fast.is_faster(&unknown));
        assert!(slow.is_faster(&unknown));
    }

    #[test]
    fn is_faster_compares_each_parameter() {
        let low_rtt_low_throughput = NetworkQuality::new(
            TimeDelta::from_millis(100),
            TimeDelta::from_millis(100),
            100,
        );
        let high_rtt_high_throughput = NetworkQuality::new(
            TimeDelta::from_millis(200),
            TimeDelta::from_millis(200),
            1000,
        );
        assert!(!low_rtt_low_throughput.is_faster(&high_rtt_high_throughput));
        assert!(!high_rtt_high_throughput.is_faster(&low_rtt_low_throughput));
    }

    #[test]
    fn setters_update_values() {
        let mut quality = NetworkQuality::default();
        quality.set_http_rtt(TimeDelta::from_millis(10));
        quality.set_transport_rtt(TimeDelta::from_millis(20));
        quality.set_downstream_throughput_kbps(300);
        assert_eq!(quality.http_rtt(), TimeDelta::from_millis(10));
        assert_eq!(quality.transport_rtt(), TimeDelta::from_millis(20));
        assert_eq!(quality.downstream_throughput_kbps(), 300);
    }
}
