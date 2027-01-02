// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/net/core/proxy_bypass_url_loader_factory.{h,cc}`.
//!
//! The factory adds the proxy-bypass load flags to every request, then passes
//! it to the wrapped factory.
//!
//! The C++ `ReceiverSet` holds a reference to the factory, so the cloned pipes
//! keep the factory alive. Here the receivers hold a [`BypassTarget`], which
//! holds the shared state of the factory: the wrapped factory and the receiver
//! set. The receivers and the target form a cycle while a pipe is open, as in
//! C++. A pipe that closes removes its receiver from the set, and with it the
//! cycle.

use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s2::load_flags::{LOAD_BYPASS_PROXY, LOAD_DISABLE_CERT_NETWORK_FETCHES};
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};

/// The state that the factory and its receivers share.
struct Shared {
    /// `wrapped_factory_`.
    wrapped_factory: Rc<dyn SharedURLLoaderFactory>,
    /// `receivers_`: the pipes of `Clone(PendingReceiver)`.
    receivers: ReceiverSet<dyn URLLoaderFactory>,
}

/// The target that a pipe of `Clone(PendingReceiver)` is bound to. It injects
/// the proxy-bypass flags, as the factory does.
struct BypassTarget {
    shared: Rc<Shared>,
}

impl URLLoaderFactory for BypassTarget {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        create_loader_with_bypass(
            self.shared.wrapped_factory.as_ref(),
            loader,
            request_id,
            options,
            request,
            client,
            traffic_annotation,
        );
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        add_receiver(&self.shared, factory);
    }
}

/// Adds the bypass flags to `request`, then starts the loader of `wrapped`.
/// The load flags of the request are kept, and the bypass flags are added.
fn create_loader_with_bypass(
    wrapped: &dyn SharedURLLoaderFactory,
    loader: PendingReceiver<dyn URLLoader>,
    request_id: i32,
    options: u32,
    mut request: URLRequest,
    client: PendingRemote<dyn URLLoaderClient>,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
) {
    request.load_flags |= LOAD_BYPASS_PROXY | LOAD_DISABLE_CERT_NETWORK_FETCHES;
    wrapped.create_loader_and_start(
        loader,
        request_id,
        options,
        request,
        client,
        traffic_annotation,
    );
}

/// `ReceiverSet::Add(this, receiver)`: binds `receiver` to a target that holds
/// the shared state, so that the pipe keeps the factory alive.
fn add_receiver(shared: &Rc<Shared>, receiver: PendingReceiver<dyn URLLoaderFactory>) {
    let target: Rc<dyn URLLoaderFactory> = Rc::new(BypassTarget {
        shared: Rc::clone(shared),
    });
    shared.receivers.add(target, receiver);
}

/// `enterprise_net::ProxyBypassURLLoaderFactory`.
pub struct ProxyBypassURLLoaderFactory {
    shared: Rc<Shared>,
}

impl ProxyBypassURLLoaderFactory {
    /// `ProxyBypassURLLoaderFactory(wrapped_factory)`.
    pub fn new(wrapped_factory: Rc<dyn SharedURLLoaderFactory>) -> Self {
        Self {
            shared: Rc::new(Shared {
                wrapped_factory,
                receivers: ReceiverSet::default(),
            }),
        }
    }
}

impl URLLoaderFactory for ProxyBypassURLLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        create_loader_with_bypass(
            self.shared.wrapped_factory.as_ref(),
            loader,
            request_id,
            options,
            request,
            client,
            traffic_annotation,
        );
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        add_receiver(&self.shared, factory);
    }
}

impl SharedURLLoaderFactory for ProxyBypassURLLoaderFactory {
    /// `Clone()`: a pending factory of the wrapped factory, with the bypass.
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(PendingFactory::new(
            self.shared.wrapped_factory.clone_pending(),
        ))
    }

    fn bypass_redirect_checks(&self) -> bool {
        self.shared.wrapped_factory.bypass_redirect_checks()
    }
}

/// `ProxyBypassURLLoaderFactory::PendingFactory`.
struct PendingFactory {
    wrapped_pending_factory: Box<dyn PendingSharedURLLoaderFactory>,
}

impl PendingFactory {
    /// `PendingFactory(wrapped_pending_factory)`.
    fn new(wrapped_pending_factory: Box<dyn PendingSharedURLLoaderFactory>) -> Self {
        Self {
            wrapped_pending_factory,
        }
    }
}

impl PendingSharedURLLoaderFactory for PendingFactory {
    /// `CreateFactory()`.
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        let pending = self.wrapped_pending_factory;
        Rc::new(ProxyBypassURLLoaderFactory::new(pending.create_factory()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings;
    use chromium_mojom::url::mojom::url::Url;
    use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
    use std::cell::RefCell;

    /// The URLs and load flags of the requests that the fake received.
    type Log = Rc<RefCell<Vec<(String, i32)>>>;

    /// A wrapped factory that records every request it starts. Its clone is
    /// another factory on the same log.
    struct RecordingFactory {
        log: Log,
    }

    impl URLLoaderFactory for RecordingFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.log
                .borrow_mut()
                .push((request.url.url.clone(), request.load_flags));
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
    }

    impl SharedURLLoaderFactory for RecordingFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            Box::new(RecordingPending {
                log: Rc::clone(&self.log),
            })
        }
    }

    struct RecordingPending {
        log: Log,
    }

    impl PendingSharedURLLoaderFactory for RecordingPending {
        fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
            Rc::new(RecordingFactory { log: self.log })
        }
    }

    fn new_log() -> Log {
        Rc::new(RefCell::new(Vec::new()))
    }

    /// Starts a load of `url` with `load_flags` through `factory`.
    fn start_load<F: URLLoaderFactory + ?Sized>(factory: &F, url: &str, load_flags: i32) {
        let queue = TaskQueue::default();
        let (_client, _) = bindings::pipe::<dyn URLLoaderClient>(&queue);
        let (_, loader) = bindings::pipe::<dyn URLLoader>(&queue);
        let request = URLRequest {
            url: Url {
                url: url.to_string(),
            },
            load_flags,
            ..Default::default()
        };
        let (client, _) = bindings::pipe::<dyn URLLoaderClient>(&queue);
        factory.create_loader_and_start(
            loader,
            0,
            0,
            request,
            client,
            MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: 0,
            },
        );
    }

    const BYPASS_FLAGS: i32 = LOAD_BYPASS_PROXY | LOAD_DISABLE_CERT_NETWORK_FETCHES;

    #[test]
    fn injects_load_flags() {
        let log = new_log();
        let bypass = ProxyBypassURLLoaderFactory::new(Rc::new(RecordingFactory {
            log: Rc::clone(&log),
        }));

        // A direct request keeps its flags and gets the bypass flags.
        start_load(
            &bypass,
            "https://oauth2.googleapis.com/token",
            LOAD_DISABLE_CACHE,
        );
        let (url, flags) = log.borrow().last().cloned().expect("a request was started");
        assert_eq!(url, "https://oauth2.googleapis.com/token");
        assert_eq!(
            flags & (LOAD_DISABLE_CACHE | BYPASS_FLAGS),
            LOAD_DISABLE_CACHE | BYPASS_FLAGS
        );
    }

    #[test]
    fn clone_pending_injects_load_flags() {
        let log = new_log();
        let bypass = ProxyBypassURLLoaderFactory::new(Rc::new(RecordingFactory {
            log: Rc::clone(&log),
        }));
        let cloned = <dyn SharedURLLoaderFactory>::create(bypass.clone_pending());

        start_load(
            &*cloned,
            "https://oauth2.googleapis.com/oauth2/v2/IssueToken",
            0,
        );
        let (_, flags) = log.borrow().last().cloned().expect("a request was started");
        assert_eq!(flags & BYPASS_FLAGS, BYPASS_FLAGS);
    }

    #[test]
    fn mojo_clone_injects_load_flags_and_keeps_the_wrapped_factory() {
        let log = new_log();
        let wrapped: Rc<dyn SharedURLLoaderFactory> = Rc::new(RecordingFactory {
            log: Rc::clone(&log),
        });
        let bypass = ProxyBypassURLLoaderFactory::new(Rc::clone(&wrapped));

        // `Clone(PendingReceiver)`: the pipe is bound to a target of the factory.
        let queue = TaskQueue::default();
        let (remote_pending, receiver) = bindings::pipe::<dyn URLLoaderFactory>(&queue);
        bypass.clone(receiver);
        assert_eq!(bypass.shared.receivers.len(), 1);
        let remote = remote_pending.bind();

        // The factory and the wrapped factory go away, but the target of the
        // pipe keeps the wrapped factory: the test of the C++ checks
        // `!HasOneRef()` here.
        drop(bypass);
        drop(wrapped);
        assert!(Rc::strong_count(&log) >= 2);

        // A call through the pipe injects the bypass flags.
        remote.call(move |factory| {
            start_load(factory, "https://oauth2.googleapis.com/oauth2/v4/token", 0)
        });
        queue.run_until_idle();
        let (url, flags) = log.borrow().last().cloned().expect("a request was started");
        assert_eq!(url, "https://oauth2.googleapis.com/oauth2/v4/token");
        assert_eq!(flags & BYPASS_FLAGS, BYPASS_FLAGS);

        // Closing the pipe disconnects its receiver, which releases the wrapped
        // factory.
        drop(remote);
        queue.run_until_idle();
        assert_eq!(Rc::strong_count(&log), 1);
    }

    #[test]
    fn bypass_redirect_checks_come_from_the_wrapped_factory() {
        let bypass = ProxyBypassURLLoaderFactory::new(Rc::new(RecordingFactory { log: new_log() }));
        assert!(!bypass.bypass_redirect_checks());
    }
}
