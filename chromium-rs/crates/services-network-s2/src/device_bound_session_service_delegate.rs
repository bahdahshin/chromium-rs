// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/device_bound_session_service_delegate.{h,cc}`.
//!
//! The delegate asks the browser, through the URL loader observer, which client
//! certificate to use for a device bound session. The browser answers through a
//! `ClientCertificateResponder` that the delegate hands it. Each responder
//! receiver has its own callback, and the C++ `ReceiverSet` context is kept
//! here in a map from the receiver id. The receiver target knows its id, so the
//! C++ `current_context()` and `current_receiver()` are the target's own.
//!
//! The certificates and the certificate request information cross mojo as
//! mojom types. The C++ typemaps for them (`X509Certificate`,
//! `SSLCertRequestInfo`) parse certificates, and no crate in this workspace
//! parses them yet. The caller therefore supplies them as
//! [`CertificateTypemaps`].
//!
//! The C++ `base::Unretained(this)` handlers are `Weak` handles here.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, ReceiverSet, Remote};
use chromium_mojom::services::network::public::mojom::network_param::SSLCertRequestInfo as MojomSSLCertRequestInfo;
use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::{
    ClientCertificateResponder, SSLPrivateKey as MojomSSLPrivateKey,
    URLLoaderNetworkServiceObserver,
};
use chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate as MojomX509Certificate;
use net_device_bound_sessions_s1::session_service::SelectClientCertificateCallback;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::x509_certificate::X509Certificate;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;
use url_s2::gurl::GURL;

use crate::ssl_private_key_proxy::SSLPrivateKeyProxy;

/// The conversions between the net and mojom certificate types, which the
/// C++ typemaps do.
pub trait CertificateTypemaps {
    /// `SSLCertRequestInfo` to its mojom form.
    fn request_info_to_mojom(&self, cert_info: &SSLCertRequestInfo) -> MojomSSLCertRequestInfo;

    /// The mojom certificate as a net certificate. `None` if it does not parse.
    fn certificate_from_mojom(
        &self,
        certificate: MojomX509Certificate,
    ) -> Option<Rc<dyn X509Certificate>>;
}

/// The state of the delegate that the receivers share.
struct Inner {
    /// `url_loader_network_observer_`. It is `None` for a null remote.
    url_loader_network_observer: Option<Remote<dyn URLLoaderNetworkServiceObserver>>,
    receivers: ReceiverSet<dyn ClientCertificateResponder>,
    /// The `SelectClientCertificateCallback` of each receiver, by receiver id.
    contexts: RefCell<BTreeMap<u64, SelectClientCertificateCallback>>,
    task_queue: TaskQueue,
    typemaps: Rc<dyn CertificateTypemaps>,
}

impl Inner {
    /// `current_context()` of the receiver `id`. It is taken out of the map.
    fn take_context(&self, id: u64) -> Option<SelectClientCertificateCallback> {
        self.contexts.borrow_mut().remove(&id)
    }

    /// Calls the callback of the receiver `id`, if it has one. No borrow is held
    /// while the callback runs, because it may call the delegate.
    fn finish(
        &self,
        id: u64,
        certificate: Option<Rc<dyn X509Certificate>>,
        private_key: Option<Rc<dyn SSLPrivateKey>>,
        cancel: bool,
    ) {
        if let Some(callback) = self.take_context(id) {
            callback(certificate, private_key, cancel);
        }
    }
}

/// `OnReceiverDisconnected`: the context of the receiver is cancelled.
fn on_receiver_disconnected(inner: &Inner, id: u64) {
    inner.finish(id, None, None, true);
}

/// The `ClientCertificateResponder` of one receiver. The delegate's answer goes
/// to the callback of that receiver.
struct ResponderTarget {
    id: Cell<u64>,
    inner: Weak<Inner>,
}

impl ClientCertificateResponder for ResponderTarget {
    /// `ContinueWithCertificate`.
    fn continue_with_certificate(
        &self,
        x509_certificate: MojomX509Certificate,
        provider_name: String,
        algorithm_preferences: Vec<u16>,
        ssl_private_key: PendingRemote<dyn MojomSSLPrivateKey>,
    ) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let id = self.id.get();
        let callback = inner.take_context(id);
        inner.receivers.remove(id);
        let Some(callback) = callback else {
            return;
        };
        let certificate = inner.typemaps.certificate_from_mojom(x509_certificate);
        let proxy = SSLPrivateKeyProxy::new(
            &provider_name,
            &algorithm_preferences,
            Some(ssl_private_key),
            inner.task_queue.clone(),
        );
        callback(certificate, Some(proxy), false);
    }

    /// `ContinueWithoutCertificate`.
    fn continue_without_certificate(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let id = self.id.get();
        let callback = inner.take_context(id);
        inner.receivers.remove(id);
        if let Some(callback) = callback {
            callback(None, None, false);
        }
    }

    /// `CancelRequest`.
    fn cancel_request(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let id = self.id.get();
        let callback = inner.take_context(id);
        inner.receivers.remove(id);
        if let Some(callback) = callback {
            callback(None, None, true);
        }
    }
}

/// `network::DeviceBoundSessionServiceDelegate`.
pub struct DeviceBoundSessionServiceDelegate {
    inner: Rc<Inner>,
}

impl DeviceBoundSessionServiceDelegate {
    /// `DeviceBoundSessionServiceDelegate(url_loader_network_observer)`. The
    /// remote is bound only if it is not null.
    pub fn new(
        url_loader_network_observer: Option<PendingRemote<dyn URLLoaderNetworkServiceObserver>>,
        task_queue: TaskQueue,
        typemaps: Rc<dyn CertificateTypemaps>,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<Inner>| {
            let weak = weak.clone();
            let receivers = ReceiverSet::default();
            receivers.set_disconnect_handler(move |id| {
                if let Some(inner) = weak.upgrade() {
                    on_receiver_disconnected(&inner, id);
                }
            });
            Inner {
                url_loader_network_observer: url_loader_network_observer.map(PendingRemote::bind),
                receivers,
                contexts: RefCell::new(BTreeMap::new()),
                task_queue,
                typemaps,
            }
        });
        Self { inner }
    }

    /// `SelectClientCertificate`. The callback gets the certificate, the key and
    /// whether the request was cancelled. It is cancelled at once if there is no
    /// connected observer. The `url` is not used, as in C++.
    pub fn select_client_certificate(
        &self,
        _url: &GURL,
        cert_info: Rc<SSLCertRequestInfo>,
        callback: SelectClientCertificateCallback,
    ) {
        let Some(observer) = self
            .inner
            .url_loader_network_observer
            .as_ref()
            .filter(|observer| observer.is_connected())
        else {
            callback(None, None, true);
            return;
        };
        let (cert_responder, responder_receiver) =
            pipe::<dyn ClientCertificateResponder>(&self.inner.task_queue);
        let target = Rc::new(ResponderTarget {
            id: Cell::new(0),
            inner: Rc::downgrade(&self.inner),
        });
        let id = self.inner.receivers.add(
            Rc::clone(&target) as Rc<dyn ClientCertificateResponder>,
            responder_receiver,
        );
        target.id.set(id);
        self.inner.contexts.borrow_mut().insert(id, callback);
        let mojom_info = self.inner.typemaps.request_info_to_mojom(&cert_info);
        observer.call(move |observer| {
            observer.on_certificate_requested(None, mojom_info, cert_responder);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_mojom::bindings::{pipe, Receiver};
    use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
    use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;
    use chromium_mojom::services::network::public::mojom::auth::AuthChallengeInfo;
    use chromium_mojom::services::network::public::mojom::cookie_partition_key::CookiePartitionKey;
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
    use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;
    use chromium_mojom::services::network::public::mojom::schemeful_site::SchemefulSite;
    use chromium_mojom::services::network::public::mojom::ssl_info::SSLInfo;
    use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::{
        AuthChallengeResponder, LoadInfo, LocalNetworkAccessResult, TransportType,
    };
    use chromium_mojom::url::mojom::url::Url;

    use super::*;

    /// The certificates of the tests. The tests here use no certificate, so
    /// the typemaps convert only the request information.
    struct FakeTypemaps;

    impl CertificateTypemaps for FakeTypemaps {
        fn request_info_to_mojom(&self, cert_info: &SSLCertRequestInfo) -> MojomSSLCertRequestInfo {
            MojomSSLCertRequestInfo {
                is_proxy: cert_info.is_proxy,
                ..Default::default()
            }
        }

        fn certificate_from_mojom(
            &self,
            _certificate: MojomX509Certificate,
        ) -> Option<Rc<dyn X509Certificate>> {
            None
        }
    }

    /// The observer of the tests. It calls `on_certificate_requested` with the
    /// responder, and the other calls are not made by the delegate.
    struct CertRequestInterceptingObserver {
        on_certificate_requested: Box<dyn Fn(PendingRemote<dyn ClientCertificateResponder>)>,
    }

    impl URLLoaderNetworkServiceObserver for CertRequestInterceptingObserver {
        fn on_ssl_certificate_error(
            &self,
            _url: Url,
            _net_error: i32,
            _ssl_info: SSLInfo,
            _fatal: bool,
            _callback: Box<dyn FnOnce(i32)>,
        ) {
            unreachable!("the delegate does not report certificate errors")
        }

        fn on_certificate_requested(
            &self,
            window_id: Option<UnguessableToken>,
            _cert_info: MojomSSLCertRequestInfo,
            cert_responder: PendingRemote<dyn ClientCertificateResponder>,
        ) {
            assert!(window_id.is_none(), "the delegate sends no window");
            (self.on_certificate_requested)(cert_responder);
        }

        fn on_auth_required(
            &self,
            _window_id: Option<UnguessableToken>,
            _request_id: i32,
            _url: Url,
            _first_auth_attempt: bool,
            _do_not_prompt_for_login: bool,
            _auth_info: AuthChallengeInfo,
            _head_headers: Option<HttpResponseHeaders>,
            _auth_challenge_responder: PendingRemote<dyn AuthChallengeResponder>,
        ) {
            unreachable!("the delegate does not ask for credentials")
        }

        fn on_local_network_access_permission_required(
            &self,
            _transport_type: TransportType,
            _ip_address_space: IPAddressSpace,
            _callback: Box<dyn FnOnce(LocalNetworkAccessResult)>,
        ) {
            unreachable!("the delegate does not ask for local network access")
        }

        fn on_platform_local_network_permission_required(&self, _callback: Box<dyn FnOnce(bool)>) {
            unreachable!("the delegate does not ask for local network access")
        }

        fn on_clear_site_data(
            &self,
            _url: Url,
            _top_level_site: Option<SchemefulSite>,
            _nonce: Option<UnguessableToken>,
            _has_cross_site_ancestor: bool,
            _header_value: String,
            _load_flags: i32,
            _cookie_partition_key: Option<CookiePartitionKey>,
            _partitioned_state_allowed_only: bool,
            _callback: Box<dyn FnOnce()>,
        ) {
            unreachable!("the delegate does not clear site data")
        }

        fn on_loading_state_update(&self, _info: LoadInfo, _callback: Box<dyn FnOnce()>) {
            unreachable!("the delegate does not report loading state")
        }

        fn on_data_use_update(
            &self,
            _network_traffic_annotation_id_hash: i32,
            _recv_bytes: ByteSize,
            _sent_bytes: ByteSize,
        ) {
            unreachable!("the delegate does not report data use")
        }

        fn clone(
            &self,
            _listener: chromium_mojom::bindings::PendingReceiver<
                dyn URLLoaderNetworkServiceObserver,
            >,
        ) {
            unreachable!("the delegate does not clone the observer")
        }

        fn on_web_socket_connected_to_local_network(
            &self,
            _request_url: Url,
            _ip_address_space: IPAddressSpace,
        ) {
            unreachable!("the delegate does not report local network access")
        }

        fn on_url_loader_connected_to_local_network(
            &self,
            _request_url: Url,
            _response_address_space: IPAddressSpace,
            _client_address_space: IPAddressSpace,
            _target_address_space: IPAddressSpace,
        ) {
            unreachable!("the delegate does not report local network access")
        }
    }

    /// The result of `SelectClientCertificate`: the certificate, the key, and
    /// whether the request was cancelled.
    type Selection = Rc<RefCell<Option<(bool, bool)>>>;

    /// Makes a delegate whose observer runs `on_certificate_requested`. The
    /// receiver of the observer is returned too, and must be kept alive.
    fn delegate_with(
        queue: &TaskQueue,
        on_certificate_requested: Box<dyn Fn(PendingRemote<dyn ClientCertificateResponder>)>,
    ) -> (
        DeviceBoundSessionServiceDelegate,
        Receiver<dyn URLLoaderNetworkServiceObserver>,
    ) {
        let (observer_remote, observer_receiver) =
            pipe::<dyn URLLoaderNetworkServiceObserver>(queue);
        let receiver = observer_receiver.bind(Rc::new(CertRequestInterceptingObserver {
            on_certificate_requested,
        }));
        let delegate = DeviceBoundSessionServiceDelegate::new(
            Some(observer_remote),
            queue.clone(),
            Rc::new(FakeTypemaps),
        );
        (delegate, receiver)
    }

    /// Calls `SelectClientCertificate`, and returns where the result goes.
    fn select(delegate: &DeviceBoundSessionServiceDelegate) -> Selection {
        let result: Selection = Rc::new(RefCell::new(None));
        let callback_result = Rc::clone(&result);
        delegate.select_client_certificate(
            &url_parse_s1::gurl("https://example.com"),
            Rc::new(SSLCertRequestInfo::new()),
            Box::new(move |certificate, private_key, cancel| {
                *callback_result.borrow_mut() =
                    Some((certificate.is_some() || private_key.is_some(), cancel));
            }),
        );
        result
    }

    #[test]
    fn select_client_certificate_no_cert_selected() {
        let queue = TaskQueue::default();
        let (delegate, _receiver) = delegate_with(
            &queue,
            Box::new(|responder| {
                let responder = responder.bind();
                responder.call(|responder| responder.continue_without_certificate());
            }),
        );
        let result = select(&delegate);
        queue.run_until_idle();
        assert_eq!(*result.borrow(), Some((false, false)));
    }

    #[test]
    fn select_client_certificate_cancel_selected() {
        let queue = TaskQueue::default();
        let (delegate, _receiver) = delegate_with(
            &queue,
            Box::new(|responder| {
                let responder = responder.bind();
                responder.call(|responder| responder.cancel_request());
            }),
        );
        let result = select(&delegate);
        queue.run_until_idle();
        assert_eq!(*result.borrow(), Some((false, true)));
    }

    #[test]
    fn select_client_certificate_mojo_disconnected() {
        let queue = TaskQueue::default();
        // The responder is dropped at once, so the pipe disconnects.
        let (delegate, _receiver) = delegate_with(&queue, Box::new(|_responder| {}));
        let result = select(&delegate);
        queue.run_until_idle();
        assert_eq!(*result.borrow(), Some((false, true)));
    }

    #[test]
    fn select_client_certificate_no_observer() {
        let queue = TaskQueue::default();
        let delegate =
            DeviceBoundSessionServiceDelegate::new(None, queue.clone(), Rc::new(FakeTypemaps));
        let result = select(&delegate);
        assert_eq!(*result.borrow(), Some((false, true)));
    }
}
