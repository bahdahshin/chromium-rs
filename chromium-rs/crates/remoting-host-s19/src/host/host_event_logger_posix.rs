// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/host_event_logger_posix.cc`: writes the events of a
//! host to the system log.
//!
//! The C++ calls `openlog`, `syslog` and `closelog` directly. Safe Rust with the
//! standard library has no system log, so those calls are the [`SystemLog`]
//! trait, which the caller supplies. The messages are the ones of the C++.
//!
//! The C++ `HostEventLogger` is the object that owns the registration with the
//! monitor. Here the registration is kept by [`HostEventLoggerPosix`], which is
//! returned as `Box<dyn HostEventLogger>`. Dropping it removes the observer and
//! closes the log, as the C++ destructor does.

use std::rc::Rc;

use chromium_mojom::remoting::host::mojom::common::{TransportRoute, TransportRouteType};
use chromium_mojom::remoting::host::mojom::remoting_host::HostStatusObserver;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use remoting_host_s1::host_event_logger::HostEventLogger;
use remoting_host_s2::host_status_monitor::HostStatusMonitor;

/// The system log, which is `openlog`, `syslog` and `closelog`.
pub trait SystemLog {
    /// `openlog(application_name, 0, LOG_USER)`.
    fn open(&self, application_name: &str);

    /// `syslog(LOG_USER | LOG_NOTICE, "%s", message)`.
    fn notice(&self, message: &str);

    /// `closelog()`.
    fn close(&self);
}

/// The observer of the host status that writes the events to the system log.
/// The C++ `HostEventLoggerPosix` is also this observer.
struct Observer {
    system_log: Rc<dyn SystemLog>,
}

impl Observer {
    /// `Log(message)`.
    fn log(&self, message: &str) {
        self.system_log.notice(message);
    }
}

impl HostStatusObserver for Observer {
    fn on_client_access_denied(&self, signaling_id: String) {
        self.log(&format!("Access denied for client: {signaling_id}"));
    }

    /// The C++ class does not override this method, so it writes nothing.
    fn on_client_connected(&self, _signaling_id: String) {}

    fn on_client_authenticated(&self, signaling_id: String) {
        self.log(&format!("Client connected: {signaling_id}"));
    }

    fn on_client_disconnected(&self, signaling_id: String) {
        self.log(&format!("Client disconnected: {signaling_id}"));
    }

    fn on_client_route_change(
        &self,
        signaling_id: String,
        channel_name: String,
        route: TransportRoute,
    ) {
        // A route whose type is undefined has no type string in C++, since the
        // mojom conversion rejects it before the observer gets it. The port
        // writes nothing for it.
        let Some(type_string) = route_type_string(route.r#type) else {
            return;
        };
        let remote_ip = to_ip_endpoint(&route.remote_address);
        let local_ip = to_ip_endpoint(&route.local_address);
        let remote = describe_endpoint(remote_ip.as_ref());
        let local = describe_endpoint(local_ip.as_ref());
        self.log(&format!(
            "Channel IP for client: {signaling_id} ip='{remote}' host_ip='{local}' channel='{channel_name}' connection='{type_string}'",
        ));
    }

    fn on_host_started(&self, user_email: String) {
        self.log(&format!("Host started for user: {user_email}"));
    }

    /// The C++ source has a note that it does not log this yet.
    fn on_host_shutdown(&self) {}
}

/// `TransportRoute::GetTypeString`, for a route type of the mojom. `kUndefined`
/// has no counterpart in the protocol, so it has no string.
fn route_type_string(route_type: TransportRouteType) -> Option<&'static str> {
    match route_type {
        TransportRouteType::kDirect => Some("direct"),
        TransportRouteType::kStun => Some("stun"),
        TransportRouteType::kRelay => Some("relay"),
        TransportRouteType::kUndefined => None,
    }
}

/// Converts a mojom endpoint. The address is the one that the endpoint has, and
/// is `None` when it is not a valid address.
fn to_ip_endpoint(
    endpoint: &chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint,
) -> Option<IPEndPoint> {
    let address: IPAddress = IPAddress::new(&endpoint.address.address_bytes);
    if !address.is_valid() {
        return None;
    }
    Some(IPEndPoint::new(address, endpoint.port, None))
}

/// `route.remote_address.address().IsValid() ? ToString() : "unknown"`.
fn describe_endpoint(endpoint: Option<&IPEndPoint>) -> String {
    match endpoint {
        Some(endpoint) => endpoint.to_string(),
        None => "unknown".to_string(),
    }
}

/// `HostEventLoggerPosix`: the registration of the observer with the monitor,
/// which also closes the log when it is dropped.
pub struct HostEventLoggerPosix {
    monitor: Rc<HostStatusMonitor>,
    observer: Rc<dyn HostStatusObserver>,
    system_log: Rc<dyn SystemLog>,
}

impl HostEventLoggerPosix {
    /// `HostEventLoggerPosix(monitor, application_name)`: opens the log, then
    /// adds the observer to the monitor.
    fn new(
        monitor: Rc<HostStatusMonitor>,
        application_name: &str,
        system_log: Rc<dyn SystemLog>,
    ) -> Self {
        system_log.open(application_name);
        let observer: Rc<dyn HostStatusObserver> = Rc::new(Observer {
            system_log: system_log.clone(),
        });
        monitor.add_status_observer(&observer);
        Self {
            monitor,
            observer,
            system_log,
        }
    }
}

impl HostEventLogger for HostEventLoggerPosix {}

impl Drop for HostEventLoggerPosix {
    /// `~HostEventLoggerPosix()`: removes the observer, then closes the log.
    fn drop(&mut self) {
        self.monitor.remove_status_observer(&self.observer);
        self.system_log.close();
    }
}

/// `HostEventLogger::Create(monitor, application_name)`. The platform
/// implementation takes the system log from the caller.
pub fn create(
    monitor: Rc<HostStatusMonitor>,
    application_name: &str,
    system_log: Rc<dyn SystemLog>,
) -> Box<dyn HostEventLogger> {
    Box::new(HostEventLoggerPosix::new(
        monitor,
        application_name,
        system_log,
    ))
}
