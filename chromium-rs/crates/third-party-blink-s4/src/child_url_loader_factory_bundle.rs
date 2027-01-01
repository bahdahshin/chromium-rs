// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/child_url_loader_factory_bundle.h`
//! and `third_party/blink/renderer/platform/loader/child_url_loader_factory_bundle.cc`.
//!
//! The base classes are `PendingURLLoaderFactoryBundle` and
//! `URLLoaderFactoryBundle` of `third-party-blink-s3`. The classes here add the
//! subresource-proxying, keep-alive and fetch-later factories, and the
//! subresource overrides of a bundle.
//!
//! Differences from the C++:
//! - The C++ bundle is a `SharedURLLoaderFactory`. Here the bundles have inherent
//!   methods, as in `third-party-blink-s3`. `create_loader_and_start` takes the
//!   feature list and the keep-alive metric as arguments, since the C++ reads a
//!   global feature list and records a renderer histogram. It also takes the
//!   isolated-world origin, which the base bundle of `third-party-blink-s3`
//!   takes as an argument.
//! - The associated remote of the fetch-later factory has no endpoint in
//!   `chromium-mojom`. It is a plain remote of the trait
//!   [`FetchLaterLoaderFactory`], with the same two calls the bundle makes.
//! - `PassInterface()` moves the factories in C++. Here the pending bundle is
//!   made from clones, which are new pipes to the same factories, and the old
//!   remotes are dropped when the bundle is consumed.
//! - The clone time is recorded in a `Histograms` that the caller passes in, as
//!   `Blink.ChildURLLoaderFactoryBundle.CloneTime`.
//! - `TransferrableURLLoader` keeps the URL as the mojom string of the request,
//!   which is the canonical spec of the GURL, so the key matches the C++ key.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    pipe, DataPipeConsumer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::load_flags::LOAD_PREFETCH;
use services_network_s3::record_ontransfersizeupdate_utils::{
    record_on_transfer_size_updated_uma, OnTransferSizeUpdatedFrom,
};
use third_party_blink_s3::url_loader_factory_bundle::{
    FactoryRemote, OriginMap, PendingFactory, PendingURLLoaderFactoryBundle, SchemeMap,
    URLLoaderFactoryBundle,
};
use url_s3::origin::Origin;

/// `features::kKeepAliveInBrowserMigration`, enabled by default.
pub static KEEP_ALIVE_IN_BROWSER_MIGRATION: Feature = Feature {
    name: "KeepAliveInBrowserMigration",
    enabled_by_default: true,
};

/// `mojo::PendingAssociatedRemote<blink::mojom::FetchLaterLoaderFactory>`, as a
/// plain pipe.
pub type PendingFetchLaterFactory = PendingRemote<dyn FetchLaterLoaderFactory>;

/// `mojo::AssociatedRemote<blink::mojom::FetchLaterLoaderFactory>`, as a plain
/// remote.
pub type FetchLaterFactoryRemote = Remote<dyn FetchLaterLoaderFactory>;

/// `blink::mojom::FetchLaterLoaderFactory`. No crate has its interface, so this
/// trait has the two calls that the bundle makes.
pub trait FetchLaterLoaderFactory {
    /// `CreateLoader()`. The loader endpoint is `loader`.
    fn create_loader(
        &self,
        loader: PendingReceiver<dyn FetchLaterLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    );

    /// `Clone()`: the factory is cloned into `receiver`.
    fn clone_factory(&self, receiver: PendingReceiver<dyn FetchLaterLoaderFactory>);
}

/// `blink::mojom::FetchLaterLoader`, the loader that `CreateLoader` binds. Its
/// calls are not in this crate.
pub trait FetchLaterLoader {}

/// `FetchUtils::LogFetchKeepAliveRequestSentToServiceMetric`. It records a
/// renderer histogram, and the caller supplies it.
pub trait FetchKeepAliveMetrics {
    /// Called for each request with `keepalive`, before the routing.
    fn log_fetch_keep_alive_request_sent_to_service(&self, request: &URLRequest);
}

/// `blink::mojom::TransferrableURLLoader`: a response that is already started,
/// and the pipes of its loader and client. The subresource overrides of a bundle
/// hold these, keyed by URL.
pub struct TransferrableUrlLoader {
    /// The URL of the request that the loader answers.
    pub url: String,
    /// The response head that `OnReceiveResponse` sends.
    pub head: URLResponseHead,
    /// The body that `OnReceiveResponse` sends, if the loader has one.
    pub body: Option<DataPipeConsumer>,
    /// The loader that the relay forwards the calls of the client to.
    pub url_loader: Option<PendingRemote<dyn URLLoader>>,
    /// The client end that the relay receives the calls of the loader on.
    pub url_loader_client: Option<PendingReceiver<dyn URLLoaderClient>>,
}

/// `ChildPendingURLLoaderFactoryBundle`: the state of a child bundle that can
/// move to another thread, as pending pipes.
pub struct ChildPendingURLLoaderFactoryBundle<L = ()> {
    base: PendingURLLoaderFactoryBundle<L>,
    pending_subresource_proxying_loader_factory: Option<PendingFactory>,
    pending_keep_alive_loader_factory: Option<PendingFactory>,
    pending_fetch_later_loader_factory: Option<PendingFetchLaterFactory>,
}

impl<L> Default for ChildPendingURLLoaderFactoryBundle<L> {
    /// `ChildPendingURLLoaderFactoryBundle()`.
    fn default() -> Self {
        Self::from_base(PendingURLLoaderFactoryBundle::default())
    }
}

impl<L> ChildPendingURLLoaderFactoryBundle<L> {
    /// `ChildPendingURLLoaderFactoryBundle(std::unique_ptr<PendingURLLoaderFactoryBundle>)`:
    /// the base factories, with no child factories.
    pub fn from_base(base: PendingURLLoaderFactoryBundle<L>) -> Self {
        Self {
            base,
            pending_subresource_proxying_loader_factory: None,
            pending_keep_alive_loader_factory: None,
            pending_fetch_later_loader_factory: None,
        }
    }

    /// The constructor with all the arguments.
    // The key `Origin` has a lazily set nonce in a `Cell`. The keys are not
    // changed after they are inserted, as in `third-party-blink-s3`.
    #[allow(clippy::too_many_arguments, clippy::mutable_key_type)]
    pub fn new(
        pending_default_factory: Option<PendingFactory>,
        pending_scheme_specific_factories: SchemeMap,
        pending_isolated_world_factories: OriginMap,
        pending_subresource_proxying_loader_factory: Option<PendingFactory>,
        pending_keep_alive_loader_factory: Option<PendingFactory>,
        pending_fetch_later_loader_factory: Option<PendingFetchLaterFactory>,
        local_resource_loader_config: Option<L>,
        bypass_redirect_checks: bool,
    ) -> Self {
        Self {
            base: PendingURLLoaderFactoryBundle::new(
                pending_default_factory,
                pending_scheme_specific_factories,
                pending_isolated_world_factories,
                local_resource_loader_config,
                bypass_redirect_checks,
            ),
            pending_subresource_proxying_loader_factory,
            pending_keep_alive_loader_factory,
            pending_fetch_later_loader_factory,
        }
    }

    /// `CreateFromDefaultFactoryImpl()`: a pending bundle with only the default
    /// factory. The other factories are empty, and `bypass_redirect_checks` is false.
    pub fn create_from_default_factory_impl(pending_default_factory: PendingFactory) -> Self {
        Self::new(
            Some(pending_default_factory),
            SchemeMap::new(),
            OriginMap::new(),
            None,
            None,
            None,
            None,
            false,
        )
    }

    /// The base pending bundle.
    pub fn base(&mut self) -> &mut PendingURLLoaderFactoryBundle<L> {
        &mut self.base
    }

    /// `pending_subresource_proxying_loader_factory()`.
    pub fn pending_subresource_proxying_loader_factory(&mut self) -> &mut Option<PendingFactory> {
        &mut self.pending_subresource_proxying_loader_factory
    }

    /// `pending_keep_alive_loader_factory()`.
    pub fn pending_keep_alive_loader_factory(&mut self) -> &mut Option<PendingFactory> {
        &mut self.pending_keep_alive_loader_factory
    }

    /// `pending_fetch_later_loader_factory()`.
    pub fn pending_fetch_later_loader_factory(&mut self) -> &mut Option<PendingFetchLaterFactory> {
        &mut self.pending_fetch_later_loader_factory
    }

    /// `IsTrackedChildPendingURLLoaderFactoryBundle()`: false for this class.
    pub fn is_tracked_child_pending_url_loader_factory_bundle(&self) -> bool {
        self.base
            .is_tracked_child_pending_url_loader_factory_bundle()
    }

    /// `ChildPendingURLLoaderFactoryBundle::CreateFactory()`. The local resource
    /// loader config is not moved, as in C++.
    pub fn create_factory(mut self, queue: TaskQueue) -> ChildURLLoaderFactoryBundle<L> {
        *self.base.local_resource_loader_config() = None;
        ChildURLLoaderFactoryBundle::from_pending(queue, self)
    }
}

/// `ChildURLLoaderFactoryBundle`: a bound bundle with the prefetch, keep-alive
/// and fetch-later factories, and the subresource overrides.
pub struct ChildURLLoaderFactoryBundle<L = ()> {
    queue: TaskQueue,
    base: URLLoaderFactoryBundle<L>,
    subresource_proxying_loader_factory: Option<FactoryRemote>,
    keep_alive_loader_factory: Option<FactoryRemote>,
    fetch_later_loader_factory: Option<FetchLaterFactoryRemote>,
    subresource_overrides: BTreeMap<String, TransferrableUrlLoader>,
}

impl<L> ChildURLLoaderFactoryBundle<L> {
    /// `ChildURLLoaderFactoryBundle()`: an empty bundle whose pipes use `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            base: URLLoaderFactoryBundle::new(queue.clone()),
            queue,
            subresource_proxying_loader_factory: None,
            keep_alive_loader_factory: None,
            fetch_later_loader_factory: None,
            subresource_overrides: BTreeMap::new(),
        }
    }

    /// `ChildURLLoaderFactoryBundle(std::unique_ptr<ChildPendingURLLoaderFactoryBundle>)`.
    pub fn from_pending(
        queue: TaskQueue,
        mut pending: ChildPendingURLLoaderFactoryBundle<L>,
    ) -> Self {
        let mut bundle = Self::new(queue);
        bundle.update(&mut pending);
        bundle
    }

    /// `HasBoundDefaultFactory()` of the base bundle.
    pub fn has_bound_default_factory(&self) -> bool {
        self.base.has_bound_default_factory()
    }

    /// `BypassRedirectChecks()` of the base bundle.
    pub fn bypass_redirect_checks(&self) -> bool {
        self.base.bypass_redirect_checks()
    }

    /// `IsHostChildURLLoaderFactoryBundle()`: false for this class.
    pub fn is_host_child_url_loader_factory_bundle(&self) -> bool {
        false
    }

    /// `Update(std::unique_ptr<ChildPendingURLLoaderFactoryBundle>)`: binds the
    /// child factories that `pending` has, then updates the base factories. The
    /// pending factories are taken out of `pending`.
    pub fn update(&mut self, pending: &mut ChildPendingURLLoaderFactoryBundle<L>) {
        if let Some(subresource) = pending.pending_subresource_proxying_loader_factory.take() {
            self.subresource_proxying_loader_factory = Some(subresource.bind());
        }
        if let Some(keep_alive) = pending.pending_keep_alive_loader_factory.take() {
            self.keep_alive_loader_factory = Some(keep_alive.bind());
        }
        if let Some(fetch_later) = pending.pending_fetch_later_loader_factory.take() {
            self.fetch_later_loader_factory = Some(fetch_later.bind());
        }
        self.base.update(&mut pending.base);
    }

    /// `UpdateSubresourceOverrides()`: each override replaces the one with the
    /// same URL. `overrides` is emptied, as the C++ moves out of it.
    pub fn update_subresource_overrides(&mut self, overrides: &mut Vec<TransferrableUrlLoader>) {
        for element in overrides.drain(..) {
            self.subresource_overrides
                .insert(element.url.clone(), element);
        }
    }

    /// `SetSubresourceProxyingLoaderFactory()`.
    pub fn set_subresource_proxying_loader_factory(&mut self, factory: PendingFactory) {
        self.subresource_proxying_loader_factory = Some(factory.bind());
    }

    /// `SetKeepAliveLoaderFactory()`.
    pub fn set_keep_alive_loader_factory(&mut self, factory: PendingFactory) {
        self.keep_alive_loader_factory = Some(factory.bind());
    }

    /// `SetFetchLaterLoaderFactory()`.
    pub fn set_fetch_later_loader_factory(&mut self, factory: PendingFetchLaterFactory) {
        self.fetch_later_loader_factory = Some(factory.bind());
    }

    /// `CreateFetchLaterLoader()`: calls `CreateLoader` of the fetch-later
    /// factory. Calls on an unbound remote are dropped, as the crate's `Remote`
    /// does.
    pub fn create_fetch_later_loader(
        &self,
        loader: PendingReceiver<dyn FetchLaterLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        if let Some(factory) = &self.fetch_later_loader_factory {
            factory.call(move |factory| {
                factory.create_loader(loader, request_id, options, request, traffic_annotation);
            });
        }
    }

    /// `CreateLoaderAndStart()`. An override for the URL of `request` answers
    /// the request first. Then a prefetch goes to the subresource-proxying
    /// factory, a keep-alive request to the keep-alive factory (when the feature
    /// is on), and everything else to the base bundle.
    ///
    /// # Panics
    ///
    /// Panics if `request` is a prefetch and has `keepalive` set. The C++ CHECK
    /// says that the two are disjoint.
    #[allow(clippy::too_many_arguments)]
    pub fn create_loader_and_start(
        &mut self,
        features: &FeatureList,
        metrics: &dyn FetchKeepAliveMetrics,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        isolated_world_origin: Option<&Origin>,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        if let Some(transferrable) = self.subresource_overrides.remove(&request.url.url) {
            let TransferrableUrlLoader {
                head,
                body,
                url_loader,
                url_loader_client,
                ..
            } = transferrable;
            let client_remote = client.bind();
            client_remote.call(move |client| client.on_receive_response(head, body, None));
            make_self_owned_relay(loader, url_loader, url_loader_client, client_remote);
            return;
        }

        // Prefetch is disjoint with keepalive.
        let request_is_prefetch = request.load_flags & LOAD_PREFETCH != 0;
        assert!(
            !(request_is_prefetch && request.keepalive),
            "CHECK failed: !(request_is_prefetch && request.keepalive)"
        );

        // A prefetch goes to the browser process through the subresource-proxying
        // factory, for the special prefetch handling.
        if request_is_prefetch {
            if let Some(factory) = &self.subresource_proxying_loader_factory {
                factory.call(move |factory| {
                    factory.create_loader_and_start(
                        loader,
                        request_id,
                        options,
                        request,
                        client,
                        traffic_annotation,
                    );
                });
                return;
            }
        }

        if request.keepalive {
            metrics.log_fetch_keep_alive_request_sent_to_service(&request);
        }
        if request.keepalive && features.is_enabled(&KEEP_ALIVE_IN_BROWSER_MIGRATION) {
            if let Some(factory) = &self.keep_alive_loader_factory {
                factory.call(move |factory| {
                    factory.create_loader_and_start(
                        loader,
                        request_id,
                        options,
                        request,
                        client,
                        traffic_annotation,
                    );
                });
                return;
            }
        }

        self.base.create_loader_and_start(
            loader,
            request_id,
            options,
            request,
            isolated_world_origin,
            client,
            traffic_annotation,
        );
    }
}

impl<L: Clone> ChildURLLoaderFactoryBundle<L> {
    /// `Clone()`: a pending bundle with a clone of every bound factory. The
    /// subresource overrides are not shared with the clone, as in C++. The time
    /// of the clone is recorded in `histograms`, as the C++ timer does.
    pub fn clone_pending(&self, histograms: &Histograms) -> ChildPendingURLLoaderFactoryBundle<L> {
        let start = Instant::now();
        let pending = self.clone_pending_untimed();
        record_clone_time(histograms, start);
        pending
    }

    /// `PassInterface()`: the pending bundle of this bundle. See the differences
    /// in the module documentation: the factories are cloned, and this bundle is
    /// consumed. The C++ timer is not in `PassInterface`, so none is recorded.
    pub fn pass_interface(self) -> ChildPendingURLLoaderFactoryBundle<L> {
        self.clone_pending_untimed()
    }

    /// The body of `Clone()`, without the timer.
    fn clone_pending_untimed(&self) -> ChildPendingURLLoaderFactoryBundle<L> {
        let mut pending = ChildPendingURLLoaderFactoryBundle::from_base(self.base.clone_pending());
        *pending.pending_subresource_proxying_loader_factory() = self
            .subresource_proxying_loader_factory
            .as_ref()
            .map(|factory| clone_url_loader_factory(&self.queue, factory));
        *pending.pending_keep_alive_loader_factory() = self
            .keep_alive_loader_factory
            .as_ref()
            .map(|factory| clone_url_loader_factory(&self.queue, factory));
        *pending.pending_fetch_later_loader_factory() = self
            .fetch_later_loader_factory
            .as_ref()
            .map(|factory| clone_fetch_later_factory(&self.queue, factory));
        pending
    }
}

/// The histogram of the time of `ChildURLLoaderFactoryBundle::Clone()`, in
/// microseconds (`base::ScopedUmaHistogramTimer` with microsecond times).
pub const CLONE_TIME_HISTOGRAM: &str = "Blink.ChildURLLoaderFactoryBundle.CloneTime";

/// Records the time since `start` in [`CLONE_TIME_HISTOGRAM`].
pub(crate) fn record_clone_time(histograms: &Histograms, start: Instant) {
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    histograms.record(CLONE_TIME_HISTOGRAM, micros);
}

/// A clone of one factory: a new pipe to
/// the same factory.
fn clone_url_loader_factory(queue: &TaskQueue, factory: &FactoryRemote) -> PendingFactory {
    let (pending, receiver) = pipe::<dyn URLLoaderFactory>(queue);
    factory.call(move |factory| URLLoaderFactory::clone(factory, receiver));
    pending
}

/// A clone of the fetch-later factory, as a new pipe.
fn clone_fetch_later_factory(
    queue: &TaskQueue,
    factory: &FetchLaterFactoryRemote,
) -> PendingFetchLaterFactory {
    let (pending, receiver) = pipe::<dyn FetchLaterLoaderFactory>(queue);
    factory.call(move |factory| factory.clone_factory(receiver));
    pending
}

/// The self-owned relay of an overridden subresource, which
/// `MakeSelfOwnedReceiver(URLLoaderRelay)` makes in C++. Calls of the loader go
/// to `loader_sink`; calls of the client source go to `client_sink`.
struct URLLoaderRelay {
    loader_sink: Option<Remote<dyn URLLoader>>,
    /// Receives the calls of the client source. It is held here only to keep the
    /// pipe open, and its target holds a `Weak` to this relay.
    _client_source: Option<Receiver<dyn URLLoaderClient>>,
    client_sink: Remote<dyn URLLoaderClient>,
}

impl URLLoader for URLLoaderRelay {
    fn follow_redirect(
        &self,
        headers_update_params: HttpRequestHeadersUpdateParams,
        new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
        debug_assert!(
            headers_update_params.removed_headers.is_empty()
                && headers_update_params.modified_headers.headers.is_empty()
                && headers_update_params
                    .modified_cors_exempt_headers
                    .headers
                    .is_empty(),
            "Redirect with removed or modified headers was not supported yet. crbug.com/845683"
        );
        debug_assert!(
            new_url.is_none(),
            "Redirect with modified URL was not supported yet. crbug.com/845683"
        );
        if let Some(sink) = &self.loader_sink {
            sink.call(|loader| {
                loader.follow_redirect(HttpRequestHeadersUpdateParams::default(), None);
            });
        }
    }

    fn set_priority(&self, priority: RequestPriority, intra_priority_value: i32) {
        if let Some(sink) = &self.loader_sink {
            sink.call(move |loader| loader.set_priority(priority, intra_priority_value));
        }
    }
}

/// The client end of the relay. It holds a `Weak` to the relay, so that the
/// relay and its receivers do not own each other.
struct RelayClientTarget(Weak<URLLoaderRelay>);

impl RelayClientTarget {
    /// The relay, if it still exists.
    fn relay(&self) -> Option<Rc<URLLoaderRelay>> {
        self.0.upgrade()
    }
}

impl URLLoaderClient for RelayClientTarget {
    fn on_receive_early_hints(&self, early_hints: EarlyHints) {
        if let Some(relay) = self.relay() {
            relay
                .client_sink
                .call(move |client| client.on_receive_early_hints(early_hints));
        }
    }

    fn on_receive_response(
        &self,
        head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        if let Some(relay) = self.relay() {
            relay.client_sink.call(move |client| {
                client.on_receive_response(head, body, cached_metadata);
            });
        }
    }

    fn on_receive_redirect(&self, redirect_info: URLRequestRedirectInfo, head: URLResponseHead) {
        if let Some(relay) = self.relay() {
            relay.client_sink.call(move |client| {
                client.on_receive_redirect(redirect_info, head);
            });
        }
    }

    fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(relay) = self.relay() {
            relay.client_sink.call(move |client| {
                client.on_upload_progress(current_position, total_size, callback);
            });
        }
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        record_on_transfer_size_updated_uma(OnTransferSizeUpdatedFrom::kURLLoaderRelay);
        if let Some(relay) = self.relay() {
            relay.client_sink.call(move |client| {
                client.on_transfer_size_updated(transfer_size_diff);
            });
        }
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        if let Some(relay) = self.relay() {
            relay
                .client_sink
                .call(move |client| client.on_complete(status));
        }
    }
}

/// The loader receivers of the relays that `MakeSelfOwnedReceiver` keeps alive,
/// per thread. A receiver is removed when its pipe is closed.
#[derive(Default)]
struct SelfOwnedRelays {
    next_id: u64,
    receivers: BTreeMap<u64, Receiver<dyn URLLoader>>,
}

thread_local! {
    static SELF_OWNED_RELAYS: RefCell<SelfOwnedRelays> =
        RefCell::new(SelfOwnedRelays::default());
}

/// `MakeSelfOwnedReceiver(URLLoaderRelay(...), loader)`: the relay answers the
/// loader pipe, and lives until that pipe is closed.
fn make_self_owned_relay(
    loader: PendingReceiver<dyn URLLoader>,
    url_loader: Option<PendingRemote<dyn URLLoader>>,
    url_loader_client: Option<PendingReceiver<dyn URLLoaderClient>>,
    client_sink: Remote<dyn URLLoaderClient>,
) {
    let relay = Rc::new_cyclic(|weak: &Weak<URLLoaderRelay>| {
        let client_source = url_loader_client.map(|pending| {
            let target: Rc<dyn URLLoaderClient> = Rc::new(RelayClientTarget(weak.clone()));
            pending.bind(target)
        });
        URLLoaderRelay {
            loader_sink: url_loader.map(PendingRemote::bind),
            _client_source: client_source,
            client_sink,
        }
    });
    let id = SELF_OWNED_RELAYS.with(|owned| {
        let mut owned = owned.borrow_mut();
        let id = owned.next_id;
        owned.next_id += 1;
        id
    });
    let bound = loader.bind(relay);
    bound.set_disconnect_handler(move || {
        // Take the receiver out before it is dropped, so that no borrow is held.
        let removed = SELF_OWNED_RELAYS.with(|owned| owned.borrow_mut().receivers.remove(&id));
        drop(removed);
    });
    SELF_OWNED_RELAYS.with(|owned| {
        owned.borrow_mut().receivers.insert(id, bound);
    });
}
