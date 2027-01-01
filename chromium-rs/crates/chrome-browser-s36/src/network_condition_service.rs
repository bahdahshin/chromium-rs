// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Estimates the upload rate from the downstream throughput that the network
//! quality tracker reports. Port of
//! `chrome/browser/policy/messaging_layer/upload/network_condition_service.{h,cc}`.
//!
//! The C++ subscribes to `g_browser_process->network_quality_tracker()` from
//! the UI thread, through a posted task, and it unsubscribes in a posted task
//! too. Here the subscription is made in [`NetworkConditionService::new`] and
//! removed in `Drop`, on the calling thread. The tracker is a
//! [`RttAndThroughputSource`], so the service does not need the browser
//! process.

use chromium_base::time::TimeDelta;
use services_network_s18::network_quality_tracker::{
    NetworkQualityTracker, RttAndThroughputEstimatesObserver,
};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The part of `network::NetworkQualityTracker` that this service uses:
/// `AddRTTAndThroughputEstimatesObserver` and
/// `RemoveRTTAndThroughputEstimatesObserver`.
pub trait RttAndThroughputSource {
    /// Adds `observer`. The source notifies it once with the current estimates.
    fn add_rtt_and_throughput_estimates_observer(
        &self,
        observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
    );

    /// Removes `observer`.
    fn remove_rtt_and_throughput_estimates_observer(
        &self,
        observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
    );

    /// `GetHttpRTT`.
    fn http_rtt(&self) -> TimeDelta;

    /// `GetTransportRTT`.
    fn transport_rtt(&self) -> TimeDelta;

    /// `GetDownstreamThroughputKbps`.
    fn downstream_throughput_kbps(&self) -> i32;
}

impl RttAndThroughputSource for NetworkQualityTracker {
    fn add_rtt_and_throughput_estimates_observer(
        &self,
        observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
    ) {
        NetworkQualityTracker::add_rtt_and_throughput_estimates_observer(self, observer);
    }

    fn remove_rtt_and_throughput_estimates_observer(
        &self,
        observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
    ) {
        NetworkQualityTracker::remove_rtt_and_throughput_estimates_observer(self, observer);
    }

    fn http_rtt(&self) -> TimeDelta {
        self.get_http_rtt()
    }

    fn transport_rtt(&self) -> TimeDelta {
        self.get_transport_rtt()
    }

    fn downstream_throughput_kbps(&self) -> i32 {
        self.get_downstream_throughput_kbps()
    }
}

/// `NetworkConditionService::NetworkConditionServiceImpl`: the observer that
/// keeps the upload rate.
pub struct NetworkConditionServiceImpl {
    /// The current upload rate, in bytes per second. It is `u64::MAX` before
    /// any estimate is given.
    upload_rate: AtomicU64,
}

impl NetworkConditionServiceImpl {
    fn new() -> Self {
        Self {
            upload_rate: AtomicU64::new(u64::MAX),
        }
    }

    /// `GetUploadRate`.
    pub fn get_upload_rate(&self) -> u64 {
        self.upload_rate.load(Ordering::SeqCst)
    }

    /// `ConvertKbpsToBytesPerSec`: kilobits per second to bytes per second.
    /// A negative value wraps, as the unsigned conversion of C++ does.
    pub fn convert_kbps_to_bytes_per_sec(kbps: i32) -> u64 {
        (kbps as u64).wrapping_mul(1024 / 8)
    }

    /// `SetUploadRateKbps`.
    fn set_upload_rate_kbps(&self, upload_rate_kbps: i32) {
        self.upload_rate.store(
            Self::convert_kbps_to_bytes_per_sec(upload_rate_kbps),
            Ordering::SeqCst,
        );
    }
}

impl RttAndThroughputEstimatesObserver for NetworkConditionServiceImpl {
    /// The download rate approximates the upload rate. They are generally of the
    /// same magnitude, which is enough for the purpose of the uploader.
    fn on_rtt_or_throughput_estimates_computed(
        &self,
        _http_rtt: TimeDelta,
        _transport_rtt: TimeDelta,
        downstream_throughput_kbps: i32,
    ) {
        self.set_upload_rate_kbps(downstream_throughput_kbps);
    }
}

/// `NetworkConditionService`: subscribes to the tracker while it lives.
pub struct NetworkConditionService {
    source: Rc<dyn RttAndThroughputSource>,
    impl_: Rc<NetworkConditionServiceImpl>,
    observer: Rc<dyn RttAndThroughputEstimatesObserver>,
}

impl NetworkConditionService {
    /// Subscribes to `source`. The upload rate is set from the current
    /// downstream throughput before the subscription, as in the C++.
    pub fn new(source: Rc<dyn RttAndThroughputSource>) -> Self {
        let impl_ = Rc::new(NetworkConditionServiceImpl::new());
        // The C++ simulates one notification with the current estimates, and
        // then subscribes.
        impl_.on_rtt_or_throughput_estimates_computed(
            source.http_rtt(),
            source.transport_rtt(),
            source.downstream_throughput_kbps(),
        );
        let observer: Rc<dyn RttAndThroughputEstimatesObserver> = impl_.clone();
        source.add_rtt_and_throughput_estimates_observer(&observer);
        Self {
            source,
            impl_,
            observer,
        }
    }

    /// `GetUploadRate`: the current upload rate, in bytes per second.
    pub fn get_upload_rate(&self) -> u64 {
        self.impl_.get_upload_rate()
    }
}

impl Drop for NetworkConditionService {
    fn drop(&mut self) {
        self.source
            .remove_rtt_and_throughput_estimates_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use std::cell::Cell;

    /// A source that holds its estimates and its observers.
    struct FakeSource {
        downstream_kbps: Cell<i32>,
        observers: ObserverList<dyn RttAndThroughputEstimatesObserver>,
    }

    impl FakeSource {
        fn new(downstream_kbps: i32) -> Self {
            Self {
                downstream_kbps: Cell::new(downstream_kbps),
                observers: ObserverList::default(),
            }
        }

        /// `ReportRTTsAndThroughputForTesting`.
        fn report(&self, downstream_kbps: i32) {
            self.downstream_kbps.set(downstream_kbps);
            self.observers.notify(|observer| {
                observer.on_rtt_or_throughput_estimates_computed(
                    TimeDelta::from_millis(100),
                    TimeDelta::from_millis(100),
                    downstream_kbps,
                );
            });
        }
    }

    impl RttAndThroughputSource for FakeSource {
        fn add_rtt_and_throughput_estimates_observer(
            &self,
            observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
        ) {
            self.observers.add(observer);
        }

        fn remove_rtt_and_throughput_estimates_observer(
            &self,
            observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
        ) {
            self.observers.remove(observer);
        }

        fn http_rtt(&self) -> TimeDelta {
            TimeDelta::from_millis(100)
        }

        fn transport_rtt(&self) -> TimeDelta {
            TimeDelta::from_millis(100)
        }

        fn downstream_throughput_kbps(&self) -> i32 {
            self.downstream_kbps.get()
        }
    }

    type Impl = NetworkConditionServiceImpl;

    const INIT_DOWNSTREAM_THROUGHPUT: i32 = 100;

    #[test]
    fn successful_initialization_and_update_and_destroy() {
        let source = Rc::new(FakeSource::new(INIT_DOWNSTREAM_THROUGHPUT));
        {
            let service = NetworkConditionService::new(source.clone());
            // The subscription sets the rate from the current throughput.
            assert_eq!(
                service.get_upload_rate(),
                Impl::convert_kbps_to_bytes_per_sec(INIT_DOWNSTREAM_THROUGHPUT)
            );
            assert!(!source.observers.is_empty());

            const NEW_DOWNSTREAM_THROUGHPUT: i32 = 200;
            source.report(NEW_DOWNSTREAM_THROUGHPUT);
            assert_eq!(
                service.get_upload_rate(),
                Impl::convert_kbps_to_bytes_per_sec(NEW_DOWNSTREAM_THROUGHPUT)
            );
        }
        // Dropping the service removes its observer.
        assert!(source.observers.is_empty());
    }

    #[test]
    fn rate_is_max_without_any_estimate() {
        assert_eq!(Impl::new().get_upload_rate(), u64::MAX);
    }

    #[test]
    fn convert_kbps_to_bytes_per_sec_uses_128_bytes_per_kilobit_unit() {
        assert_eq!(Impl::convert_kbps_to_bytes_per_sec(8), 1024);
        assert_eq!(Impl::convert_kbps_to_bytes_per_sec(0), 0);
    }
}
