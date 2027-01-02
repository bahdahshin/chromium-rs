// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/inter_process_time_ticks_converter.h`,
//! with the out-of-line functions of
//! `third_party/blink/common/loader/inter_process_time_ticks_converter.cc`.
//!
//! The C++ tag types `SiteSpecificTimeLocalTag` and `SiteSpecificTimeRemoteTag`
//! are the empty types [`SiteSpecificTimeLocalTag`] and
//! [`SiteSpecificTimeRemoteTag`]. The `DCHECK`s are `debug_assert!`s.

use chromium_base::time::{TimeDelta, TimeTicks};
use std::fmt;
use std::marker::PhantomData;

/// `SiteSpecificTimeLocalTag`: tag of the times of this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SiteSpecificTimeLocalTag {}

/// `SiteSpecificTimeRemoteTag`: tag of the times of the other process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SiteSpecificTimeRemoteTag {}

/// `SiteSpecificTimeDelta<T>`: a `TimeDelta` that is tagged with a site.
pub struct SiteSpecificTimeDelta<T> {
    delta: TimeDelta,
    _tag: PhantomData<T>,
}

impl<T> SiteSpecificTimeDelta<T> {
    fn new(delta: TimeDelta) -> Self {
        Self {
            delta,
            _tag: PhantomData,
        }
    }

    /// `SiteSpecificTimeDelta::FromTimeDelta`.
    pub fn from_time_delta(delta: TimeDelta) -> Self {
        Self::new(delta)
    }

    /// `SiteSpecificTimeDelta::FromMicroseconds`.
    pub fn from_microseconds(usec: i64) -> Self {
        Self::new(TimeDelta::from_micros(usec))
    }

    /// `SiteSpecificTimeDelta::ToTimeDelta`.
    pub fn to_time_delta(self) -> TimeDelta {
        self.delta
    }
}

impl<T> Default for SiteSpecificTimeDelta<T> {
    fn default() -> Self {
        Self::new(TimeDelta::ZERO)
    }
}

impl<T> Clone for SiteSpecificTimeDelta<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for SiteSpecificTimeDelta<T> {}

impl<T> PartialEq for SiteSpecificTimeDelta<T> {
    fn eq(&self, rhs: &Self) -> bool {
        self.delta == rhs.delta
    }
}

impl<T> Eq for SiteSpecificTimeDelta<T> {}

impl<T> PartialOrd for SiteSpecificTimeDelta<T> {
    fn partial_cmp(&self, rhs: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(rhs))
    }
}

impl<T> Ord for SiteSpecificTimeDelta<T> {
    fn cmp(&self, rhs: &Self) -> std::cmp::Ordering {
        self.delta.cmp(&rhs.delta)
    }
}

impl<T> fmt::Debug for SiteSpecificTimeDelta<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SiteSpecificTimeDelta({:?})", self.delta)
    }
}

/// `SiteSpecificTimeTicks<T>`: a `TimeTicks` that is tagged with a site.
pub struct SiteSpecificTimeTicks<T> {
    time_ticks: TimeTicks,
    _tag: PhantomData<T>,
}

impl<T> SiteSpecificTimeTicks<T> {
    fn new(time_ticks: TimeTicks) -> Self {
        Self {
            time_ticks,
            _tag: PhantomData,
        }
    }

    /// `SiteSpecificTimeTicks::FromTimeTicks`.
    pub fn from_time_ticks(time_ticks: TimeTicks) -> Self {
        Self::new(time_ticks)
    }

    /// `SiteSpecificTimeTicks::ToTimeTicks`.
    pub fn to_time_ticks(self) -> TimeTicks {
        self.time_ticks
    }

    /// `SiteSpecificTimeTicks::is_null`.
    pub fn is_null(self) -> bool {
        self.time_ticks.is_null()
    }
}

impl<T> Default for SiteSpecificTimeTicks<T> {
    fn default() -> Self {
        Self::new(TimeTicks::default())
    }
}

impl<T> Clone for SiteSpecificTimeTicks<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for SiteSpecificTimeTicks<T> {}

impl<T> PartialEq for SiteSpecificTimeTicks<T> {
    fn eq(&self, rhs: &Self) -> bool {
        self.time_ticks == rhs.time_ticks
    }
}

impl<T> Eq for SiteSpecificTimeTicks<T> {}

impl<T> PartialOrd for SiteSpecificTimeTicks<T> {
    fn partial_cmp(&self, rhs: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(rhs))
    }
}

impl<T> Ord for SiteSpecificTimeTicks<T> {
    fn cmp(&self, rhs: &Self) -> std::cmp::Ordering {
        self.time_ticks.cmp(&rhs.time_ticks)
    }
}

impl<T> fmt::Debug for SiteSpecificTimeTicks<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SiteSpecificTimeTicks({:?})", self.time_ticks)
    }
}

impl<T> std::ops::Add<SiteSpecificTimeDelta<T>> for SiteSpecificTimeTicks<T> {
    type Output = Self;
    fn add(self, delta: SiteSpecificTimeDelta<T>) -> Self {
        Self::new(self.time_ticks + delta.to_time_delta())
    }
}

impl<T> std::ops::Sub for SiteSpecificTimeTicks<T> {
    type Output = SiteSpecificTimeDelta<T>;
    fn sub(self, rhs: Self) -> SiteSpecificTimeDelta<T> {
        SiteSpecificTimeDelta::from_time_delta(self.time_ticks - rhs.time_ticks)
    }
}

/// `LocalTimeTicks`.
pub type LocalTimeTicks = SiteSpecificTimeTicks<SiteSpecificTimeLocalTag>;
/// `LocalTimeDelta`.
pub type LocalTimeDelta = SiteSpecificTimeDelta<SiteSpecificTimeLocalTag>;
/// `RemoteTimeTicks`.
pub type RemoteTimeTicks = SiteSpecificTimeTicks<SiteSpecificTimeRemoteTag>;
/// `RemoteTimeDelta`.
pub type RemoteTimeDelta = SiteSpecificTimeDelta<SiteSpecificTimeRemoteTag>;

/// `blink::InterProcessTimeTicksConverter`: converts remote times into local
/// times, by centring or scaling the remote range into the local range.
#[derive(Clone, Copy, Debug)]
pub struct InterProcessTimeTicksConverter {
    local_base_time: LocalTimeTicks,
    local_range: LocalTimeDelta,
    range_conversion_rate: f64,
    remote_lower_bound: RemoteTimeTicks,
    remote_upper_bound: RemoteTimeTicks,
}

impl InterProcessTimeTicksConverter {
    /// The constructor of the C++ class.
    pub fn new(
        local_lower_bound: LocalTimeTicks,
        local_upper_bound: LocalTimeTicks,
        remote_lower_bound: RemoteTimeTicks,
        remote_upper_bound: RemoteTimeTicks,
    ) -> Self {
        let local_range = local_upper_bound - local_lower_bound;
        let remote_range = remote_upper_bound - remote_lower_bound;
        debug_assert!(LocalTimeDelta::default() <= local_range);
        debug_assert!(RemoteTimeDelta::default() <= remote_range);
        if remote_range.to_time_delta() <= local_range.to_time_delta() {
            // We fit! Center the source range on the target range.
            let diff = local_range.to_time_delta() - remote_range.to_time_delta();
            let local_base_time = local_lower_bound
                + LocalTimeDelta::from_time_delta(TimeDelta::from_micros(diff.in_micros() / 2));
            let converter = Self {
                local_base_time,
                local_range,
                range_conversion_rate: 1.0,
                remote_lower_bound,
                remote_upper_bound,
            };
            // When converting times, remote bounds should fall within local bounds.
            debug_assert!(local_lower_bound <= converter.to_local_time_ticks(remote_lower_bound));
            debug_assert!(converter.to_local_time_ticks(remote_upper_bound) <= local_upper_bound);
            return converter;
        }
        // Interpolate values so that remote range will be will exactly fit into
        // the local range, if possible.
        debug_assert!(remote_range.to_time_delta().in_micros() > 0);
        let range_conversion_rate = local_range.to_time_delta().in_micros() as f64
            / remote_range.to_time_delta().in_micros() as f64;
        Self {
            local_base_time: local_lower_bound,
            local_range,
            range_conversion_rate,
            remote_lower_bound,
            remote_upper_bound,
        }
    }

    /// `InterProcessTimeTicksConverter::ToLocalTimeTicks`.
    pub fn to_local_time_ticks(&self, remote_time_ticks: RemoteTimeTicks) -> LocalTimeTicks {
        // If input time is "null", return another "null" time.
        if remote_time_ticks.is_null() {
            return LocalTimeTicks::default();
        }
        let remote_delta = remote_time_ticks - self.remote_lower_bound;
        debug_assert!(remote_time_ticks <= self.remote_upper_bound);
        self.local_base_time + self.to_local_time_delta(remote_delta)
    }

    /// `InterProcessTimeTicksConverter::ToLocalTimeDelta`.
    pub fn to_local_time_delta(&self, remote_delta: RemoteTimeDelta) -> LocalTimeDelta {
        debug_assert!(self.remote_lower_bound + remote_delta <= self.remote_upper_bound);
        // For remote times that come before remote time range, apply just time
        // offset and ignore scaling, so as to avoid extrapolation error for
        // values long in the past.
        if remote_delta <= RemoteTimeDelta::default() {
            return LocalTimeDelta::from_time_delta(remote_delta.to_time_delta());
        }
        let scaled = remote_delta.to_time_delta().in_micros() as f64 * self.range_conversion_rate;
        let scaled = LocalTimeDelta::from_time_delta(TimeDelta::from_micros(scaled as i64));
        std::cmp::min(self.local_range, scaled)
    }

    /// `InterProcessTimeTicksConverter::GetSkewForMetrics`.
    pub fn get_skew_for_metrics(&self) -> TimeDelta {
        self.remote_lower_bound.to_time_ticks() - self.local_base_time.to_time_ticks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(usec: i64) -> LocalTimeTicks {
        LocalTimeTicks::from_time_ticks(TimeTicks::from_origin(TimeDelta::from_micros(usec)))
    }

    /// Remote times start at 10000 us, so that the bounds are not null.
    fn remote(usec: i64) -> RemoteTimeTicks {
        RemoteTimeTicks::from_time_ticks(TimeTicks::from_origin(TimeDelta::from_micros(
            10000 + usec,
        )))
    }

    #[test]
    fn remote_range_that_fits_is_centred() {
        // Local range 1000 us, remote range 400 us: base is lower + (600 / 2).
        let c =
            InterProcessTimeTicksConverter::new(local(1000), local(2000), remote(0), remote(400));
        assert_eq!(
            c.get_skew_for_metrics(),
            TimeDelta::from_micros(10000 - 1300)
        );
        assert_eq!(c.to_local_time_ticks(remote(0)), local(1300));
        assert_eq!(c.to_local_time_ticks(remote(400)), local(1700));
    }

    #[test]
    fn remote_range_that_does_not_fit_is_scaled() {
        // Local range 100 us, remote range 400 us: rate 0.25.
        let c =
            InterProcessTimeTicksConverter::new(local(1000), local(1100), remote(0), remote(400));
        assert_eq!(c.to_local_time_ticks(remote(0)), local(1000));
        assert_eq!(c.to_local_time_ticks(remote(200)), local(1050));
        assert_eq!(c.to_local_time_ticks(remote(400)), local(1100));
    }

    #[test]
    fn null_remote_time_gives_null_local_time() {
        let c =
            InterProcessTimeTicksConverter::new(local(1000), local(2000), remote(0), remote(400));
        assert!(c.to_local_time_ticks(RemoteTimeTicks::default()).is_null());
    }

    #[test]
    fn times_before_the_remote_range_keep_their_offset() {
        // Remote times before the lower bound are not scaled.
        let c =
            InterProcessTimeTicksConverter::new(local(1000), local(1100), remote(100), remote(500));
        let delta = RemoteTimeDelta::from_microseconds(-50);
        assert_eq!(
            c.to_local_time_delta(delta),
            LocalTimeDelta::from_microseconds(-50)
        );
    }
}
