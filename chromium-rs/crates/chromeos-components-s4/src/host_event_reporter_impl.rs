// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `remoting/host/chromeos/host_event_reporter_impl.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_mojom::remoting::host::mojom::common::{
    TransportRoute as MojomTransportRoute, TransportRouteType,
};
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIPEndPoint;
use chromium_proto::components::reporting::proto::synced::session_affiliated_user::SessionAffiliatedUser;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use remoting_host_s2::host_status_monitor::HostStatusMonitor;
use remoting_host_s2::host_status_observer::HostStatusObserver;

use crate::crd_record::{ConnectionType, CrdEvent, CrdRecord};

/// `HostEventReporterImpl::Delegate`: delivers the events. The delegate is
/// told about each event, and the reporter does not read anything back.
pub trait Delegate {
    /// API to enqueue an event. Must be implemented by the subclass.
    fn enqueue_event(&self, record: CrdRecord);
}

/// Remoting host events reporter. Configured with the delegate for the actual
/// event delivery.
///
/// The reporter registers itself with the monitor as a weak observer. The
/// monitor drops it once the reporter is dropped.
pub struct HostEventReporterImpl {
    /// Host user email. Empty before the first call to `on_host_started` or
    /// after `on_host_shutdown`.
    host_user: RefCell<String>,
    // Connection state, set piece by piece.
    host_ip: RefCell<String>,
    client_ip: RefCell<String>,
    // The C++ `session_id_` is only ever cleared, so it is not kept here.
    /// Event enqueueing delegate.
    delegate: Box<dyn Delegate>,
}

impl HostEventReporterImpl {
    /// Creates the reporter and adds it to `monitor` as an observer. The caller
    /// keeps the returned `Rc` alive for as long as events are wanted.
    pub fn new(monitor: Rc<HostStatusMonitor>, delegate: Box<dyn Delegate>) -> Rc<Self> {
        let reporter = Rc::new(HostEventReporterImpl {
            host_user: RefCell::new(String::new()),
            host_ip: RefCell::new(String::new()),
            client_ip: RefCell::new(String::new()),
            delegate,
        });
        let observer: Rc<dyn HostStatusObserver> = reporter.clone();
        monitor.add_status_observer(&observer);
        reporter
    }

    fn report_event(&self, mut record: CrdRecord) {
        // The borrow ends before the delegate runs, since the delegate may
        // call back into the reporter.
        let host_user = self.host_user.borrow().clone();
        debug_assert!(!host_user.is_empty());
        record.event_timestamp_sec = Some(now_time_t());
        record.host_user = Some(SessionAffiliatedUser {
            user_email: Some(host_user),
            unknown_fields: Vec::new(),
        });
        self.delegate.enqueue_event(record);
    }
}

/// The current time in seconds since the epoch, as `base::Time::ToTimeT()`.
fn now_time_t() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since_epoch) => i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX),
        Err(before_epoch) => -i64::try_from(before_epoch.duration().as_secs()).unwrap_or(i64::MAX),
    }
}

/// Converts a route endpoint to the text that the C++ `ToString()` gives, or
/// `"unknown"` if its address is not valid.
fn endpoint_text(endpoint: &MojomIPEndPoint) -> String {
    let address = IPEndPoint::new(
        IPAddress::new(&endpoint.address.address_bytes),
        endpoint.port,
        None,
    );
    if address.address().is_valid() {
        address.to_string()
    } else {
        "unknown".to_string()
    }
}

impl HostStatusObserver for HostEventReporterImpl {
    // These methods are called from the network thread in the C++ code.

    fn on_client_access_denied(&self, _signaling_id: String) {}

    fn on_client_authenticated(&self, _signaling_id: String) {}

    fn on_client_connected(&self, _signaling_id: String) {}

    fn on_client_disconnected(&self, signaling_id: String) {
        let record = CrdRecord {
            event: Some(CrdEvent::ClientDisconnected {
                host_ip: Some(self.host_ip.borrow().clone()),
                client_ip: Some(self.client_ip.borrow().clone()),
                session_id: Some(signaling_id),
            }),
            ..CrdRecord::default()
        };
        self.report_event(record);
        self.host_ip.borrow_mut().clear();
        self.client_ip.borrow_mut().clear();
    }

    fn on_client_route_change(
        &self,
        signaling_id: String,
        _channel_name: String,
        route: MojomTransportRoute,
    ) {
        *self.client_ip.borrow_mut() = endpoint_text(&route.remote_address);
        *self.host_ip.borrow_mut() = endpoint_text(&route.local_address);

        let connection_type = match route.r#type {
            TransportRouteType::kDirect => ConnectionType::CrdConnectionDirect,
            TransportRouteType::kRelay => ConnectionType::CrdConnectionRelay,
            TransportRouteType::kStun => ConnectionType::CrdConnectionStun,
            _ => ConnectionType::CrdConnectionUnknown,
        };
        let record = CrdRecord {
            event: Some(CrdEvent::ClientConnected {
                host_ip: Some(self.host_ip.borrow().clone()),
                client_ip: Some(self.client_ip.borrow().clone()),
                session_id: Some(signaling_id),
                connection_type: Some(connection_type),
            }),
            ..CrdRecord::default()
        };
        self.report_event(record);
    }

    fn on_host_started(&self, owner_email: String) {
        *self.host_user.borrow_mut() = owner_email;
        let record = CrdRecord {
            event: Some(CrdEvent::HostStarted),
            ..CrdRecord::default()
        };
        self.report_event(record);
    }

    fn on_host_shutdown(&self) {
        let record = CrdRecord {
            event: Some(CrdEvent::HostEnded),
            ..CrdRecord::default()
        };
        self.report_event(record);
        self.host_user.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests;
