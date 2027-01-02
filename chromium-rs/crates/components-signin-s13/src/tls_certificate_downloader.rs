// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/tls_certificate_downloader.{h,cc}`.
//!
//! The downloader fetches the Trusted Certificate Authority (TCA) root
//! certificate and the Oak Certificate Transparency (OakCT) certificate from
//! the two URLs it is given. It only moves bytes: it does not verify or cache
//! them.
//!
//! Differences from the C++:
//! - The sequence checks are not ported. The downloader is used on one
//!   thread, since it holds `Rc` state.
//! - `NetworkContextGetter` returns an `Rc` of the network context. The C++
//!   `mojo::Remote<URLLoaderFactory>` is a [`RemoteUrlLoaderFactory`], which
//!   forwards the calls of the factory to the remote.
//! - The callbacks that the C++ binds to weak pointers hold a `Weak` of the
//!   state. A callback that runs after the downloader is dropped does nothing,
//!   as in C++. The state is dropped with the downloader, which cancels the
//!   loaders.
//! - The response bodies are `Vec<u8>`, since the C++ `std::string` may hold
//!   any bytes.
//! - The log messages are not ported.
//! - `Download` is a method of the downloader. The C++ virtual method exists
//!   only for fakes, and the fakes here are the test's network context and
//!   loader factory.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::network_context::{
    TrustTokenOperationPolicyVerdict, URLLoaderFactoryParams,
};
use chromium_mojom::services::network::public::mojom::originating_process_id::{
    BrowserProcessId as MojomBrowserProcessId, OriginatingProcessId as MojomOriginatingProcessId,
};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::network_context_getter::NetworkContextGetter;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// `kMaxCertSizeBytes`: the largest body that the downloader accepts.
const MAX_CERT_SIZE_BYTES: usize = 64 * 1024;

/// `TlsCertificateDownloader::PemBundle`: the two certificates as served by
/// SCS, PEM encoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PemBundle {
    /// The TCA root certificate.
    pub tca_pem: Vec<u8>,
    /// The OakCT certificate.
    pub oakct_pem: Vec<u8>,
}

/// `TlsCertificateDownloader::DownloadCallback`. It runs once, with `None` if
/// a download failed.
pub type DownloadCallback = Box<dyn FnOnce(Option<PemBundle>)>;

/// The `mojo::Remote<network::mojom::URLLoaderFactory>` of the C++ class, as a
/// shared `URLLoaderFactory`. Each call is sent through the remote, so it is
/// delivered when the queue of the remote runs.
pub struct RemoteUrlLoaderFactory(Remote<dyn URLLoaderFactory>);

impl RemoteUrlLoaderFactory {
    /// Wraps a bound remote.
    pub fn new(remote: Remote<dyn URLLoaderFactory>) -> Self {
        Self(remote)
    }

    /// `is_connected()`: whether the other end still exists.
    pub fn is_connected(&self) -> bool {
        self.0.is_connected()
    }
}

impl URLLoaderFactory for RemoteUrlLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.0.call(move |factory| {
            factory.create_loader_and_start(
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            );
        });
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        self.0
            .call(move |remote_factory| remote_factory.clone(factory));
    }
}

/// The state of the downloader. The loaders and the callbacks of one download
/// live here.
struct State {
    queue: TaskQueue,
    tca_root_url: GURL,
    oakct_cert_url: GURL,
    network_context_getter: Option<NetworkContextGetter>,
    /// `test_url_loader_factory_`.
    test_url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    /// `url_loader_factory_remote_`.
    url_loader_factory_remote: Option<Rc<RemoteUrlLoaderFactory>>,
    /// `callbacks_`: the callers that wait for the download in flight.
    callbacks: Vec<DownloadCallback>,
    tca_loader: Option<SimpleURLLoader>,
    oakct_loader: Option<SimpleURLLoader>,
    tca_pem: Option<Vec<u8>>,
    oakct_pem: Option<Vec<u8>>,
    /// Alive while the downloader is. It stands for the weak pointer factory of
    /// the C++ class: a callback checks it after it runs a caller's callback.
    alive: Weak<()>,
}

type Shared = Rc<RefCell<State>>;

/// `TlsCertificateDownloader`. Dropping it cancels the download in flight,
/// and the callbacks that wait for it never run.
pub struct TlsCertificateDownloader {
    state: Shared,
    /// Alive while the downloader is.
    _alive: Rc<()>,
}

impl TlsCertificateDownloader {
    /// The constructor. `queue` is the queue of the loaders and of the posted
    /// results. It stands for the current sequence of the C++ class.
    pub fn new(
        tca_root_url: GURL,
        oakct_cert_url: GURL,
        network_context_getter: Option<NetworkContextGetter>,
        queue: TaskQueue,
    ) -> Self {
        let alive = Rc::new(());
        let state = State {
            queue,
            tca_root_url,
            oakct_cert_url,
            network_context_getter,
            test_url_loader_factory: None,
            url_loader_factory_remote: None,
            callbacks: Vec::new(),
            tca_loader: None,
            oakct_loader: None,
            tca_pem: None,
            oakct_pem: None,
            alive: Rc::downgrade(&alive),
        };
        Self {
            state: Rc::new(RefCell::new(state)),
            _alive: alive,
        }
    }

    /// `SetURLLoaderFactoryForTesting`: the factory that the downloads use,
    /// instead of the one of the network context.
    pub fn set_url_loader_factory_for_testing(
        &self,
        test_factory: Option<Rc<dyn URLLoaderFactory>>,
    ) {
        self.state.borrow_mut().test_url_loader_factory = test_factory;
    }

    /// `Download`: downloads both certificates, bypassing the HTTP cache. Runs
    /// `callback` with `None` if either download fails. If a download is in
    /// flight, `callback` joins it. The callback is always run later, through
    /// the queue.
    pub fn download(&self, callback: DownloadCallback) {
        let first = {
            let mut state = self.state.borrow_mut();
            state.callbacks.push(callback);
            state.callbacks.len() == 1
        };
        if !first {
            return;
        }

        let Some(factory) = get_url_loader_factory(&self.state) else {
            // Keep the callback asynchronous even on this early failure.
            let queue = self.state.borrow().queue.clone();
            let weak = Rc::downgrade(&self.state);
            queue.post(move || {
                if let Some(state) = weak.upgrade() {
                    let alive = state.borrow().alive.clone();
                    finish(&state, &alive, None);
                }
            });
            return;
        };

        let (queue, tca_url, oakct_url) = {
            let state = self.state.borrow();
            (
                state.queue.clone(),
                state.tca_root_url.clone(),
                state.oakct_cert_url.clone(),
            )
        };
        let tca_loader = create_loader(&queue, &tca_url);
        let oakct_loader = create_loader(&queue, &oakct_url);

        let weak = Rc::downgrade(&self.state);
        tca_loader.download_to_string(
            Some(Rc::clone(&factory)),
            Box::new(move |body: Option<Vec<u8>>| {
                if let Some(state) = weak.upgrade() {
                    on_tca_downloaded(&state, body);
                }
            }),
            MAX_CERT_SIZE_BYTES,
        );
        let weak = Rc::downgrade(&self.state);
        oakct_loader.download_to_string(
            Some(factory),
            Box::new(move |body: Option<Vec<u8>>| {
                if let Some(state) = weak.upgrade() {
                    on_oakct_downloaded(&state, body);
                }
            }),
            MAX_CERT_SIZE_BYTES,
        );

        let mut state = self.state.borrow_mut();
        state.tca_loader = Some(tca_loader);
        state.oakct_loader = Some(oakct_loader);
    }
}

/// `CreateLoader(url)`: a loader for `url`, which bypasses the cache and sends
/// no credentials.
fn create_loader(queue: &TaskQueue, url: &GURL) -> SimpleURLLoader {
    let request = ResourceRequest {
        method: b"GET".to_vec(),
        url: url.clone(),
        load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
        credentials_mode: CredentialsMode::kOmit,
        ..Default::default()
    };
    // The hash code is an `int32` in the C++ class and a `uint32` in the mojom
    // type, and the two have the same bits.
    let annotation = MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: traffic_annotation().unique_id_hash_code as u32,
    };
    SimpleURLLoader::create(queue.clone(), Box::new(request), annotation)
}

/// The annotation of the certificate fetch. It is the unique ID of the C++
/// `DefineNetworkTrafficAnnotation("private_ai_cert_fetch", ...)`.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new("private_ai_cert_fetch"), "")
}

/// `mojom::URLLoaderFactoryParams::New()`, with the process set to the browser
/// and the isolation info assigned automatically, as `GetURLLoaderFactory()`
/// sets them. The defaults are those of the mojom type.
fn url_loader_factory_params() -> URLLoaderFactoryParams {
    URLLoaderFactoryParams {
        process_id: MojomOriginatingProcessId::BrowserProcessId(MojomBrowserProcessId {}),
        request_initiator_origin_lock: None,
        is_orb_enabled: false,
        ignore_isolated_world_origin: true,
        isolated_world_origin_lock: None,
        unsafe_non_webby_initiator: false,
        disable_web_security: false,
        header_client: None,
        isolation_info: IsolationInfo::default(),
        disable_secure_dns: false,
        is_trusted: false,
        is_outermost_main_frame: false,
        automatically_assign_isolation_info: true,
        top_frame_id: None,
        factory_override: None,
        client_security_state: None,
        coep_reporter: None,
        dip_reporter: None,
        cookie_observer: None,
        trust_token_observer: None,
        shared_dictionary_observer: None,
        url_loader_network_observer: None,
        devtools_observer: None,
        device_bound_session_observer: None,
        trust_token_issuance_policy: TrustTokenOperationPolicyVerdict::kPotentiallyPermit,
        trust_token_redemption_policy: TrustTokenOperationPolicyVerdict::kPotentiallyPermit,
        debug_tag: String::new(),
        cookie_setting_overrides: CookieSettingOverrides::default(),
        devtools_cookie_setting_overrides: CookieSettingOverrides::default(),
        require_cross_site_request_for_cookies: false,
        ignore_factory_reset: false,
        is_main_frame_origin_recently_accessed: false,
        renderer_accessible_http_cache_write_enabled: false,
        network_restrictions_id: None,
        prefer_factory_site_for_cookies: false,
        target_network: None,
        is_storage_access_potentially_allowed: true,
        devtools_throttling_profile_id: None,
    }
}

/// `GetURLLoaderFactory()`: the test factory, or the factory of the network
/// context, which is created once and reused while it is connected.
fn get_url_loader_factory(state: &Shared) -> Option<Rc<dyn URLLoaderFactory>> {
    let (test_factory, remote, getter, queue) = {
        let mut state = state.borrow_mut();
        let remote = match &state.url_loader_factory_remote {
            Some(remote) if remote.is_connected() => Some(Rc::clone(remote)),
            _ => {
                state.url_loader_factory_remote = None;
                None
            }
        };
        (
            state.test_url_loader_factory.clone(),
            remote,
            state.network_context_getter.clone(),
            state.queue.clone(),
        )
    };
    if let Some(test_factory) = test_factory {
        return Some(test_factory);
    }
    if let Some(remote) = remote {
        return Some(remote as Rc<dyn URLLoaderFactory>);
    }

    // The getter is called without a borrow, since the network context may
    // call back into the downloader.
    let network_context = getter?();
    let network_context = network_context?;
    let (pending_remote, pending_receiver) = bindings::pipe::<dyn URLLoaderFactory>(&queue);
    network_context.create_url_loader_factory(pending_receiver, url_loader_factory_params());
    let remote = Rc::new(RemoteUrlLoaderFactory::new(pending_remote.bind()));
    state.borrow_mut().url_loader_factory_remote = Some(Rc::clone(&remote));
    Some(remote as Rc<dyn URLLoaderFactory>)
}

/// `OnTcaDownloaded`: a failed download finishes with `None`. Otherwise the
/// body waits for the other one.
fn on_tca_downloaded(state: &Shared, body: Option<Vec<u8>>) {
    let alive = state.borrow().alive.clone();
    match body {
        None => finish(state, &alive, None),
        Some(body) => {
            state.borrow_mut().tca_pem = Some(body);
            on_downloads_complete(state, &alive);
        }
    }
}

/// `OnOakCtDownloaded`: the same as [`on_tca_downloaded`] for the OakCT
/// certificate.
fn on_oakct_downloaded(state: &Shared, body: Option<Vec<u8>>) {
    let alive = state.borrow().alive.clone();
    match body {
        None => finish(state, &alive, None),
        Some(body) => {
            state.borrow_mut().oakct_pem = Some(body);
            on_downloads_complete(state, &alive);
        }
    }
}

/// `OnDownloadsComplete`: finishes once both certificates are there.
fn on_downloads_complete(state: &Shared, alive: &Weak<()>) {
    let bundle = {
        let mut state = state.borrow_mut();
        match (state.tca_pem.take(), state.oakct_pem.take()) {
            (Some(tca_pem), Some(oakct_pem)) => Some(PemBundle { tca_pem, oakct_pem }),
            (tca_pem, oakct_pem) => {
                // Not both yet: keep what arrived.
                state.tca_pem = tca_pem;
                state.oakct_pem = oakct_pem;
                None
            }
        }
    };
    if let Some(bundle) = bundle {
        finish(state, alive, Some(bundle));
    }
}

/// `Finish(bundle)`: resets the state, then runs the callbacks in order. The
/// callbacks may start another download. Stops if a callback destroys the
/// downloader.
fn finish(state: &Shared, alive: &Weak<()>, bundle: Option<PemBundle>) {
    // Reset all state before running the callbacks, so that they may start
    // another download. The loaders are dropped here, outside the borrow.
    let (tca_loader, oakct_loader, callbacks) = {
        let mut state = state.borrow_mut();
        state.tca_pem = None;
        state.oakct_pem = None;
        (
            state.tca_loader.take(),
            state.oakct_loader.take(),
            std::mem::take(&mut state.callbacks),
        )
    };
    drop(tca_loader);
    drop(oakct_loader);

    for callback in callbacks {
        callback(bundle.clone());
        if alive.upgrade().is_none() {
            return;
        }
    }
}
