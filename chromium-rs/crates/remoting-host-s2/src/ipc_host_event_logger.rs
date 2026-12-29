// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/ipc_host_event_logger.{h,cc}`.
//!
//! The C++ logger is itself the `HostStatusObserver`, and removes itself from
//! the monitor in its destructor. The monitor holds observers weakly, so the
//! observer is a separate `Rc` owned by the logger, and the logger removes that
//! `Rc` in `Drop`. The C++ `AssociatedRemote` is the `Remote` of this crate,
//! because the bindings have no associated interfaces.

use std::rc::Rc;

use chromium_mojom::bindings::Remote;
use chromium_mojom::remoting::host::mojom::common::TransportRoute;
use remoting_host_s1::host_event_logger::HostEventLogger;

use crate::host_status_monitor::HostStatusMonitor;
use crate::host_status_observer::HostStatusObserver;

/// The observer part of the logger. Each method forwards to the remote.
struct IpcObserver {
    host_status_observer: Remote<dyn HostStatusObserver>,
}

impl HostStatusObserver for IpcObserver {
    fn on_client_access_denied(&self, signaling_id: String) {
        self.host_status_observer
            .call(move |o| o.on_client_access_denied(signaling_id));
    }

    fn on_client_authenticated(&self, signaling_id: String) {
        self.host_status_observer
            .call(move |o| o.on_client_authenticated(signaling_id));
    }

    fn on_client_connected(&self, signaling_id: String) {
        self.host_status_observer
            .call(move |o| o.on_client_connected(signaling_id));
    }

    fn on_client_disconnected(&self, signaling_id: String) {
        self.host_status_observer
            .call(move |o| o.on_client_disconnected(signaling_id));
    }

    fn on_client_route_change(
        &self,
        signaling_id: String,
        channel_name: String,
        route: TransportRoute,
    ) {
        self.host_status_observer
            .call(move |o| o.on_client_route_change(signaling_id, channel_name, route));
    }

    fn on_host_started(&self, owner_email: String) {
        self.host_status_observer
            .call(move |o| o.on_host_started(owner_email));
    }

    fn on_host_shutdown(&self) {
        self.host_status_observer.call(|o| o.on_host_shutdown());
    }
}

/// Reports host status events to the daemon over IPC.
pub struct IpcHostEventLogger {
    monitor: Rc<HostStatusMonitor>,
    observer: Rc<IpcObserver>,
}

impl IpcHostEventLogger {
    /// Creates the logger and adds it to `monitor`.
    pub fn new(monitor: Rc<HostStatusMonitor>, remote: Remote<dyn HostStatusObserver>) -> Self {
        let observer = Rc::new(IpcObserver {
            host_status_observer: remote,
        });
        let as_dyn: Rc<dyn HostStatusObserver> = observer.clone();
        monitor.add_status_observer(&as_dyn);
        Self { monitor, observer }
    }
}

impl Drop for IpcHostEventLogger {
    /// Removes the logger from the monitor.
    fn drop(&mut self) {
        let as_dyn: Rc<dyn HostStatusObserver> = self.observer.clone();
        self.monitor.remove_status_observer(&as_dyn);
    }
}

impl HostEventLogger for IpcHostEventLogger {}
