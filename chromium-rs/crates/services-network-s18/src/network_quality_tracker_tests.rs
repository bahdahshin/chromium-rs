// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`crate::network_quality_tracker`], the port of
//! `network_quality_tracker_unittest.cc`.
//!
//! The C++ test runs the real network service and its network quality
//! estimator. Here the service is a fake: it hands out a fake estimator
//! manager, which sends the estimates of the network quality estimator for each
//! effective connection type. The values are the typical ones that the C++
//! test names (450 ms, 400 ms and 400 kbps for 3G; 1800 ms, 1500 ms and 75 kbps
//! for 2G). For an unknown type the estimator reports no RTT and no bandwidth,
//! as the C++ estimator does, and the tracker turns those into 0 and the
//! maximum bandwidth. The tests check the tracker and its observers.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::{RunLoop, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::network_quality_estimator_manager::{
    NetworkQualityEstimatorManager, NetworkQualityEstimatorManagerClient,
};
use net_nqe_s1::effective_connection_type::EffectiveConnectionType;

use crate::network_quality_tracker::{
    effective_connection_type_to_wire, EffectiveConnectionTypeObserver, NetworkQualityTracker,
    NetworkServiceQualityEstimators, RttAndThroughputEstimatesObserver,
};

/// The estimates of the fake estimator for each type: HTTP RTT, transport RTT
/// and downstream bandwidth. An unknown type reports unavailable values.
fn simulated_estimates(
    effective_connection_type: EffectiveConnectionType,
) -> (TimeDelta, TimeDelta, i32) {
    match effective_connection_type {
        EffectiveConnectionType::ThreeG => (
            TimeDelta::from_millis(450),
            TimeDelta::from_millis(400),
            400,
        ),
        EffectiveConnectionType::TwoG => (
            TimeDelta::from_millis(1800),
            TimeDelta::from_millis(1500),
            75,
        ),
        _ => (TimeDelta::from_millis(-1), TimeDelta::from_millis(-1), -1),
    }
}

/// The estimator manager of the fake service. It keeps the remote end of the
/// client that asked for notifications.
struct FakeEstimatorManager {
    queue: TaskQueue,
    client: RefCell<Option<Remote<dyn NetworkQualityEstimatorManagerClient>>>,
}

impl FakeEstimatorManager {
    /// `SimulateNetworkQualityChangeForTesting`: queues the estimates for the
    /// type. The task runs after the requests that are already queued, so the
    /// client has been given to the manager by then. The client receives the
    /// estimates on the queue.
    fn simulate_network_quality_change(
        self: &Rc<Self>,
        effective_connection_type: EffectiveConnectionType,
    ) {
        let manager = self.clone();
        let wire = effective_connection_type_to_wire(effective_connection_type);
        let (http_rtt, transport_rtt, bandwidth_kbps) =
            simulated_estimates(effective_connection_type);
        let _task = self.queue.post(move || {
            if let Some(client) = manager.client.borrow().as_ref() {
                client.call(move |client| {
                    client.on_network_quality_changed(
                        wire,
                        http_rtt,
                        transport_rtt,
                        bandwidth_kbps,
                    );
                });
            }
        });
    }
}

impl NetworkQualityEstimatorManager for FakeEstimatorManager {
    fn request_notifications(
        &self,
        client: PendingRemote<dyn NetworkQualityEstimatorManagerClient>,
    ) {
        *self.client.borrow_mut() = Some(client.bind());
    }
}

/// The fake network service. It keeps the receivers of its managers.
struct FakeNetworkService {
    manager: Rc<FakeEstimatorManager>,
    receivers: RefCell<Vec<Receiver<dyn NetworkQualityEstimatorManager>>>,
}

impl NetworkServiceQualityEstimators for FakeNetworkService {
    fn get_network_quality_estimator_manager(
        &self,
        receiver: PendingReceiver<dyn NetworkQualityEstimatorManager>,
    ) {
        let manager: Rc<dyn NetworkQualityEstimatorManager> = self.manager.clone();
        self.receivers.borrow_mut().push(receiver.bind(manager));
    }
}

/// `TestEffectiveConnectionTypeObserver`.
struct TestEctObserver {
    tracker: Rc<NetworkQualityTracker>,
    num_notifications: Cell<usize>,
    expected: Cell<Option<EffectiveConnectionType>>,
    effective_connection_type: Cell<EffectiveConnectionType>,
    quit: RefCell<Option<Box<dyn Fn()>>>,
}

impl TestEctObserver {
    fn new(tracker: &Rc<NetworkQualityTracker>) -> Rc<Self> {
        let observer = Rc::new(Self {
            tracker: tracker.clone(),
            num_notifications: Cell::new(0),
            expected: Cell::new(None),
            effective_connection_type: Cell::new(EffectiveConnectionType::Unknown),
            quit: RefCell::new(None),
        });
        let as_dyn: Rc<dyn EffectiveConnectionTypeObserver> = observer.clone();
        tracker.add_effective_connection_type_observer(&as_dyn);
        observer
    }

    fn as_dyn(self: &Rc<Self>) -> Rc<dyn EffectiveConnectionTypeObserver> {
        self.clone()
    }

    /// `WaitForNotification`: runs the queue until the expected type arrives.
    fn wait_for_notification(&self, queue: &TaskQueue, expected: EffectiveConnectionType) {
        if expected == self.effective_connection_type.get() {
            return;
        }
        self.expected.set(Some(expected));
        let run_loop = RunLoop::default();
        *self.quit.borrow_mut() = Some(Box::new(run_loop.quit_closure()));
        assert!(run_loop.run(queue), "the notification did not arrive");
        *self.quit.borrow_mut() = None;
    }
}

impl EffectiveConnectionTypeObserver for TestEctObserver {
    fn on_effective_connection_type_changed(
        &self,
        effective_connection_type: EffectiveConnectionType,
    ) {
        assert_eq!(
            effective_connection_type,
            self.tracker.get_effective_connection_type()
        );
        self.num_notifications.set(self.num_notifications.get() + 1);
        self.effective_connection_type
            .set(effective_connection_type);
        if self.expected.get() == Some(effective_connection_type) {
            if let Some(quit) = self.quit.borrow().as_ref() {
                quit();
            }
        }
    }
}

/// `TestRTTAndThroughputEstimatesObserver`.
struct TestRttObserver {
    tracker: Rc<NetworkQualityTracker>,
    num_notifications: Cell<usize>,
    http_rtt: Cell<TimeDelta>,
    transport_rtt: Cell<TimeDelta>,
    downstream_throughput_kbps: Cell<i32>,
    wait_for_http_rtt: Cell<TimeDelta>,
    quit: RefCell<Option<Box<dyn Fn()>>>,
}

impl TestRttObserver {
    fn new(tracker: &Rc<NetworkQualityTracker>) -> Rc<Self> {
        let observer = Rc::new(Self {
            tracker: tracker.clone(),
            num_notifications: Cell::new(0),
            http_rtt: Cell::new(TimeDelta::ZERO),
            transport_rtt: Cell::new(TimeDelta::ZERO),
            downstream_throughput_kbps: Cell::new(i32::MAX),
            wait_for_http_rtt: Cell::new(TimeDelta::ZERO),
            quit: RefCell::new(None),
        });
        let as_dyn: Rc<dyn RttAndThroughputEstimatesObserver> = observer.clone();
        tracker.add_rtt_and_throughput_estimates_observer(&as_dyn);
        observer
    }

    /// `WaitForNotification`: runs the queue until the HTTP RTT arrives.
    fn wait_for_notification(&self, queue: &TaskQueue, expected_http_rtt: TimeDelta) {
        assert_ne!(TimeDelta::ZERO, expected_http_rtt);
        self.wait_for_http_rtt.set(expected_http_rtt);
        if expected_http_rtt == self.http_rtt.get() {
            return;
        }
        let run_loop = RunLoop::default();
        *self.quit.borrow_mut() = Some(Box::new(run_loop.quit_closure()));
        assert!(run_loop.run(queue), "the notification did not arrive");
        assert_eq!(expected_http_rtt, self.http_rtt.get());
        *self.quit.borrow_mut() = None;
    }

    /// `VerifyNetworkQualityMatchesWithTracker`.
    fn verify_network_quality_matches_with_tracker(&self) {
        assert_eq!(self.tracker.get_http_rtt(), self.http_rtt.get());
        assert_eq!(self.tracker.get_transport_rtt(), self.transport_rtt.get());
        assert_eq!(
            self.tracker.get_downstream_throughput_kbps(),
            self.downstream_throughput_kbps.get()
        );
    }
}

impl RttAndThroughputEstimatesObserver for TestRttObserver {
    fn on_rtt_or_throughput_estimates_computed(
        &self,
        http_rtt: TimeDelta,
        transport_rtt: TimeDelta,
        downstream_throughput_kbps: i32,
    ) {
        assert_eq!(http_rtt, self.tracker.get_http_rtt());
        assert_eq!(transport_rtt, self.tracker.get_transport_rtt());
        assert_eq!(
            downstream_throughput_kbps,
            self.tracker.get_downstream_throughput_kbps()
        );
        self.num_notifications.set(self.num_notifications.get() + 1);
        self.http_rtt.set(http_rtt);
        self.transport_rtt.set(transport_rtt);
        self.downstream_throughput_kbps
            .set(downstream_throughput_kbps);
        if http_rtt == self.wait_for_http_rtt.get() {
            if let Some(quit) = self.quit.borrow().as_ref() {
                quit();
            }
        }
    }
}

/// The fixture of `NetworkQualityTrackerTest`: a queue, the fake service, the
/// tracker, and one observer of each kind.
struct Fixture {
    queue: TaskQueue,
    manager: Rc<FakeEstimatorManager>,
    tracker: Rc<NetworkQualityTracker>,
    ect_observer: Rc<TestEctObserver>,
    rtt_observer: Rc<TestRttObserver>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let manager = Rc::new(FakeEstimatorManager {
            queue: queue.clone(),
            client: RefCell::new(None),
        });
        let service: Rc<dyn NetworkServiceQualityEstimators> = Rc::new(FakeNetworkService {
            manager: manager.clone(),
            receivers: RefCell::new(Vec::new()),
        });
        let tracker = Rc::new(NetworkQualityTracker::new(&queue, move || {
            Some(service.clone())
        }));
        let ect_observer = TestEctObserver::new(&tracker);
        let rtt_observer = TestRttObserver::new(&tracker);
        Self {
            queue,
            manager,
            tracker,
            ect_observer,
            rtt_observer,
        }
    }

    /// `SimulateEffectiveConnectionTypeChange`.
    fn simulate(&self, effective_connection_type: EffectiveConnectionType) {
        self.manager
            .simulate_network_quality_change(effective_connection_type);
    }

    /// `base::RunLoop().RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }
}

use EffectiveConnectionType::{ThreeG, TwoG, Unknown};

#[test]
fn ect_observer_notified() {
    let f = Fixture::new();
    assert_eq!(Unknown, f.ect_observer.effective_connection_type.get());
    f.simulate(ThreeG);
    f.ect_observer.wait_for_notification(&f.queue, ThreeG);
    assert_eq!(ThreeG, f.ect_observer.effective_connection_type.get());
    assert_eq!(TimeDelta::from_millis(450), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(400), f.tracker.get_transport_rtt());
    assert_eq!(400, f.tracker.get_downstream_throughput_kbps());
    f.run_until_idle();
    assert_eq!(1, f.ect_observer.num_notifications.get());

    f.simulate(TwoG);
    f.ect_observer.wait_for_notification(&f.queue, TwoG);
    assert_eq!(TwoG, f.ect_observer.effective_connection_type.get());
    assert_eq!(TimeDelta::from_millis(1800), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(1500), f.tracker.get_transport_rtt());
    assert_eq!(75, f.tracker.get_downstream_throughput_kbps());
    f.run_until_idle();
    assert_eq!(2, f.ect_observer.num_notifications.get());
}

#[test]
fn ect_observer_notified_unknown() {
    let f = Fixture::new();
    f.simulate(ThreeG);
    f.ect_observer.wait_for_notification(&f.queue, ThreeG);
    assert_eq!(TimeDelta::from_millis(450), f.tracker.get_http_rtt());
    f.run_until_idle();
    assert_eq!(1, f.ect_observer.num_notifications.get());

    f.simulate(Unknown);
    f.ect_observer.wait_for_notification(&f.queue, Unknown);
    assert_eq!(Unknown, f.ect_observer.effective_connection_type.get());
    assert_eq!(TimeDelta::ZERO, f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::ZERO, f.tracker.get_transport_rtt());
    assert_eq!(i32::MAX, f.tracker.get_downstream_throughput_kbps());
}

#[test]
fn rtt_throughput_observer_notified() {
    let f = Fixture::new();
    // One notification is received as soon as the observer is registered.
    assert_eq!(1, f.rtt_observer.num_notifications.get());
    f.simulate(ThreeG);
    f.rtt_observer
        .wait_for_notification(&f.queue, TimeDelta::from_millis(450));
    assert_eq!(TimeDelta::from_millis(450), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(400), f.tracker.get_transport_rtt());
    assert_eq!(400, f.tracker.get_downstream_throughput_kbps());
    f.rtt_observer.verify_network_quality_matches_with_tracker();
    assert_eq!(2, f.rtt_observer.num_notifications.get());

    f.simulate(TwoG);
    f.rtt_observer.verify_network_quality_matches_with_tracker();
    f.rtt_observer
        .wait_for_notification(&f.queue, TimeDelta::from_millis(1800));
    assert_eq!(TimeDelta::from_millis(1800), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(1500), f.tracker.get_transport_rtt());
    assert_eq!(75, f.tracker.get_downstream_throughput_kbps());
    assert_eq!(3, f.rtt_observer.num_notifications.get());
}

#[test]
fn ect_observer_notified_on_addition() {
    let f = Fixture::new();
    f.simulate(ThreeG);
    f.ect_observer.wait_for_notification(&f.queue, ThreeG);
    assert_eq!(ThreeG, f.ect_observer.effective_connection_type.get());
    assert_eq!(1, f.ect_observer.num_notifications.get());

    let ect_observer_2 = TestEctObserver::new(&f.tracker);
    // The new observer is told the current type at once, without a queue run.
    assert_eq!(ThreeG, ect_observer_2.effective_connection_type.get());
    ect_observer_2.wait_for_notification(&f.queue, ThreeG);
    assert_eq!(ThreeG, ect_observer_2.effective_connection_type.get());
}

#[test]
fn rtt_throughput_observer_notified_on_addition() {
    let f = Fixture::new();
    f.simulate(ThreeG);
    f.rtt_observer
        .wait_for_notification(&f.queue, TimeDelta::from_millis(450));
    assert_eq!(TimeDelta::from_millis(450), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(400), f.tracker.get_transport_rtt());
    assert_eq!(400, f.tracker.get_downstream_throughput_kbps());
    f.rtt_observer.verify_network_quality_matches_with_tracker();
    assert_eq!(2, f.rtt_observer.num_notifications.get());

    let rtt_observer_2 = TestRttObserver::new(&f.tracker);
    rtt_observer_2.verify_network_quality_matches_with_tracker();
    assert_eq!(1, rtt_observer_2.num_notifications.get());

    f.simulate(TwoG);
    f.rtt_observer
        .wait_for_notification(&f.queue, TimeDelta::from_millis(1800));
    assert_eq!(TimeDelta::from_millis(1800), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(1500), f.tracker.get_transport_rtt());
    assert_eq!(75, f.tracker.get_downstream_throughput_kbps());
    f.rtt_observer.verify_network_quality_matches_with_tracker();
    assert_eq!(3, f.rtt_observer.num_notifications.get());
    rtt_observer_2.verify_network_quality_matches_with_tracker();
    assert_eq!(2, rtt_observer_2.num_notifications.get());
}

#[test]
fn unregistered_ect_observer_not_notified() {
    let f = Fixture::new();
    let ect_observer_2 = TestEctObserver::new(&f.tracker);
    f.simulate(ThreeG);
    ect_observer_2.wait_for_notification(&f.queue, ThreeG);
    assert_eq!(ThreeG, ect_observer_2.effective_connection_type.get());
    f.ect_observer.wait_for_notification(&f.queue, ThreeG);
    assert_eq!(ThreeG, f.ect_observer.effective_connection_type.get());
    assert_eq!(TimeDelta::from_millis(450), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(400), f.tracker.get_transport_rtt());
    assert_eq!(400, f.tracker.get_downstream_throughput_kbps());

    // Dropping the observer unregisters it: the tracker holds it weakly.
    let ect_observer_2_as_dyn = ect_observer_2.as_dyn();
    f.tracker
        .remove_effective_connection_type_observer(&ect_observer_2_as_dyn);
    drop(ect_observer_2_as_dyn);
    drop(ect_observer_2);

    f.simulate(TwoG);
    f.ect_observer.wait_for_notification(&f.queue, TwoG);
    assert_eq!(TwoG, f.ect_observer.effective_connection_type.get());
    assert_eq!(TimeDelta::from_millis(1800), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(1500), f.tracker.get_transport_rtt());
    assert_eq!(75, f.tracker.get_downstream_throughput_kbps());
    assert_eq!(2, f.ect_observer.num_notifications.get());
}

#[test]
fn unregistered_rtt_throughput_observer_not_notified() {
    let f = Fixture::new();
    let rtt_observer_2 = TestRttObserver::new(&f.tracker);
    f.simulate(ThreeG);
    f.rtt_observer
        .wait_for_notification(&f.queue, TimeDelta::from_millis(450));
    assert_eq!(TimeDelta::from_millis(450), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(400), f.tracker.get_transport_rtt());
    assert_eq!(400, f.tracker.get_downstream_throughput_kbps());
    f.rtt_observer.verify_network_quality_matches_with_tracker();
    rtt_observer_2.verify_network_quality_matches_with_tracker();

    // Dropping the observer removes it from the list of observers.
    drop(rtt_observer_2);

    f.simulate(TwoG);
    f.rtt_observer
        .wait_for_notification(&f.queue, TimeDelta::from_millis(1800));
    assert_eq!(TimeDelta::from_millis(1800), f.tracker.get_http_rtt());
    assert_eq!(TimeDelta::from_millis(1500), f.tracker.get_transport_rtt());
    assert_eq!(75, f.tracker.get_downstream_throughput_kbps());
    f.rtt_observer.verify_network_quality_matches_with_tracker();
    assert_eq!(3, f.rtt_observer.num_notifications.get());
}
