// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/p2p/socket_throttler.h and .cc.
//!
//! The webrtc `DataRateLimiter` is not ported. [`DataRateLimiter`] is the
//! part of it that the throttler calls, and [`DataRateLimiterFactory`] stands
//! for its constructor. `webrtc::TimeNanos()` is passed in as `time_nanos`.

/// The calls of `webrtc::DataRateLimiter` that the throttler makes.
pub trait DataRateLimiter {
    /// `CanUse(packet_len, now)`: whether `packet_len` bytes may be sent at
    /// time `now`, in seconds.
    fn CanUse(&self, packet_len: usize, now: f64) -> bool;

    /// `Use(packet_len, now)`: records that `packet_len` bytes were sent at
    /// time `now`, in seconds.
    fn Use(&mut self, packet_len: usize, now: f64);
}

/// Makes a `webrtc::DataRateLimiter(bandwidth_kbps, window)`.
pub trait DataRateLimiterFactory {
    fn create(&self, bandwidth_kbps: i32, window: f64) -> Box<dyn DataRateLimiter>;
}

/// `kMaxIceMessageBandwidth`.
const kMaxIceMessageBandwidth: i32 = 256 * 1024;

/// `kNumNanosecsPerSec`.
const kNumNanosecsPerSec: f64 = 1_000_000_000.0;

/// `P2PMessageThrottler`.
pub struct P2PMessageThrottler {
    factory: Box<dyn DataRateLimiterFactory>,
    rate_limiter_: Box<dyn DataRateLimiter>,
}

impl P2PMessageThrottler {
    /// `P2PMessageThrottler()`: starts with the maximum ICE message bandwidth.
    pub fn new(factory: Box<dyn DataRateLimiterFactory>) -> Self {
        let rate_limiter_ = factory.create(kMaxIceMessageBandwidth, 1.0);
        Self {
            factory,
            rate_limiter_,
        }
    }

    /// `SetSendIceBandwidth(bandwidth_kbps)`: replaces the rate limiter.
    pub fn SetSendIceBandwidth(&mut self, bandwidth_kbps: i32) {
        self.rate_limiter_ = self.factory.create(bandwidth_kbps, 1.0);
    }

    /// `DropNextPacket(packet_len)`. `time_nanos` stands for
    /// `webrtc::TimeNanos()`. Returns true if the packet must be dropped.
    pub fn DropNextPacket(&mut self, packet_len: usize, time_nanos: i64) -> bool {
        let now = time_nanos as f64 / kNumNanosecsPerSec;
        if !self.rate_limiter_.CanUse(packet_len, now) {
            // Exceeding the send rate, this packet should be dropped.
            return true;
        }

        self.rate_limiter_.Use(packet_len, now);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Allows a packet while `budget` bytes are left, and records the calls.
    struct FakeLimiter {
        budget: usize,
        used: Rc<RefCell<Vec<(usize, f64)>>>,
    }

    impl DataRateLimiter for FakeLimiter {
        fn CanUse(&self, packet_len: usize, _now: f64) -> bool {
            packet_len <= self.budget
        }
        fn Use(&mut self, packet_len: usize, now: f64) {
            self.budget -= packet_len;
            self.used.borrow_mut().push((packet_len, now));
        }
    }

    /// Records the bandwidths and windows that the throttler asks for.
    struct FakeFactory {
        created: Rc<RefCell<Vec<(i32, f64)>>>,
        used: Rc<RefCell<Vec<(usize, f64)>>>,
    }

    impl DataRateLimiterFactory for FakeFactory {
        fn create(&self, bandwidth_kbps: i32, window: f64) -> Box<dyn DataRateLimiter> {
            self.created.borrow_mut().push((bandwidth_kbps, window));
            Box::new(FakeLimiter {
                budget: usize::try_from(bandwidth_kbps).unwrap_or(0),
                used: Rc::clone(&self.used),
            })
        }
    }

    type Created = Rc<RefCell<Vec<(i32, f64)>>>;
    type Used = Rc<RefCell<Vec<(usize, f64)>>>;

    fn throttler() -> (P2PMessageThrottler, Created, Used) {
        let created = Rc::new(RefCell::new(Vec::new()));
        let used = Rc::new(RefCell::new(Vec::new()));
        let factory = FakeFactory {
            created: Rc::clone(&created),
            used: Rc::clone(&used),
        };
        (P2PMessageThrottler::new(Box::new(factory)), created, used)
    }

    #[test]
    fn constructor_uses_max_ice_bandwidth_and_unit_window() {
        let (_throttler, created, _used) = throttler();
        assert_eq!(vec![(262_144, 1.0)], *created.borrow());
    }

    #[test]
    fn drops_packets_over_the_rate() {
        let (mut throttler, _created, used) = throttler();
        // The fake allows 262144 bytes, so 262144 bytes pass and one more drops.
        assert!(!throttler.DropNextPacket(262_144, 2_500_000_000));
        assert!(throttler.DropNextPacket(1, 2_500_000_000));
        assert_eq!(vec![(262_144, 2.5)], *used.borrow());
    }

    #[test]
    fn set_send_ice_bandwidth_replaces_the_limiter() {
        let (mut throttler, created, _used) = throttler();
        throttler.SetSendIceBandwidth(10);
        assert_eq!(vec![(262_144, 1.0), (10, 1.0)], *created.borrow());
        assert!(!throttler.DropNextPacket(10, 0));
        assert!(throttler.DropNextPacket(1, 0));
    }
}
