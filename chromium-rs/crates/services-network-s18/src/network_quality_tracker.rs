// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_quality_tracker.h` and `.cc`:
//! the client side of the network quality estimator of the network service.
//! It keeps the latest effective connection type, HTTP RTT, transport RTT and
//! downstream throughput, and tells its observers when they change.
//!
//! The C++ `mojo::Receiver` that is bound to `this` is a `Receiver` of a small
//! target that holds a `Weak` pointer to the shared state, so that the pipe
//! does not keep the tracker alive. The C++ disconnect handler that makes a new
//! channel is [`handle_network_service_pipe_broken`].
//!
//! The network service is reached through [`NetworkServiceQualityEstimators`],
//! which has the one call of `network::mojom::NetworkService` that the tracker
//! makes. The C++ `RepeatingCallback` that returns the service is a boxed
//! closure, which returns `None` where the C++ returns a null pointer. The C++
//! `DCHECK(network_service)` is a `debug_assert!`, and the channel is not made.
//!
//! The thread checks of the C++ (`DCHECK_CALLED_ON_VALID_SEQUENCE`) are not
//! made. The tracker is used on one thread, as its `Rc` pointers require.
//!
//! The constructor for tests without a network service, which is protected in
//! C++, is not ported: the tests of this crate use a fake service.
//!
//! The wire `EffectiveConnectionType` is a number. A number that is not a
//! `net::EffectiveConnectionType` is ignored, and the state is kept.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, PendingReceiver, Receiver};
use chromium_mojom::services::network::public::mojom::network_quality_estimator_manager::{
    NetworkQualityEstimatorManager, NetworkQualityEstimatorManagerClient,
};
use chromium_mojom::services::network::public::mojom::network_types::EffectiveConnectionType as WireEffectiveConnectionType;
use net_nqe_s1::effective_connection_type::EffectiveConnectionType;

/// `NetworkQualityTracker::EffectiveConnectionTypeObserver`.
pub trait EffectiveConnectionTypeObserver {
    /// `OnEffectiveConnectionTypeChanged`.
    fn on_effective_connection_type_changed(
        &self,
        effective_connection_type: EffectiveConnectionType,
    );
}

/// `NetworkQualityTracker::RTTAndThroughputEstimatesObserver`.
pub trait RttAndThroughputEstimatesObserver {
    /// `OnRTTOrThroughputEstimatesComputed`. An unavailable RTT is zero, and an
    /// unavailable downstream estimate is `i32::MAX`.
    fn on_rtt_or_throughput_estimates_computed(
        &self,
        http_rtt: TimeDelta,
        transport_rtt: TimeDelta,
        downstream_throughput_kbps: i32,
    );
}

/// The call that the tracker makes on `network::mojom::NetworkService`:
/// `GetNetworkQualityEstimatorManager`, which binds the receiver of the
/// estimator manager.
pub trait NetworkServiceQualityEstimators {
    /// `NetworkService::GetNetworkQualityEstimatorManager`.
    fn get_network_quality_estimator_manager(
        &self,
        receiver: PendingReceiver<dyn NetworkQualityEstimatorManager>,
    );
}

/// The estimates, as the tracker keeps them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Estimates {
    effective_connection_type: EffectiveConnectionType,
    http_rtt: TimeDelta,
    transport_rtt: TimeDelta,
    downlink_bandwidth_kbps: i32,
    /// True if the estimates were set by a test. It disables the organic
    /// notifications.
    overridden_for_testing: bool,
}

/// The state that the receiver and the public methods share.
struct Shared {
    queue: TaskQueue,
    get_network_service: Box<dyn Fn() -> Option<Rc<dyn NetworkServiceQualityEstimators>>>,
    estimates: RefCell<Estimates>,
    effective_connection_type_observers: ObserverList<dyn EffectiveConnectionTypeObserver>,
    rtt_and_throughput_observers: ObserverList<dyn RttAndThroughputEstimatesObserver>,
    /// `receiver_`: the client end of the channel to the estimator manager.
    receiver: RefCell<Option<Receiver<dyn NetworkQualityEstimatorManagerClient>>>,
}

/// `network::NetworkQualityTracker`.
pub struct NetworkQualityTracker {
    shared: Rc<Shared>,
}

/// The target of the client receiver. It holds only a `Weak` pointer, so that
/// the pipe does not keep the state alive.
struct ClientTarget(Weak<Shared>);

impl NetworkQualityEstimatorManagerClient for ClientTarget {
    fn on_network_quality_changed(
        &self,
        effective_connection_type: WireEffectiveConnectionType,
        http_rtt: TimeDelta,
        transport_rtt: TimeDelta,
        downlink_bandwidth_kbps: i32,
    ) {
        if let Some(shared) = self.0.upgrade() {
            on_network_quality_changed(
                &shared,
                effective_connection_type,
                http_rtt,
                transport_rtt,
                downlink_bandwidth_kbps,
            );
        }
    }
}

/// `EffectiveConnectionType` from its number on the wire. `None` if the
/// number is not one of the values of `net::EffectiveConnectionType`.
pub fn effective_connection_type_from_wire(
    input: WireEffectiveConnectionType,
) -> Option<EffectiveConnectionType> {
    match input.0 {
        0 => Some(EffectiveConnectionType::Unknown),
        1 => Some(EffectiveConnectionType::Offline),
        2 => Some(EffectiveConnectionType::Slow2G),
        3 => Some(EffectiveConnectionType::TwoG),
        4 => Some(EffectiveConnectionType::ThreeG),
        5 => Some(EffectiveConnectionType::FourG),
        _ => None,
    }
}

/// `EffectiveConnectionType` as its number on the wire.
pub fn effective_connection_type_to_wire(
    effective_connection_type: EffectiveConnectionType,
) -> WireEffectiveConnectionType {
    WireEffectiveConnectionType(effective_connection_type as i32)
}

/// `NetworkQualityTracker::OnNetworkQualityChanged`.
fn on_network_quality_changed(
    shared: &Shared,
    effective_connection_type: WireEffectiveConnectionType,
    http_rtt: TimeDelta,
    transport_rtt: TimeDelta,
    bandwidth_kbps: i32,
) {
    let Some(effective_connection_type) =
        effective_connection_type_from_wire(effective_connection_type)
    else {
        return;
    };
    if shared.estimates.borrow().overridden_for_testing {
        return;
    }
    // If the RTT values are unavailable, set them to value 0.
    let http_rtt = if http_rtt < TimeDelta::ZERO {
        TimeDelta::ZERO
    } else {
        http_rtt
    };
    let transport_rtt = if transport_rtt < TimeDelta::ZERO {
        TimeDelta::ZERO
    } else {
        transport_rtt
    };
    // If the bandwidth value is unavailable, set it to the maximum possible
    // value.
    let bandwidth_kbps = if bandwidth_kbps < 0 {
        i32::MAX
    } else {
        bandwidth_kbps
    };

    let rtt_changed = {
        let mut estimates = shared.estimates.borrow_mut();
        let changed = estimates.http_rtt != http_rtt
            || estimates.transport_rtt != transport_rtt
            || estimates.downlink_bandwidth_kbps != bandwidth_kbps;
        if changed {
            estimates.http_rtt = http_rtt;
            estimates.transport_rtt = transport_rtt;
            estimates.downlink_bandwidth_kbps = bandwidth_kbps;
        }
        changed
    };
    if rtt_changed {
        let (http_rtt, transport_rtt, downlink) = {
            let estimates = shared.estimates.borrow();
            (
                estimates.http_rtt,
                estimates.transport_rtt,
                estimates.downlink_bandwidth_kbps,
            )
        };
        shared.rtt_and_throughput_observers.notify(|observer| {
            observer.on_rtt_or_throughput_estimates_computed(http_rtt, transport_rtt, downlink);
        });
    }

    let type_changed = {
        let mut estimates = shared.estimates.borrow_mut();
        let changed = effective_connection_type != estimates.effective_connection_type;
        if changed {
            estimates.effective_connection_type = effective_connection_type;
        }
        changed
    };
    if type_changed {
        shared
            .effective_connection_type_observers
            .notify(|observer| {
                observer.on_effective_connection_type_changed(effective_connection_type);
            });
    }
}

/// `NetworkQualityTracker::InitializeMojoChannel`: asks the network service for
/// its estimator manager, and asks the manager for notifications. The
/// receiver is kept in `shared`, and its disconnect handler is set.
fn initialize_mojo_channel(shared: &Rc<Shared>) {
    let Some(network_service) = (shared.get_network_service)() else {
        debug_assert!(false, "DCHECK(network_service)");
        return;
    };
    let (manager_remote, manager_receiver) =
        bindings::pipe::<dyn NetworkQualityEstimatorManager>(&shared.queue);
    network_service.get_network_quality_estimator_manager(manager_receiver);
    let manager = manager_remote.bind();

    let (client_remote, client_receiver) =
        bindings::pipe::<dyn NetworkQualityEstimatorManagerClient>(&shared.queue);
    manager.call(move |manager| manager.request_notifications(client_remote));

    let target: Rc<dyn NetworkQualityEstimatorManagerClient> =
        Rc::new(ClientTarget(Rc::downgrade(shared)));
    let receiver = client_receiver.bind(target);
    let weak = Rc::downgrade(shared);
    receiver.set_disconnect_handler(move || {
        if let Some(shared) = weak.upgrade() {
            handle_network_service_pipe_broken(&shared);
        }
    });
    *shared.receiver.borrow_mut() = Some(receiver);
}

/// `NetworkQualityTracker::HandleNetworkServicePipeBroken`: resets the receiver
/// and makes a new channel. The old receiver is dropped outside the borrow.
fn handle_network_service_pipe_broken(shared: &Rc<Shared>) {
    let old = shared.receiver.borrow_mut().take();
    drop(old);
    initialize_mojo_channel(shared);
}

impl NetworkQualityTracker {
    /// `NetworkQualityTracker(callback)`. `get_network_service` returns the
    /// network service in use, or `None` if there is none.
    pub fn new(
        queue: &TaskQueue,
        get_network_service: impl Fn() -> Option<Rc<dyn NetworkServiceQualityEstimators>> + 'static,
    ) -> Self {
        let shared = Rc::new(Shared {
            queue: queue.clone(),
            get_network_service: Box::new(get_network_service),
            estimates: RefCell::new(Estimates {
                effective_connection_type: EffectiveConnectionType::Unknown,
                http_rtt: TimeDelta::ZERO,
                transport_rtt: TimeDelta::ZERO,
                downlink_bandwidth_kbps: i32::MAX,
                overridden_for_testing: false,
            }),
            effective_connection_type_observers: ObserverList::default(),
            rtt_and_throughput_observers: ObserverList::default(),
            receiver: RefCell::new(None),
        });
        initialize_mojo_channel(&shared);
        Self { shared }
    }

    /// `GetEffectiveConnectionType`.
    pub fn get_effective_connection_type(&self) -> EffectiveConnectionType {
        self.shared.estimates.borrow().effective_connection_type
    }

    /// `GetHttpRTT`.
    pub fn get_http_rtt(&self) -> TimeDelta {
        self.shared.estimates.borrow().http_rtt
    }

    /// `GetTransportRTT`.
    pub fn get_transport_rtt(&self) -> TimeDelta {
        self.shared.estimates.borrow().transport_rtt
    }

    /// `GetDownstreamThroughputKbps`.
    pub fn get_downstream_throughput_kbps(&self) -> i32 {
        self.shared.estimates.borrow().downlink_bandwidth_kbps
    }

    /// `AddEffectiveConnectionTypeObserver`. The observer is told the current
    /// type at once, unless it is unknown.
    pub fn add_effective_connection_type_observer(
        &self,
        observer: &Rc<dyn EffectiveConnectionTypeObserver>,
    ) {
        self.shared
            .effective_connection_type_observers
            .add(observer);
        let current = self.get_effective_connection_type();
        if current != EffectiveConnectionType::Unknown {
            observer.on_effective_connection_type_changed(current);
        }
    }

    /// `RemoveEffectiveConnectionTypeObserver`.
    pub fn remove_effective_connection_type_observer(
        &self,
        observer: &Rc<dyn EffectiveConnectionTypeObserver>,
    ) {
        self.shared
            .effective_connection_type_observers
            .remove(observer);
    }

    /// `AddRTTAndThroughputEstimatesObserver`. The observer is told the current
    /// estimates at once.
    pub fn add_rtt_and_throughput_estimates_observer(
        &self,
        observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
    ) {
        self.shared.rtt_and_throughput_observers.add(observer);
        let (http_rtt, transport_rtt, downlink) = {
            let estimates = self.shared.estimates.borrow();
            (
                estimates.http_rtt,
                estimates.transport_rtt,
                estimates.downlink_bandwidth_kbps,
            )
        };
        observer.on_rtt_or_throughput_estimates_computed(http_rtt, transport_rtt, downlink);
    }

    /// `RemoveRTTAndThroughputEstimatesObserver`.
    pub fn remove_rtt_and_throughput_estimates_observer(
        &self,
        observer: &Rc<dyn RttAndThroughputEstimatesObserver>,
    ) {
        self.shared.rtt_and_throughput_observers.remove(observer);
    }

    /// `ReportEffectiveConnectionTypeForTesting`: sets the type, reports it to
    /// the observers, and disables the organic notifications.
    pub fn report_effective_connection_type_for_testing(
        &self,
        effective_connection_type: EffectiveConnectionType,
    ) {
        self.shared.estimates.borrow_mut().overridden_for_testing = true;
        self.shared.estimates.borrow_mut().effective_connection_type = effective_connection_type;
        self.shared
            .effective_connection_type_observers
            .notify(|observer| {
                observer.on_effective_connection_type_changed(effective_connection_type);
            });
    }

    /// `ReportRTTsAndThroughputForTesting`: sets the HTTP RTT and the
    /// throughput, reports them to the observers, and disables the organic
    /// notifications. The C++ passes the HTTP RTT as the transport RTT of the
    /// notification, and this port does the same.
    pub fn report_rtts_and_throughput_for_testing(
        &self,
        http_rtt: TimeDelta,
        downstream_throughput_kbps: i32,
    ) {
        {
            let mut estimates = self.shared.estimates.borrow_mut();
            estimates.overridden_for_testing = true;
            estimates.http_rtt = http_rtt;
            estimates.downlink_bandwidth_kbps = downstream_throughput_kbps;
        }
        self.shared.rtt_and_throughput_observers.notify(|observer| {
            observer.on_rtt_or_throughput_estimates_computed(
                http_rtt,
                http_rtt,
                downstream_throughput_kbps,
            );
        });
    }
}
