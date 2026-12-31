// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/mojo_host_resolver_impl.{h,cc}`.
//!
//! Each `Resolve` makes a `Job`, which is kept in the list of pending jobs.
//! A job leaves the list when its resolution completes or its client
//! disconnects. The list is keyed by a number that never repeats, which plays
//! the part of the `std::list` iterator of the C++: a job keeps its key, and
//! the list finds it again by that key. The job holds a `Weak` to the list, so
//! the two do not form a cycle. A job is taken out of the list before it is
//! dropped, so that a drop that completes other jobs can run without a borrow
//! of the list.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIpAddress;
use chromium_mojom::services::proxy_resolver::public::mojom::proxy_resolver::HostResolverRequestClient;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver::{HostResolver, ResolveHostParameters, ResolveHostRequest};
use net_extras_s1::net_log_with_source::NetLogWithSource;

use crate::ip_address_mojom_traits::address_bytes;

/// `net::ERR_IO_PENDING`.
const ERR_IO_PENDING: i32 = -1;

/// The key of a job in the list: the iterator of the C++.
type JobKey = u64;

/// The state that the jobs share with the service: the list of pending jobs.
#[derive(Default)]
struct PendingJobs {
    /// The key of the next job. Keys grow, so the newest job has the largest.
    next_key: Cell<JobKey>,
    /// `pending_jobs_`. The newest job is the first in the C++ list, as
    /// `emplace_front` puts it: here it has the largest key.
    jobs: RefCell<BTreeMap<JobKey, Rc<Job>>>,
}

impl PendingJobs {
    /// `DeleteJob`: takes the job with `key` out of the list and drops it. The
    /// job is dropped after the borrow of the list has ended.
    fn delete_job(&self, key: JobKey) {
        let removed = self.jobs.borrow_mut().remove(&key);
        drop(removed);
    }
}

/// `MojoHostResolverImpl::Job`.
struct Job {
    /// `resolver_service_`: the list that holds this job.
    jobs: Weak<PendingJobs>,
    /// `client_`: the client that gets the result.
    client: Remote<dyn HostResolverRequestClient>,
    /// `request_`: taken when the request completes.
    request: RefCell<Option<Box<dyn ResolveHostRequest>>>,
    /// `iter_`: this job's key in the list of pending jobs.
    iter: Cell<JobKey>,
}

impl Job {
    /// `Job::Job`: creates the request. It does not start it.
    fn new(
        jobs: Weak<PendingJobs>,
        resolver: &dyn HostResolver,
        hostname: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        is_ex: bool,
        net_log: &NetLogWithSource<'_>,
        client: PendingRemote<dyn HostResolverRequestClient>,
    ) -> Rc<Job> {
        let mut parameters = ResolveHostParameters::default();
        if !is_ex {
            parameters.dns_query_type = DnsQueryType::A;
        }
        let request = resolver.create_request_for_host_port(
            &HostPortPair::new(hostname, 0),
            network_anonymization_key,
            // There is currently no use case for targeting a specific network
            // when ProxyResolvingClientSocket is used.
            INVALID_NETWORK_HANDLE,
            net_log,
            &Some(parameters),
        );
        let client = client.bind();
        Rc::new(Job {
            jobs,
            client,
            request: RefCell::new(Some(request)),
            iter: Cell::new(JobKey::default()),
        })
    }

    /// `Job::set_iter`: records the key of this job in the list.
    fn set_iter(&self, key: JobKey) {
        self.iter.set(key);
    }

    /// `Job::Start`. Completes at once when the request does not go pending.
    fn start(self: &Rc<Self>) {
        let Some(mut request) = self.request.borrow_mut().take() else {
            return;
        };
        let job = Rc::downgrade(self);
        let result = request.start(Box::new(move |result| {
            if let Some(job) = job.upgrade() {
                job.on_resolve_done(result);
            }
        }));
        *self.request.borrow_mut() = Some(request);
        if result != ERR_IO_PENDING {
            self.on_resolve_done(result);
        }
    }

    /// `Job::OnResolveDone`: reports the addresses to the client, then removes
    /// the job from the list.
    fn on_resolve_done(self: &Rc<Self>, result: i32) {
        let result_addresses: Vec<MojomIpAddress> = {
            let request = self.request.borrow();
            match request.as_ref() {
                Some(request) => request
                    .get_address_results()
                    .endpoints()
                    .iter()
                    .map(|endpoint| MojomIpAddress {
                        address_bytes: address_bytes(endpoint.address()).to_vec(),
                    })
                    .collect(),
                None => Vec::new(),
            }
        };
        // `request_.reset()`.
        drop(self.request.borrow_mut().take());
        self.client.call(move |client| {
            client.report_result(result, result_addresses);
        });
        if let Some(jobs) = self.jobs.upgrade() {
            jobs.delete_job(self.iter.get());
        }
    }

    /// `Job::OnMojoDisconnect`: removes the job from the list.
    fn on_mojo_disconnect(self: &Rc<Self>) {
        if let Some(jobs) = self.jobs.upgrade() {
            jobs.delete_job(self.iter.get());
        }
    }
}

/// `network::MojoHostResolverImpl`.
pub struct MojoHostResolverImpl<'a> {
    /// `resolver_`. Not owned: it must outlive the service.
    resolver: &'a dyn HostResolver,
    /// `net_log_`: passed to the resolver for all requests.
    net_log: NetLogWithSource<'a>,
    /// `pending_jobs_`.
    pending_jobs: Rc<PendingJobs>,
}

impl<'a> MojoHostResolverImpl<'a> {
    /// `MojoHostResolverImpl(resolver, net_log)`.
    pub fn new(resolver: &'a dyn HostResolver, net_log: NetLogWithSource<'a>) -> Self {
        Self {
            resolver,
            net_log,
            pending_jobs: Rc::new(PendingJobs::default()),
        }
    }

    /// `request_in_progress()`.
    pub fn request_in_progress(&self) -> bool {
        !self.pending_jobs.jobs.borrow().is_empty()
    }

    /// `Resolve`: starts a job for `hostname`, which reports to `client`.
    pub fn resolve(
        &self,
        hostname: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        is_ex: bool,
        client: PendingRemote<dyn HostResolverRequestClient>,
    ) {
        let job = Job::new(
            Rc::downgrade(&self.pending_jobs),
            self.resolver,
            hostname,
            network_anonymization_key,
            is_ex,
            &self.net_log,
            client,
        );
        // `emplace_front`: the new key is the largest, so the job is the first.
        let key = self.pending_jobs.next_key.get();
        self.pending_jobs.next_key.set(key + 1);
        job.set_iter(key);
        self.pending_jobs
            .jobs
            .borrow_mut()
            .insert(key, Rc::clone(&job));
        // The disconnect handler needs the job, and the job is shared only with
        // the list and with this function, so it is set here.
        let weak_job = Rc::downgrade(&job);
        job.client.set_disconnect_handler(move || {
            if let Some(job) = weak_job.upgrade() {
                job.on_mojo_disconnect();
            }
        });
        job.start();
    }
}

impl Drop for MojoHostResolverImpl<'_> {
    /// The destructor: deletes the jobs one at a time.
    fn drop(&mut self) {
        loop {
            // The first job of the C++ list is the one with the largest key.
            let first = self
                .pending_jobs
                .jobs
                .borrow()
                .last_key_value()
                .map(|(key, _)| *key);
            match first {
                Some(key) => self.pending_jobs.delete_job(key),
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, PendingRemote, Receiver};
    use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomAddress;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use net_base_s2::ip_endpoint::IPEndPoint;
    use net_base_s2::net_error_list::{ERR_FAILED, ERR_NAME_NOT_RESOLVED, OK};
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s3::network_handle::NetworkHandle;
    use net_base_s4::address_list::AddressList;
    use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
    use net_dns_s1::dns_query_type::DnsQueryType;
    use net_dns_s1::host_resolver::{
        create_failing_service_endpoint_request, EntryStaleness, Host, HostResolver,
        ResolveHostParameters, ResolveHostRequest, ServiceEndpointRequest,
    };
    use net_dns_s1::host_resolver_results::HostResolverEndpointResult;
    use net_dns_s1::resolve_error_info::ResolveErrorInfo;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_ssl_s1::resolution_details::ResolutionDetails;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::Origin;
    use url_s3::scheme_host_port::SchemeHostPort;

    use super::*;
    use crate::ip_address_mojom_traits;

    const EXAMPLE_COM_V4: [u8; 4] = [1, 2, 3, 4];
    const EXAMPLE_COM_V6: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    const CHROMIUM_ORG_V4: [u8; 4] = [8, 8, 8, 8];

    fn example_com_v4() -> IPAddress {
        IPAddress::new(&EXAMPLE_COM_V4)
    }

    fn example_com_v6() -> IPAddress {
        IPAddress::new(&EXAMPLE_COM_V6)
    }

    fn chromium_org_v4() -> IPAddress {
        IPAddress::new(&CHROMIUM_ORG_V4)
    }

    /// The rules of `SetUp()`: the result of a resolution of `host`. With
    /// `ipv4_only`, which is the `A` query of a `Resolve` that is not `is_ex`,
    /// only the IPv4 addresses are kept.
    fn rule_outcome(host: &str, ipv4_only: bool) -> (i32, AddressList) {
        let endpoints = |addresses: Vec<IPAddress>| {
            AddressList::from_endpoints(
                addresses
                    .into_iter()
                    .map(|address| IPEndPoint::new(address, 0, None))
                    .collect(),
            )
        };
        match host {
            "example.com" => {
                let mut addresses = vec![example_com_v4(), example_com_v6()];
                if ipv4_only {
                    addresses.retain(IPAddress::is_ipv4);
                }
                (OK, endpoints(addresses))
            }
            "chromium.org" => (OK, endpoints(vec![chromium_org_v4()])),
            _ => (ERR_NAME_NOT_RESOLVED, AddressList::new()),
        }
    }

    /// A request that is waiting for `complete`, which the fake resolver keeps.
    struct PendingRequest {
        id: usize,
        result: i32,
        addresses: Rc<OnceCell<AddressList>>,
        value: AddressList,
        callback: CompletionOnceCallback,
    }

    #[derive(Default)]
    struct FakeState {
        synchronous: bool,
        ondemand: bool,
        num_resolve: usize,
        next_id: usize,
        last_id: usize,
        last_network_anonymization_key: Option<NetworkAnonymizationKey>,
        pending: Vec<PendingRequest>,
        /// Runs once when the next request for the host is destroyed, before
        /// the request is destroyed.
        destruction_hook: Option<(String, Box<dyn FnOnce()>)>,
        queue: TaskQueue,
    }

    /// Completes the pending request `id`, if it is still pending. The
    /// callback runs after the borrow of the state has ended.
    fn complete(state: &Rc<RefCell<FakeState>>, id: usize) {
        let request = {
            let mut state = state.borrow_mut();
            let index = state.pending.iter().position(|request| request.id == id);
            index.map(|index| state.pending.remove(index))
        };
        if let Some(request) = request {
            let _ = request.addresses.set(request.value);
            (request.callback)(request.result);
        }
    }

    /// A `HostResolver` with fixed rules. Like the mock resolver of the C++
    /// tests, it completes requests later, or on demand, or at once.
    #[derive(Clone)]
    struct FakeResolver {
        state: Rc<RefCell<FakeState>>,
    }

    impl FakeResolver {
        fn new(queue: TaskQueue) -> Self {
            Self {
                state: Rc::new(RefCell::new(FakeState {
                    queue,
                    ..FakeState::default()
                })),
            }
        }

        fn set_synchronous_mode(&self, synchronous: bool) {
            self.state.borrow_mut().synchronous = synchronous;
        }

        fn set_ondemand_mode(&self, ondemand: bool) {
            self.state.borrow_mut().ondemand = ondemand;
        }

        fn num_resolve(&self) -> usize {
            self.state.borrow().num_resolve
        }

        fn last_id(&self) -> usize {
            self.state.borrow().last_id
        }

        fn last_request_network_anonymization_key(&self) -> Option<NetworkAnonymizationKey> {
            self.state.borrow().last_network_anonymization_key.clone()
        }

        fn set_destruction_hook(&self, host: &str, hook: Box<dyn FnOnce()>) {
            self.state.borrow_mut().destruction_hook = Some((host.to_string(), hook));
        }

        /// `ResolveNow(id)`.
        fn resolve_now(&self, id: usize) {
            complete(&self.state, id);
        }

        /// `ResolveAllPending()`: completes the pending requests in order.
        fn resolve_all_pending(&self) {
            let ids: Vec<usize> = self.state.borrow().pending.iter().map(|r| r.id).collect();
            for id in ids {
                complete(&self.state, id);
            }
        }

        fn make_request(
            &self,
            host: String,
            network_anonymization_key: &NetworkAnonymizationKey,
            optional_parameters: &Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            let ipv4_only = optional_parameters
                .as_ref()
                .is_some_and(|parameters| parameters.dns_query_type == DnsQueryType::A);
            Box::new(FakeRequest {
                state: Rc::clone(&self.state),
                host: host.clone(),
                outcome: Some(rule_outcome(&host, ipv4_only)),
                id: None,
                addresses: Rc::new(OnceCell::new()),
                empty: AddressList::new(),
                aliases: BTreeSet::new(),
                stale: None,
                network_anonymization_key: network_anonymization_key.clone(),
            })
        }
    }

    /// The request of the fake resolver.
    struct FakeRequest {
        state: Rc<RefCell<FakeState>>,
        host: String,
        outcome: Option<(i32, AddressList)>,
        id: Option<usize>,
        addresses: Rc<OnceCell<AddressList>>,
        empty: AddressList,
        aliases: BTreeSet<String>,
        stale: Option<EntryStaleness>,
        network_anonymization_key: NetworkAnonymizationKey,
    }

    impl Drop for FakeRequest {
        /// Runs the destruction hook first, as the C++ wrapper does, and then
        /// cancels the request.
        fn drop(&mut self) {
            let hook = {
                let mut state = self.state.borrow_mut();
                match state.destruction_hook.take() {
                    Some((host, hook)) if host == self.host => Some(hook),
                    other => {
                        state.destruction_hook = other;
                        None
                    }
                }
            };
            if let Some(hook) = hook {
                hook();
            }
            if let Some(id) = self.id {
                let cancelled = {
                    let mut state = self.state.borrow_mut();
                    let index = state.pending.iter().position(|request| request.id == id);
                    index.map(|index| state.pending.remove(index))
                };
                drop(cancelled);
            }
        }
    }

    impl ResolveHostRequest for FakeRequest {
        fn start(&mut self, callback: CompletionOnceCallback) -> i32 {
            let (result, value) = self
                .outcome
                .take()
                .unwrap_or((ERR_FAILED, AddressList::new()));
            let mut state = self.state.borrow_mut();
            state.num_resolve += 1;
            state.next_id += 1;
            let id = state.next_id;
            state.last_id = id;
            state.last_network_anonymization_key = Some(self.network_anonymization_key.clone());
            self.id = Some(id);
            if state.synchronous {
                drop(state);
                let _ = self.addresses.set(value);
                return result;
            }
            let ondemand = state.ondemand;
            let queue = state.queue.clone();
            state.pending.push(PendingRequest {
                id,
                result,
                addresses: Rc::clone(&self.addresses),
                value,
                callback,
            });
            drop(state);
            if !ondemand {
                let shared = Rc::clone(&self.state);
                queue.post(move || complete(&shared, id));
            }
            ERR_IO_PENDING
        }

        fn get_address_results(&self) -> &AddressList {
            self.addresses.get().unwrap_or(&self.empty)
        }

        fn get_endpoint_results(&self) -> &[HostResolverEndpointResult] {
            &[]
        }

        fn get_text_results(&self) -> &[String] {
            &[]
        }

        fn get_hostname_results(&self) -> &[net_base_s2::host_port_pair::HostPortPair] {
            &[]
        }

        fn get_dns_alias_results(&self) -> &BTreeSet<String> {
            &self.aliases
        }

        fn get_resolve_error_info(&self) -> ResolveErrorInfo {
            ResolveErrorInfo::default()
        }

        fn get_stale_info(&self) -> &Option<EntryStaleness> {
            &self.stale
        }

        fn get_resolution_details(&self) -> Option<ResolutionDetails> {
            None
        }
    }

    impl HostResolver for FakeResolver {
        fn on_shutdown(&mut self) {}

        fn create_request(
            &self,
            host: SchemeHostPort,
            network_anonymization_key: NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: NetLogWithSource<'_>,
            optional_parameters: Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            let host = String::from_utf8_lossy(host.host()).into_owned();
            self.make_request(host, &network_anonymization_key, &optional_parameters)
        }

        fn create_request_for_host_port(
            &self,
            host: &net_base_s2::host_port_pair::HostPortPair,
            network_anonymization_key: &NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: &NetLogWithSource<'_>,
            optional_parameters: &Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            self.make_request(
                host.host().to_string(),
                network_anonymization_key,
                optional_parameters,
            )
        }

        fn create_service_endpoint_request(
            &self,
            _host: Host,
            _network_anonymization_key: NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: NetLogWithSource<'_>,
            _parameters: ResolveHostParameters,
        ) -> Box<dyn ServiceEndpointRequest> {
            create_failing_service_endpoint_request(ERR_FAILED)
        }

        fn is_happy_eyeballs_v3_enabled(&self) -> bool {
            false
        }
    }

    /// What a client was told: the error and the addresses.
    type ReportedResult = Option<(i32, Vec<IPAddress>)>;

    /// The `TestRequestClient` side that the fixture keeps: the result, and
    /// whether the pipe was closed. Its receiver is dropped to close the pipe.
    struct Client {
        result: Rc<RefCell<ReportedResult>>,
        disconnected: Rc<Cell<bool>>,
        receiver: Option<Receiver<dyn HostResolverRequestClient>>,
    }

    /// The `ReportResult` side of the pipe, which the receiver owns.
    struct ResultSink {
        result: Rc<RefCell<ReportedResult>>,
    }

    impl HostResolverRequestClient for ResultSink {
        fn report_result(&self, error: i32, result: Vec<MojomAddress>) {
            let mut sink = self.result.borrow_mut();
            assert!(sink.is_none(), "ReportResult was called twice");
            let addresses = result
                .iter()
                .filter_map(|address| ip_address_mojom_traits::read(&address.address_bytes))
                .collect();
            *sink = Some((error, addresses));
        }
    }

    impl Client {
        /// `TestRequestClient(receiver)`. The pipe is created here, and the
        /// remote end is returned for `Resolve`.
        fn new(queue: &TaskQueue) -> (PendingRemote<dyn HostResolverRequestClient>, Self) {
            let (remote, receiver) = pipe::<dyn HostResolverRequestClient>(queue);
            let result = Rc::new(RefCell::new(None));
            let target: Rc<dyn HostResolverRequestClient> = Rc::new(ResultSink {
                result: Rc::clone(&result),
            });
            let receiver = receiver.bind(target);
            let disconnected = Rc::new(Cell::new(false));
            let flag = Rc::clone(&disconnected);
            receiver.set_disconnect_handler(move || flag.set(true));
            (
                remote,
                Self {
                    result,
                    disconnected,
                    receiver: Some(receiver),
                },
            )
        }

        fn result(&self) -> Option<(i32, Vec<IPAddress>)> {
            self.result.borrow().clone()
        }

        /// `client.reset()`: closes the pipe.
        fn reset(&mut self) {
            self.receiver.take();
        }
    }

    struct Fixture {
        queue: TaskQueue,
        resolver: FakeResolver,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            Self {
                resolver: FakeResolver::new(queue.clone()),
                queue,
            }
        }
    }

    fn resolve_host(
        service: &MojoHostResolverImpl<'_>,
        host: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        is_ex: bool,
        client: PendingRemote<dyn HostResolverRequestClient>,
    ) {
        service.resolve(host, network_anonymization_key, is_ex, client);
    }

    #[test]
    fn resolve() {
        let fixture = Fixture::new();
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote, client) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote,
        );
        fixture.queue.run_until_idle();
        assert_eq!(client.result(), Some((OK, vec![example_com_v4()])));
    }

    #[test]
    fn resolve_synchronous() {
        let fixture = Fixture::new();
        fixture.resolver.set_synchronous_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote, client) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote,
        );
        fixture.queue.run_until_idle();
        assert_eq!(client.result(), Some((OK, vec![example_com_v4()])));
    }

    #[test]
    fn resolve_multiple() {
        let fixture = Fixture::new();
        fixture.resolver.set_ondemand_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote1, client1) = Client::new(&fixture.queue);
        let (remote2, client2) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote1,
        );
        resolve_host(
            &service,
            "chromium.org",
            &NetworkAnonymizationKey::new(),
            false,
            remote2,
        );
        assert_eq!(fixture.resolver.num_resolve(), 2);
        fixture.resolver.resolve_all_pending();
        fixture.queue.run_until_idle();
        assert_eq!(client1.result(), Some((OK, vec![example_com_v4()])));
        assert_eq!(client2.result(), Some((OK, vec![chromium_org_v4()])));
    }

    #[test]
    fn resolve_duplicate() {
        let fixture = Fixture::new();
        fixture.resolver.set_ondemand_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote1, client1) = Client::new(&fixture.queue);
        let (remote2, client2) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote1,
        );
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote2,
        );
        assert_eq!(fixture.resolver.num_resolve(), 2);
        fixture.resolver.resolve_all_pending();
        fixture.queue.run_until_idle();
        assert_eq!(client1.result(), Some((OK, vec![example_com_v4()])));
        assert_eq!(client2.result(), Some((OK, vec![example_com_v4()])));
    }

    #[test]
    fn resolve_failure() {
        let fixture = Fixture::new();
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote, client) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "failure.fail",
            &NetworkAnonymizationKey::new(),
            false,
            remote,
        );
        fixture.queue.run_until_idle();
        assert_eq!(client.result(), Some((ERR_NAME_NOT_RESOLVED, vec![])));
    }

    #[test]
    fn resolve_ex() {
        let fixture = Fixture::new();
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote, client) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            true,
            remote,
        );
        fixture.queue.run_until_idle();
        let (error, addresses) = client.result().expect("a result");
        assert_eq!(error, OK);
        assert_eq!(addresses.len(), 2);
        assert!(addresses.contains(&example_com_v4()));
        assert!(addresses.contains(&example_com_v6()));
    }

    /// The network anonymization key of the request reaches the resolver.
    #[test]
    fn network_anonymization_key_used() {
        let origin = Origin::create(&Url::default(), &gurl("https://foo.test/"));
        let site = SchemefulSite::from_origin(&Url::default(), &RuleList::default(), &origin);
        let key = NetworkAnonymizationKey::create_same_site(site);

        let fixture = Fixture::new();
        fixture.resolver.set_ondemand_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote, _client) = Client::new(&fixture.queue);
        resolve_host(&service, "example.com", &key, false, remote);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.resolver.num_resolve(), 1);
        assert_eq!(
            fixture.resolver.last_request_network_anonymization_key(),
            Some(key)
        );
    }

    /// Closing the client cancels its request, so the resolver never completes
    /// it.
    #[test]
    fn destroy_client() {
        let fixture = Fixture::new();
        fixture.resolver.set_ondemand_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote, mut client) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote,
        );
        assert_eq!(fixture.resolver.num_resolve(), 1);
        client.reset();
        fixture.queue.run_until_idle();
        fixture.resolver.resolve_all_pending();
        fixture.queue.run_until_idle();
        assert_eq!(client.result(), None);
        assert!(!service.request_in_progress());
    }

    /// Destroying the service destroys its jobs. Cancelling the newer job
    /// completes the older one synchronously, which must be safe.
    #[test]
    fn destroy_service_with_job_destruction_completing_other_job() {
        let fixture = Fixture::new();
        fixture.resolver.set_ondemand_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote1, client1) = Client::new(&fixture.queue);
        let (remote2, client2) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote1,
        );
        let request1_id = fixture.resolver.last_id();
        resolve_host(
            &service,
            "chromium.org",
            &NetworkAnonymizationKey::new(),
            false,
            remote2,
        );
        assert_eq!(fixture.resolver.num_resolve(), 2);

        let resolver = fixture.resolver.clone();
        fixture.resolver.set_destruction_hook(
            "chromium.org",
            Box::new(move || resolver.resolve_now(request1_id)),
        );
        drop(service);
        fixture.queue.run_until_idle();

        assert_eq!(client1.result(), Some((OK, vec![example_com_v4()])));
        assert!(client2.disconnected.get());
        assert_eq!(client2.result(), None);
    }

    /// Closing the client of the newer job cancels it, and that completes the
    /// older job synchronously.
    #[test]
    fn destroy_client_with_job_destruction_completing_other_job() {
        let fixture = Fixture::new();
        fixture.resolver.set_ondemand_mode(true);
        let service = MojoHostResolverImpl::new(&fixture.resolver, NetLogWithSource::default());
        let (remote1, client1) = Client::new(&fixture.queue);
        let (remote2, mut client2) = Client::new(&fixture.queue);
        resolve_host(
            &service,
            "example.com",
            &NetworkAnonymizationKey::new(),
            false,
            remote1,
        );
        let request1_id = fixture.resolver.last_id();
        resolve_host(
            &service,
            "chromium.org",
            &NetworkAnonymizationKey::new(),
            false,
            remote2,
        );
        assert_eq!(fixture.resolver.num_resolve(), 2);

        let resolver = fixture.resolver.clone();
        fixture.resolver.set_destruction_hook(
            "chromium.org",
            Box::new(move || resolver.resolve_now(request1_id)),
        );
        client2.reset();
        fixture.queue.run_until_idle();

        assert_eq!(client1.result(), Some((OK, vec![example_com_v4()])));
        assert!(!service.request_in_progress());
    }
}
