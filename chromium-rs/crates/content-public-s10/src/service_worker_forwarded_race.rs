// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/service_worker/forwarded_race_network_request_url_loader_factory.h`
//! and `.cc`.
//!
//! A `URLLoaderFactory` for BestEffortServiceWorker (crbug.com/1420517). The
//! race network request is started outside the service worker, and its response
//! is reused as the result of the fetch event. This factory fuses the client
//! pipe of the race request into the one the renderer uses, so that the
//! renderer gets the response without a second request.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::feature::Feature;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::url::mojom::url::Url;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::pipe_fusing::{fuse_url_loader, fuse_url_loader_client, make_self_owned_url_loader};

/// `kServiceWorkerRaceNetworkRequestCloseUnconsumedClientPipe`. Closes the
/// unconsumed client pipes when the renderer's factory disconnects.
pub const SERVICE_WORKER_RACE_NETWORK_REQUEST_CLOSE_UNCONSUMED_CLIENT_PIPE: Feature = Feature {
    name: "ServiceWorkerRaceNetworkRequestCloseUnconsumedClientPipe",
    enabled_by_default: false,
};

/// `kKillSwitchForRaceNetworkRequestMultipleCreateLoaderAndStartCalls`.
const KILL_SWITCH_FOR_RACE_NETWORK_REQUEST_MULTIPLE_CREATE_LOADER_AND_START_CALLS: Feature =
    Feature {
        name: "KillSwitchForRaceNetworkRequestMultipleCreateLoaderAndStartCalls",
        enabled_by_default: true,
    };

/// `kServiceWorkerRaceNetworkRequestURLLoaderProxy`. Proxies the URLLoader
/// control pipe in the browser. Used as a killswitch.
const SERVICE_WORKER_RACE_NETWORK_REQUEST_URL_LOADER_PROXY: Feature = Feature {
    name: "ServiceWorkerRaceNetworkRequestURLLoaderProxy",
    enabled_by_default: true,
};

/// What the factory asks of the browser process: the feature states, the
/// histograms, `ReportBadMessage` and `DumpWithoutCrashing`.
pub trait RaceNetworkRequestHost {
    /// `base::FeatureList::IsEnabled`.
    fn is_enabled(&self, feature: &Feature) -> bool;
    /// `base::UmaHistogramBoolean`.
    fn uma_histogram_boolean(&self, name: &str, sample: bool);
    /// `ReportBadMessage`. The host decides what a bad message does.
    fn report_bad_message(&self, reason: &str);
    /// `base::debug::DumpWithoutCrashing`, with the crash keys `race_req_url` and
    /// `race_req_is_main`.
    fn dump_without_crashing(&self, url: &str, is_main_resource: bool);
}

/// The state of one factory. The factory's receiver refers to it weakly, so the
/// receiver does not keep the factory alive.
struct Inner {
    queue: TaskQueue,
    host: Rc<dyn RaceNetworkRequestHost>,
    receiver: RefCell<Option<Receiver<dyn URLLoaderFactory>>>,
    client_receiver: RefCell<Option<PendingReceiver<dyn URLLoaderClient>>>,
    loader: RefCell<Option<PendingRemote<dyn URLLoader>>>,
    fallback_factory: Rc<dyn SharedURLLoaderFactory>,
    is_main_resource: bool,
    is_data_pipe_fused: Cell<bool>,
}

/// A `URLLoaderFactory` that fuses the race request's client pipe into the
/// renderer's. See the module documentation.
pub struct ServiceWorkerForwardedRaceNetworkRequestURLLoaderFactory {
    inner: Rc<Inner>,
}

impl ServiceWorkerForwardedRaceNetworkRequestURLLoaderFactory {
    /// Creates the factory. `client_receiver` is the receiver of the client pipe
    /// that the renderer reads from. `fallback_factory` starts the requests that
    /// the race cannot take over.
    pub fn new(
        client_receiver: PendingReceiver<dyn URLLoaderClient>,
        fallback_factory: Rc<dyn SharedURLLoaderFactory>,
        is_main_resource: bool,
        queue: TaskQueue,
        host: Rc<dyn RaceNetworkRequestHost>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                queue,
                host,
                receiver: RefCell::new(None),
                client_receiver: RefCell::new(Some(client_receiver)),
                loader: RefCell::new(None),
                fallback_factory,
                is_main_resource,
                is_data_pipe_fused: Cell::new(false),
            }),
        }
    }

    /// `InitURLLoaderNewPipeAndPassReceiver()`: creates the pipe of the race
    /// request's URLLoader, keeps its remote, and returns its receiver.
    pub fn init_url_loader_new_pipe_and_pass_receiver(&self) -> PendingReceiver<dyn URLLoader> {
        let (remote, receiver) = pipe::<dyn URLLoader>(&self.inner.queue);
        *self.inner.loader.borrow_mut() = Some(remote);
        receiver
    }

    /// `TakeURLLoader()`: reclaims the race request's URLLoader remote, when it has
    /// not been fused yet. Returns `None` if `create_loader_and_start` has already
    /// taken it.
    ///
    /// # Panics
    ///
    /// Panics for a main resource, as the C++ `CHECK` does.
    pub fn take_url_loader(&self) -> Option<PendingRemote<dyn URLLoader>> {
        assert!(
            !self.inner.is_main_resource,
            "take_url_loader called for a main resource"
        );
        self.inner.loader.borrow_mut().take()
    }
}

impl Inner {
    /// `CreateLoaderAndStart()`.
    fn create_loader_and_start(
        &self,
        receiver: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let histogram = format!(
            "ServiceWorker.FetchEvent.{}.RaceNetworkRequest.ForwardedFactory.CreateLoaderAndStart.MultipleCalls",
            if self.is_main_resource {
                "MainResource"
            } else {
                "Subresource"
            }
        );
        self.host
            .uma_histogram_boolean(&histogram, self.is_data_pipe_fused.get());

        if !self.is_data_pipe_fused.get() {
            self.is_data_pipe_fused.set(true);
            let loader = self.loader.borrow_mut().take();
            let Some(loader) = loader else {
                // The subresource loader has already reclaimed `loader_` to continue
                // handling the network request after fetch handler fallback. Dispatch
                // this request via `fallback_factory_`.
                assert!(!self.is_main_resource, "the main resource loader was taken");
                self.fallback_factory.create_loader_and_start(
                    receiver,
                    request_id,
                    options,
                    request,
                    client,
                    traffic_annotation,
                );
                return;
            };

            // The URLLoaderClient is a data delivery channel (outgoing from the
            // network process to the renderer) and exposes no control method that
            // the renderer can use to drive the network process. The client pipes
            // are fused directly.
            let client_receiver = self.client_receiver.borrow_mut().take();
            let fused = match client_receiver {
                Some(client_receiver) => fuse_url_loader_client(client_receiver, client),
                None => false,
            };
            assert!(fused, "FusePipes failed for {}", request.url.url);

            if self.is_main_resource
                && self
                    .host
                    .is_enabled(&SERVICE_WORKER_RACE_NETWORK_REQUEST_URL_LOADER_PROXY)
            {
                // The URLLoader is a control channel. A renderer could call
                // FollowRedirect on it to drive redirects on a privileged loader. To
                // prevent this, the browser proxies the URLLoader and blocks
                // FollowRedirect.
                let remote = loader.bind();
                let proxy = Rc::new(URLLoaderProxy {
                    host: self.host.clone(),
                    remote,
                });
                make_self_owned_url_loader(proxy, receiver);
            } else {
                // For subresources, the control pipe is fused directly as the loader
                // does not have browser-level privileges.
                let fused = fuse_url_loader(receiver, loader);
                assert!(fused, "FusePipes failed for {}", request.url.url);
            }
        } else {
            self.host
                .dump_without_crashing(&request.url.url, self.is_main_resource);
            // A legitimate renderer never reaches this branch. If it does, the
            // renderer is compromised or severely buggy.
            if self.host.is_enabled(
                &KILL_SWITCH_FOR_RACE_NETWORK_REQUEST_MULTIPLE_CREATE_LOADER_AND_START_CALLS,
            ) {
                self.host.report_bad_message(
                    "ServiceWorkerForwardedRaceNetworkRequestURLLoaderFactory: \
                     CreateLoaderAndStart called multiple times.",
                );
            } else {
                // If already fused, create a new URLLoader and start the new request.
                self.fallback_factory.create_loader_and_start(
                    receiver,
                    request_id,
                    options,
                    request,
                    client,
                    traffic_annotation,
                );
            }
        }
    }

    /// `OnDisconnect()`: closes the client pipe, if the race request has not fused
    /// it. The client then sees that its peer is gone and aborts the data pipe
    /// that it has not read.
    fn on_disconnect(&self) {
        let client_receiver = self.client_receiver.borrow_mut().take();
        drop(client_receiver);
    }
}

/// Binds the factory's receiver. Its target holds the factory weakly.
struct FactoryTarget {
    inner: Weak<Inner>,
}

impl URLLoaderFactory for FactoryTarget {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        if let Some(inner) = self.inner.upgrade() {
            inner.create_loader_and_start(
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            );
        }
    }

    fn clone(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        if let Some(inner) = self.inner.upgrade() {
            bind_factory_receiver(&inner, receiver);
        }
    }
}

/// `Clone(receiver)`: binds `receiver` to the factory.
fn bind_factory_receiver(inner: &Rc<Inner>, receiver: PendingReceiver<dyn URLLoaderFactory>) {
    let target = Rc::new(FactoryTarget {
        inner: Rc::downgrade(inner),
    });
    let bound = receiver.bind(target);
    if inner
        .host
        .is_enabled(&SERVICE_WORKER_RACE_NETWORK_REQUEST_CLOSE_UNCONSUMED_CLIENT_PIPE)
    {
        let weak = Rc::downgrade(inner);
        bound.set_disconnect_handler(move || {
            if let Some(inner) = weak.upgrade() {
                inner.on_disconnect();
            }
        });
    }
    let previous = inner.receiver.replace(Some(bound));
    // The C++ binds the receiver once. A second `Clone` is a programming error.
    assert!(previous.is_none(), "Clone called while bound");
}

impl URLLoaderFactory for ServiceWorkerForwardedRaceNetworkRequestURLLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.inner.create_loader_and_start(
            loader,
            request_id,
            options,
            request,
            client,
            traffic_annotation,
        );
    }

    fn clone(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        bind_factory_receiver(&self.inner, receiver);
    }
}

/// `URLLoaderProxy`: a URLLoader that forwards the safe control messages of the
/// renderer (`SetPriority`) to the loader, and reports `FollowRedirect` as a bad
/// message. It prevents renderers from driving redirects on loaders that the
/// browser holds.
struct URLLoaderProxy {
    host: Rc<dyn RaceNetworkRequestHost>,
    remote: Remote<dyn URLLoader>,
}

impl URLLoader for URLLoaderProxy {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<Url>,
    ) {
        // Renderers never drive redirects for main resource navigations.
        self.host
            .report_bad_message("URLLoaderProxy: FollowRedirect is forbidden from renderer.");
    }

    fn set_priority(
        &self,
        priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
        intra_priority_value: i32,
    ) {
        self.remote
            .call(move |loader| loader.set_priority(priority, intra_priority_value));
    }
}
