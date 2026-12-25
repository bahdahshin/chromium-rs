// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/network_quality_observation.h` and `.cc`.

use chromium_base::time::TimeTicks;

use crate::network_quality_estimator_util::IPHash;
use crate::network_quality_observation_source::{
    NetworkQualityObservationSource, ObservationCategory,
};

/// `Observation`: a measurement of a network quality metric, such as round trip
/// time or throughput, with the time it was taken and where it came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    /// Value of the observation.
    value: i32,
    /// Time when the observation was taken.
    timestamp: TimeTicks,
    /// Signal strength of the network when the observation was taken. `i32::MIN`
    /// when unavailable, otherwise between 0 and 4 (both inclusive).
    signal_strength: i32,
    /// The source of the observation.
    source: NetworkQualityObservationSource,
    /// A unique identifier for the remote host used for the measurement.
    host: Option<IPHash>,
}

impl Observation {
    /// Creates an observation with no host.
    pub fn new(
        value: i32,
        timestamp: TimeTicks,
        signal_strength: i32,
        source: NetworkQualityObservationSource,
    ) -> Self {
        Self::with_host(value, timestamp, signal_strength, source, None)
    }

    /// Creates an observation for the remote host `host`.
    pub fn with_host(
        value: i32,
        timestamp: TimeTicks,
        signal_strength: i32,
        source: NetworkQualityObservationSource,
        host: Option<IPHash>,
    ) -> Self {
        debug_assert!(!timestamp.is_null());
        debug_assert!(signal_strength == i32::MIN || (0..=4).contains(&signal_strength));
        Self {
            value,
            timestamp,
            signal_strength,
            source,
            host,
        }
    }

    /// Returns the value of the observation.
    pub fn value(&self) -> i32 {
        self.value
    }

    /// Returns the time when the observation was taken.
    pub fn timestamp(&self) -> TimeTicks {
        self.timestamp
    }

    /// Returns the signal strength when the observation was taken.
    pub fn signal_strength(&self) -> i32 {
        self.signal_strength
    }

    /// Returns the source of the observation.
    pub fn source(&self) -> NetworkQualityObservationSource {
        self.source
    }

    /// Returns the unique identifier of the remote host, if any.
    pub fn host(&self) -> Option<IPHash> {
        self.host
    }

    /// Returns the observation categories to which this observation belongs.
    pub fn get_observation_categories(&self) -> Vec<ObservationCategory> {
        use NetworkQualityObservationSource as Source;
        match self.source {
            Source::Http
            | Source::HttpCachedEstimate
            | Source::DefaultHttpFromPlatform
            | Source::DeprecatedHttpExternalEstimate => vec![ObservationCategory::Http],
            Source::TransportCachedEstimate
            | Source::DefaultTransportFromPlatform
            | Source::Tcp => vec![ObservationCategory::Transport],
            Source::Quic | Source::H2Pings => {
                vec![
                    ObservationCategory::Transport,
                    ObservationCategory::EndToEnd,
                ]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn now() -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_secs(1)
    }

    #[test]
    fn categories_follow_the_source() {
        let categories =
            |source| Observation::new(1, now(), i32::MIN, source).get_observation_categories();
        assert_eq!(
            categories(NetworkQualityObservationSource::Http),
            vec![ObservationCategory::Http]
        );
        assert_eq!(
            categories(NetworkQualityObservationSource::Tcp),
            vec![ObservationCategory::Transport]
        );
        assert_eq!(
            categories(NetworkQualityObservationSource::Quic),
            vec![
                ObservationCategory::Transport,
                ObservationCategory::EndToEnd
            ]
        );
        assert_eq!(
            categories(NetworkQualityObservationSource::H2Pings),
            vec![
                ObservationCategory::Transport,
                ObservationCategory::EndToEnd
            ]
        );
    }

    #[test]
    fn accessors_return_the_constructor_arguments() {
        let observation =
            Observation::with_host(42, now(), 3, NetworkQualityObservationSource::Http, Some(7));
        assert_eq!(observation.value(), 42);
        assert_eq!(observation.timestamp(), now());
        assert_eq!(observation.signal_strength(), 3);
        assert_eq!(observation.source(), NetworkQualityObservationSource::Http);
        assert_eq!(observation.host(), Some(7));
        assert_eq!(
            Observation::new(1, now(), 0, NetworkQualityObservationSource::Tcp).host(),
            None
        );
    }
}
