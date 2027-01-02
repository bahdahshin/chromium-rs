// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/net/network_diagnostics/udp_prober_unittest.cc`.
//! The fixture uses a task queue with a mock clock, as `TimeSource::MOCK_TIME`
//! does in the C++ test.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::{RunLoop, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::network_param::ResolveErrorInfo;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_FAILED, ERR_FAILED, ERR_NAME_NOT_RESOLVED, ERR_TIMED_OUT, OK,
};
use services_network_s1::network_context_getter::NetworkContextGetter;

use super::fake_network_context::{DnsResult, FakeNetworkContext};
use super::{ProbeExitEnum, UdpProbeCompleteCallback, UdpProber};
use crate::network_diagnostics_util::{get_stun_header, get_stun_network_annotation_tag};

/// The port of the fake address `net::IPEndPoint(IPv4Localhost(), 1234)`.
fn fake_ip_endpoint() -> IPEndPoint {
    IPEndPoint {
        address: IPAddress {
            address_bytes: vec![127, 0, 0, 1],
        },
        port: 1234,
    }
}

/// `net::AddressList(kFakeIPAddress)`.
fn fake_address_list() -> AddressList {
    AddressList {
        addresses: vec![fake_ip_endpoint()],
        dns_aliases: Vec::new(),
    }
}

/// `net::ResolveErrorInfo(error)`.
fn resolve_error_info(error: i32) -> ResolveErrorInfo {
    ResolveErrorInfo {
        error,
        is_secure_network_error: false,
    }
}

/// `UdpProberWithFakeNetworkContextTest`.
struct Fixture {
    queue: TaskQueue,
    fake_network_context: Option<Rc<FakeNetworkContext>>,
    fake_host_port_pair: HostPortPair,
    valid_stun_data: [u8; 20],
    timeout_after_host_resolution: TimeDelta,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            fake_network_context: None,
            fake_host_port_pair: HostPortPair::new("fake_stun_server.com", 80),
            valid_stun_data: *get_stun_header(),
            timeout_after_host_resolution: TimeDelta::from_secs(10),
        }
    }

    fn fake_network_context(&self) -> Rc<FakeNetworkContext> {
        self.fake_network_context
            .clone()
            .expect("the fake network context is initialized")
    }

    /// `InitializeProberNetworkContext()`. The optional codes are set only when
    /// they have a value, as in the C++ test.
    fn initialize_prober_network_context(
        &mut self,
        fake_dns_result: Option<DnsResult>,
        udp_connect_complete_code: Option<i32>,
        udp_send_complete_code: Option<i32>,
        udp_on_received_code: Option<i32>,
        udp_on_received_data: Option<&[u8]>,
    ) {
        let fake = Rc::new(FakeNetworkContext::new());
        fake.set_fake_dns_result(fake_dns_result);
        if let Some(code) = udp_connect_complete_code {
            fake.set_udp_connect_code(code);
        }
        if let Some(code) = udp_send_complete_code {
            fake.set_udp_send_code(code);
        }
        if let Some(code) = udp_on_received_code {
            fake.set_udp_on_received_code(code);
        }
        if let Some(data) = udp_on_received_data {
            fake.set_udp_on_received_data(data);
        }
        self.fake_network_context = Some(fake);
    }

    /// `SetUdpDelays()`.
    fn set_udp_delays(
        &self,
        connection_delay: Option<TimeDelta>,
        send_delay: Option<TimeDelta>,
        receive_delay: Option<TimeDelta>,
    ) {
        let fake = self.fake_network_context();
        fake.set_task_environment_for_testing(self.queue.clone());
        if let Some(delay) = connection_delay {
            fake.set_udp_connection_delay(delay);
        }
        if let Some(delay) = send_delay {
            fake.set_udp_send_delay(delay);
        }
        if let Some(delay) = receive_delay {
            fake.set_udp_receive_delay(delay);
        }
    }

    /// `CreateAndExecuteUdpProber()`. The caller keeps the prober alive, as the
    /// C++ fixture does.
    fn create_and_execute_udp_prober(
        &self,
        data: &[u8],
        callback: UdpProbeCompleteCallback,
    ) -> Box<UdpProber> {
        let fake: Rc<dyn NetworkContext> = self.fake_network_context();
        let getter: NetworkContextGetter = Rc::new(move || Some(fake.clone()));
        UdpProber::start(
            self.queue.clone(),
            getter,
            self.fake_host_port_pair.clone(),
            data,
            get_stun_network_annotation_tag(),
            self.timeout_after_host_resolution,
            callback,
        )
    }

    /// `RunProberExpectingResult()`: runs the queue until the callback, as the
    /// `TestFuture` of the C++ test does.
    fn run_prober_expecting_result(&self, expected_result: i32, expected_exit_enum: ProbeExitEnum) {
        let outcome = Rc::new(RefCell::new(None));
        let run_loop = RunLoop::default();
        let quit = run_loop.quit_closure();
        let sink = outcome.clone();
        let data = self.valid_stun_data;
        let _udp_prober = self.create_and_execute_udp_prober(
            &data,
            Box::new(move |probe_result, probe_exit_enum| {
                *sink.borrow_mut() = Some((probe_result, probe_exit_enum));
                quit();
            }),
        );
        assert!(run_loop.run(&self.queue), "the probe must finish");
        assert!(_udp_prober.is_finished());
        let (probe_result, probe_exit_enum) = outcome
            .borrow_mut()
            .take()
            .expect("the callback must have run");
        assert_eq!(probe_result, expected_result);
        assert_eq!(probe_exit_enum, expected_exit_enum);
    }
}

#[test]
fn successful_end_to_end_response() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    let udp_on_received_data = [0x00_u8; 1];
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_complete_code
        Some(OK),
        // udp_on_received_code
        Some(OK),
        Some(&udp_on_received_data[..]),
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        Some(TimeDelta::from_secs(1)),
    );
    fixture.run_prober_expecting_result(OK, ProbeExitEnum::Success);
}

#[test]
fn failed_dns_lookup() {
    let mut fixture = Fixture::new();
    let fake_dns_result = DnsResult::new(
        ERR_NAME_NOT_RESOLVED,
        resolve_error_info(ERR_NAME_NOT_RESOLVED),
        AddressList::default(),
        Vec::new(),
    );
    // UDP connect and subsequent steps will not happen in this scenario.
    fixture.initialize_prober_network_context(Some(fake_dns_result), None, None, None, None);
    fixture.run_prober_expecting_result(ERR_NAME_NOT_RESOLVED, ProbeExitEnum::DnsFailure);
}

#[test]
fn mojo_disconnect_dns_lookup() {
    let mut fixture = Fixture::new();
    // UDP connect and subsequent steps will not happen in this scenario.
    fixture.initialize_prober_network_context(None, None, None, None, None);
    fixture
        .fake_network_context()
        .set_disconnect_during_host_resolution(true);
    fixture.run_prober_expecting_result(ERR_FAILED, ProbeExitEnum::DnsFailure);
}

#[test]
fn failed_udp_connection() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(ERR_CONNECTION_FAILED),
        // udp_send_code
        None,
        // udp_on_received_code
        None,
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        None,
        // receive_delay
        None,
    );
    fixture.run_prober_expecting_result(ERR_CONNECTION_FAILED, ProbeExitEnum::ConnectFailure);
}

#[test]
fn mojo_disconnect_during_udp_connection() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_code
        None,
        // udp_on_received_code
        None,
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        None,
        // receive_delay
        None,
    );
    fixture
        .fake_network_context()
        .set_disconnect_during_udp_connection_attempt(true);
    fixture.run_prober_expecting_result(ERR_FAILED, ProbeExitEnum::MojoDisconnectFailure);
}

#[test]
fn failed_udp_send() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_code
        Some(ERR_CONNECTION_FAILED),
        // udp_on_received_code
        None,
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        None,
    );
    fixture.run_prober_expecting_result(ERR_CONNECTION_FAILED, ProbeExitEnum::SendFailure);
}

#[test]
fn mojo_disconnect_during_udp_send() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    let udp_connect_code = OK;
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        Some(udp_connect_code),
        // udp_send_code
        None,
        // udp_on_received_code
        None,
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        None,
    );
    fixture
        .fake_network_context()
        .set_disconnect_during_udp_send_attempt(true);
    fixture.run_prober_expecting_result(ERR_FAILED, ProbeExitEnum::MojoDisconnectFailure);
}

#[test]
fn bad_udp_network_code_on_receive() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_code
        Some(OK),
        // udp_on_received_code
        Some(ERR_CONNECTION_FAILED),
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        Some(TimeDelta::from_secs(1)),
    );
    fixture.run_prober_expecting_result(
        ERR_CONNECTION_FAILED,
        ProbeExitEnum::NetworkErrorOnReceiveFailure,
    );
}

#[test]
fn no_data_received_on_receive_failure() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_code
        Some(OK),
        // udp_on_received_code
        Some(OK),
        // udp_on_received_data
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        Some(TimeDelta::from_secs(1)),
    );
    fixture.run_prober_expecting_result(ERR_FAILED, ProbeExitEnum::NoDataReceivedFailure);
}

#[test]
fn mojo_disconnect_during_udp_receive() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_code
        Some(OK),
        // udp_on_received_code
        Some(OK),
        // udp_on_received_data
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        Some(TimeDelta::from_secs(1)),
    );
    fixture
        .fake_network_context()
        .set_disconnect_during_udp_receive_attempt(true);
    fixture.run_prober_expecting_result(ERR_FAILED, ProbeExitEnum::MojoDisconnectFailure);
}

#[test]
fn probe_timeout_during_udp_connection() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_complete_code
        None,
        // udp_on_received_code
        None,
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(15)),
        // send_delay
        None,
        // receive_delay
        None,
    );
    fixture.run_prober_expecting_result(ERR_TIMED_OUT, ProbeExitEnum::Timeout);
}

#[test]
fn probe_timeout_during_udp_send() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_complete_code
        Some(OK),
        // udp_on_received_code
        None,
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(15)),
        // receive_delay
        None,
    );
    fixture.run_prober_expecting_result(ERR_TIMED_OUT, ProbeExitEnum::Timeout);
}

#[test]
fn probe_timeout_during_udp_receive() {
    let mut fixture = Fixture::new();
    let fake_dns_result =
        DnsResult::new(OK, resolve_error_info(OK), fake_address_list(), Vec::new());
    fixture.initialize_prober_network_context(
        Some(fake_dns_result),
        // udp_connect_code
        Some(OK),
        // udp_send_complete_code
        Some(OK),
        // udp_on_received_code
        Some(OK),
        None,
    );
    fixture.set_udp_delays(
        // connection_delay
        Some(TimeDelta::from_secs(1)),
        // send_delay
        Some(TimeDelta::from_secs(1)),
        // receive_delay
        Some(TimeDelta::from_secs(15)),
    );
    fixture.run_prober_expecting_result(ERR_TIMED_OUT, ProbeExitEnum::Timeout);
}
