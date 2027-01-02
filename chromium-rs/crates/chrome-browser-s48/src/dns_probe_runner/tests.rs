// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/net/dns_probe_runner_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsConfigOverrides, HostResolver,
};
use net_base_s2::net_error_list::{
    ERR_CERT_COMMON_NAME_INVALID, ERR_DNS_CACHE_MISS, ERR_DNS_FORMAT_ERROR,
    ERR_DNS_NOT_IMPLEMENTED, ERR_DNS_OTHER_FAILURE, ERR_DNS_REFUSED,
    ERR_DNS_SECURE_RESOLVER_HOSTNAME_RESOLUTION_FAILED, ERR_DNS_SERVER_FAILURE, ERR_DNS_TIMED_OUT,
    ERR_NAME_NOT_RESOLVED, OK,
};

use super::test_util::{
    resolve_error_info, FakeHostResolver, HangingHostResolver, Response, SingleResult,
};
use super::{CreateHostResolver, DnsProbeRunner, NetworkContextGetter, ProbeResult};

/// `FakeNetworkContext` of the C++ test: creates one host resolver, which
/// answers with `result_list`.
struct SingleResolverNetworkContext {
    result_list: RefCell<Option<Vec<SingleResult>>>,
    resolver: RefCell<Option<Receiver<dyn HostResolver>>>,
}

impl SingleResolverNetworkContext {
    fn new(result_list: Vec<SingleResult>) -> Self {
        Self {
            result_list: RefCell::new(Some(result_list)),
            resolver: RefCell::new(None),
        }
    }
}

impl CreateHostResolver for SingleResolverNetworkContext {
    fn create_host_resolver(
        &self,
        _config_overrides: Option<DnsConfigOverrides>,
        receiver: PendingReceiver<dyn HostResolver>,
    ) {
        assert!(self.resolver.borrow().is_none(), "only one resolver");
        let result_list = self
            .result_list
            .borrow_mut()
            .take()
            .expect("the result list is moved into the first resolver");
        let resolver: Rc<dyn HostResolver> = Rc::new(FakeHostResolver::new(result_list));
        *self.resolver.borrow_mut() = Some(receiver.bind(resolver));
    }
}

/// `FirstHangingThenFakeResolverNetworkContext`: the first host resolver
/// hangs, and the others answer with `result_list`.
struct FirstHangingThenFakeResolverNetworkContext {
    call_num: Cell<usize>,
    result_list: Vec<SingleResult>,
    resolver: RefCell<Option<Receiver<dyn HostResolver>>>,
}

impl FirstHangingThenFakeResolverNetworkContext {
    fn new(result_list: Vec<SingleResult>) -> Self {
        Self {
            call_num: Cell::new(0),
            result_list,
            resolver: RefCell::new(None),
        }
    }

    /// `DestroyHostResolver`.
    fn destroy_host_resolver(&self) {
        let old = self.resolver.borrow_mut().take();
        drop(old);
    }
}

impl CreateHostResolver for FirstHangingThenFakeResolverNetworkContext {
    fn create_host_resolver(
        &self,
        _config_overrides: Option<DnsConfigOverrides>,
        receiver: PendingReceiver<dyn HostResolver>,
    ) {
        let resolver: Rc<dyn HostResolver> = if self.call_num.get() == 0 {
            Rc::new(HangingHostResolver::default())
        } else {
            Rc::new(FakeHostResolver::new(self.result_list.clone()))
        };
        self.call_num.set(self.call_num.get() + 1);
        let bound = receiver.bind(resolver);
        let old = self.resolver.borrow_mut().replace(bound);
        drop(old);
    }
}

type SingleContext = SingleResolverNetworkContext;

/// `SetupTest(result_list)`: a network context with one resolver, and a runner
/// that uses it.
fn setup_test(
    queue: &TaskQueue,
    result_list: Vec<SingleResult>,
) -> (Rc<SingleContext>, DnsProbeRunner<SingleContext>) {
    let context = Rc::new(SingleResolverNetworkContext::new(result_list));
    let getter_context = Rc::clone(&context);
    let getter: NetworkContextGetter<SingleContext> =
        Rc::new(move || Some(Rc::clone(&getter_context)));
    let runner = DnsProbeRunner::new(DnsConfigOverrides::default(), getter, queue.clone());
    (context, runner)
}

/// `SetupTest(query_result, resolve_error_info, query_response)`.
fn setup_test_single(
    queue: &TaskQueue,
    query_result: i32,
    error: i32,
    query_response: Response,
) -> (Rc<SingleContext>, DnsProbeRunner<SingleContext>) {
    setup_test(
        queue,
        vec![SingleResult::new(
            query_result,
            resolve_error_info(error),
            query_response,
        )],
    )
}

/// `RunTest(expected_probe_result)`: runs one probe, and checks that its
/// callback ran once and that the result is `expected`.
fn run_test<N: ?Sized + CreateHostResolver + 'static>(
    queue: &TaskQueue,
    runner: &DnsProbeRunner<N>,
    expected: ProbeResult,
) {
    let called = Rc::new(Cell::new(0));
    let callback_called = Rc::clone(&called);
    runner.run_probe(Box::new(move || {
        assert_eq!(0, callback_called.get(), "the callback ran twice");
        callback_called.set(callback_called.get() + 1);
    }));
    assert!(runner.is_running());
    queue.run_until_idle();
    assert!(!runner.is_running());
    assert_eq!(1, called.get());
    assert_eq!(expected, runner.result());
}

#[test]
fn probe_ok() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(&queue, OK, OK, Response::OneAddressResponse);
    run_test(&queue, &runner, ProbeResult::Correct);
}

#[test]
fn probe_empty() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(&queue, OK, OK, Response::NoResponse);
    run_test(&queue, &runner, ProbeResult::Incorrect);
}

#[test]
fn probe_timeout() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(
        &queue,
        ERR_NAME_NOT_RESOLVED,
        ERR_DNS_TIMED_OUT,
        Response::NoResponse,
    );
    run_test(&queue, &runner, ProbeResult::Unreachable);
}

#[test]
fn probe_nxdomain() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(
        &queue,
        ERR_NAME_NOT_RESOLVED,
        ERR_NAME_NOT_RESOLVED,
        Response::NoResponse,
    );
    run_test(&queue, &runner, ProbeResult::Incorrect);
}

/// `DnsProbeRunnerFailingTest`, one case for each value of the parameter.
#[test]
fn probe_failing() {
    for net_error in [
        ERR_DNS_FORMAT_ERROR,
        ERR_DNS_SERVER_FAILURE,
        ERR_DNS_NOT_IMPLEMENTED,
        ERR_DNS_REFUSED,
        ERR_DNS_OTHER_FAILURE,
    ] {
        let queue = TaskQueue::default();
        let (_context, runner) = setup_test_single(
            &queue,
            ERR_NAME_NOT_RESOLVED,
            net_error,
            Response::NoResponse,
        );
        run_test(&queue, &runner, ProbeResult::Failing);
    }
}

#[test]
fn probe_dns_not_run() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(
        &queue,
        ERR_NAME_NOT_RESOLVED,
        ERR_DNS_CACHE_MISS,
        Response::NoResponse,
    );
    run_test(&queue, &runner, ProbeResult::Unknown);
}

#[test]
fn probe_secure_dns_hostname_not_resolved() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(
        &queue,
        ERR_NAME_NOT_RESOLVED,
        ERR_DNS_SECURE_RESOLVER_HOSTNAME_RESOLUTION_FAILED,
        Response::NoResponse,
    );
    run_test(&queue, &runner, ProbeResult::Unreachable);
}

#[test]
fn probe_secure_dns_certificate_error() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test_single(
        &queue,
        ERR_NAME_NOT_RESOLVED,
        ERR_CERT_COMMON_NAME_INVALID,
        Response::NoResponse,
    );
    run_test(&queue, &runner, ProbeResult::Unreachable);
}

#[test]
fn two_probes() {
    let queue = TaskQueue::default();
    let (_context, runner) = setup_test(
        &queue,
        vec![
            SingleResult::new(OK, resolve_error_info(OK), Response::OneAddressResponse),
            SingleResult::new(
                ERR_NAME_NOT_RESOLVED,
                resolve_error_info(ERR_NAME_NOT_RESOLVED),
                Response::NoResponse,
            ),
        ],
    );
    run_test(&queue, &runner, ProbeResult::Correct);
    run_test(&queue, &runner, ProbeResult::Incorrect);
}

#[test]
fn mojo_connection_error() {
    // The getter gives a HangingHostResolver the first time, and a
    // FakeHostResolver the second time.
    let queue = TaskQueue::default();
    let network_context = Rc::new(FirstHangingThenFakeResolverNetworkContext::new(vec![
        SingleResult::new(OK, resolve_error_info(OK), Response::OneAddressResponse),
    ]));
    let getter_context = Rc::clone(&network_context);
    let getter: NetworkContextGetter<FirstHangingThenFakeResolverNetworkContext> =
        Rc::new(move || Some(Rc::clone(&getter_context)));
    let runner = DnsProbeRunner::new(DnsConfigOverrides::default(), getter, queue.clone());

    let called = Rc::new(Cell::new(false));
    let callback_called = Rc::clone(&called);
    runner.run_probe(Box::new(move || {
        assert!(!callback_called.get(), "the callback ran twice");
        callback_called.set(true);
    }));
    assert!(runner.is_running());
    queue.run_until_idle();
    assert!(runner.is_running());
    assert!(!called.get());

    // Destroying the hanging resolver while the runner waits for its answer
    // makes the runner report UNKNOWN, since the resolver never answered.
    network_context.destroy_host_resolver();
    queue.run_until_idle();
    assert!(!runner.is_running());
    assert!(called.get());
    assert_eq!(ProbeResult::Unknown, runner.result());

    // The next probe uses the resolver that the getter creates the second time.
    run_test(&queue, &runner, ProbeResult::Correct);
}
