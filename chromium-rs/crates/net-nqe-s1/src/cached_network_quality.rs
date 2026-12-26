// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/cached_network_quality.h` and `.cc`.

use chromium_base::time::TimeTicks;

use crate::effective_connection_type::EffectiveConnectionType;
use crate::network_quality::NetworkQuality;
use crate::time_ticks_now;

/// `CachedNetworkQuality`: the quality of a previously seen network.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CachedNetworkQuality {
    /// Time when this cache entry was last updated.
    last_update_time: TimeTicks,
    /// Quality of this cached network.
    network_quality: NetworkQuality,
    /// Effective connection type of the cached network.
    effective_connection_type: EffectiveConnectionType,
}

impl Default for CachedNetworkQuality {
    /// The default constructor: no update time, default quality, and an
    /// unknown effective connection type.
    fn default() -> Self {
        Self {
            last_update_time: TimeTicks::default(),
            network_quality: NetworkQuality::default(),
            effective_connection_type: EffectiveConnectionType::Unknown,
        }
    }
}

impl CachedNetworkQuality {
    /// Creates an entry for `effective_connection_type`, updated now, with the
    /// default network quality.
    pub fn from_effective_connection_type(
        effective_connection_type: EffectiveConnectionType,
    ) -> Self {
        Self::new(
            time_ticks_now(),
            NetworkQuality::default(),
            effective_connection_type,
        )
    }

    /// `last_update_time` is the time when the `network_quality` was computed.
    pub fn new(
        last_update_time: TimeTicks,
        network_quality: NetworkQuality,
        effective_connection_type: EffectiveConnectionType,
    ) -> Self {
        Self {
            last_update_time,
            network_quality,
            effective_connection_type,
        }
    }

    /// Returns the network quality associated with this cached entry.
    pub fn network_quality(&self) -> &NetworkQuality {
        &self.network_quality
    }

    /// Returns true if this cache entry was updated before
    /// `cached_network_quality`.
    pub fn older_than(&self, cached_network_quality: &CachedNetworkQuality) -> bool {
        self.last_update_time < cached_network_quality.last_update_time
    }

    /// Returns the time when this cache entry was last updated.
    pub fn last_update_time(&self) -> TimeTicks {
        self.last_update_time
    }

    /// Returns the effective connection type of the cached network.
    pub fn effective_connection_type(&self) -> EffectiveConnectionType {
        self.effective_connection_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    #[test]
    fn default_is_unknown_and_never_updated() {
        let cached = CachedNetworkQuality::default();
        assert_eq!(
            cached.effective_connection_type(),
            EffectiveConnectionType::Unknown
        );
        assert!(cached.last_update_time().is_null());
        assert_eq!(cached.network_quality(), &NetworkQuality::default());
    }

    #[test]
    fn older_than_compares_update_times() {
        let start = TimeTicks::default() + TimeDelta::from_secs(10);
        let earlier = CachedNetworkQuality::new(
            start,
            NetworkQuality::default(),
            EffectiveConnectionType::FourG,
        );
        let later = CachedNetworkQuality::new(
            start + TimeDelta::from_secs(1),
            NetworkQuality::default(),
            EffectiveConnectionType::FourG,
        );
        assert!(earlier.older_than(&later));
        assert!(!later.older_than(&earlier));
        assert!(!earlier.older_than(&earlier));
    }

    #[test]
    fn from_effective_connection_type_keeps_the_type_and_is_updated_now() {
        let before = time_ticks_now();
        let cached =
            CachedNetworkQuality::from_effective_connection_type(EffectiveConnectionType::ThreeG);
        let after = time_ticks_now();
        assert_eq!(
            cached.effective_connection_type(),
            EffectiveConnectionType::ThreeG
        );
        assert_eq!(cached.network_quality(), &NetworkQuality::default());
        assert!(before <= cached.last_update_time());
        assert!(cached.last_update_time() <= after);
    }
}
