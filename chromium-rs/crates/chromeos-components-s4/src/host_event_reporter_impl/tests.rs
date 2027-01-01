// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `host_event_reporter_impl`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_mojom::remoting::host::mojom::common::{
    TransportRoute as MojomTransportRoute, TransportRouteType,
};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIPEndPoint;
use remoting_host_s2::host_status_monitor::HostStatusMonitor;
use remoting_host_s2::host_status_observer::HostStatusObserver;

use super::{Delegate, HostEventReporterImpl};
use crate::crd_record::{ConnectionType, CrdEvent, CrdRecord};

const HOST_USER: &str = "host@example.com";
const HOST_IP: &str = "127.0.0.1:1234";
const CLIENT_IP: &str = "99.88.77.66:4321";
const SESSION_ID: &str = "0123456789/client@example.com";

/// Keeps the events in order, as the C++ test future does.
#[derive(Default)]
struct TestDelegate {
    records: RefCell<VecDeque<CrdRecord>>,
}

impl Delegate for TestDelegate {
    fn enqueue_event(&self, record: CrdRecord) {
        self.records.borrow_mut().push_back(record);
    }
}

fn ipv4_endpoint(a: u8, b: u8, c: u8, d: u8, port: u16) -> MojomIPEndPoint {
    MojomIPEndPoint {
        address: MojomIPAddress {
            address_bytes: vec![a, b, c, d],
        },
        port,
    }
}

fn take_event(delegate: &TestDelegate) -> CrdRecord {
    let record = delegate.records.borrow_mut().pop_front();
    assert!(record.is_some(), "an event was expected");
    record.unwrap_or_default()
}

fn user_email(record: &CrdRecord) -> Option<String> {
    record
        .host_user
        .as_ref()
        .and_then(|user| user.user_email.clone())
}

#[test]
fn report_connected_and_disconnected() {
    let monitor = Rc::new(HostStatusMonitor::default());
    let delegate = Rc::new(TestDelegate::default());
    let reporter = HostEventReporterImpl::new(
        Rc::clone(&monitor),
        Box::new(SharedDelegate(Rc::clone(&delegate))),
    );

    {
        reporter.on_host_started(HOST_USER.to_string());
        let received = take_event(&delegate);
        assert_eq!(user_email(&received).as_deref(), Some(HOST_USER));
        assert_eq!(received.event, Some(CrdEvent::HostStarted));
    }
    {
        reporter.on_client_connected(HOST_IP.to_string());
        let route = MojomTransportRoute {
            r#type: TransportRouteType::kDirect,
            remote_address: ipv4_endpoint(99, 88, 77, 66, 4321),
            local_address: ipv4_endpoint(127, 0, 0, 1, 1234),
        };
        reporter.on_client_route_change(SESSION_ID.to_string(), String::new(), route);
        let received = take_event(&delegate);
        assert_eq!(user_email(&received).as_deref(), Some(HOST_USER));
        assert_eq!(
            received.event,
            Some(CrdEvent::ClientConnected {
                host_ip: Some(HOST_IP.to_string()),
                client_ip: Some(CLIENT_IP.to_string()),
                session_id: Some(SESSION_ID.to_string()),
                connection_type: Some(ConnectionType::CrdConnectionDirect),
            })
        );
    }
    {
        reporter.on_client_disconnected(SESSION_ID.to_string());
        let received = take_event(&delegate);
        assert_eq!(user_email(&received).as_deref(), Some(HOST_USER));
        assert_eq!(
            received.event,
            Some(CrdEvent::ClientDisconnected {
                host_ip: Some(HOST_IP.to_string()),
                client_ip: Some(CLIENT_IP.to_string()),
                session_id: Some(SESSION_ID.to_string()),
            })
        );
    }
    {
        reporter.on_host_shutdown();
        let received = take_event(&delegate);
        assert_eq!(user_email(&received).as_deref(), Some(HOST_USER));
        assert_eq!(received.event, Some(CrdEvent::HostEnded));
    }
    assert!(delegate.records.borrow().is_empty());
}

/// Lets the test keep a handle on the delegate that the reporter owns.
struct SharedDelegate(Rc<TestDelegate>);

impl Delegate for SharedDelegate {
    fn enqueue_event(&self, record: CrdRecord) {
        self.0.enqueue_event(record);
    }
}
