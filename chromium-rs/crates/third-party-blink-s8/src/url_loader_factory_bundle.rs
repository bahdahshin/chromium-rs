// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/loader/url_loader_factory_bundle.cc`.
//!
//! The classes `PendingURLLoaderFactoryBundle` and `URLLoaderFactoryBundle`
//! are ported in `third-party-blink-s3`, with their methods. This module gives
//! each function of the `.cc` file under its Rust name. Each one is a call to
//! that port, except `BindPendingRemoteMapToRemoteMap`, which is written here
//! from the `.cc` file. `GetFactory` is not here: the factory maps of the bound
//! bundle are private in `third-party-blink-s3`, so no factory of a request can
//! be returned. See `lib.rs`.

// The origin keys hold a nonce cache, which does not change their ordering or
// equality. The same maps are used in `third-party-blink-s3`.
#![allow(clippy::mutable_key_type)]

use std::collections::BTreeMap;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
pub use third_party_blink_s3::url_loader_factory_bundle::{
    FactoryRemote, OriginMap, PendingFactory, PendingURLLoaderFactoryBundle, SchemeMap,
    URLLoaderFactoryBundle,
};
use url_s3::origin::Origin;

/// `PendingURLLoaderFactoryBundle::PendingURLLoaderFactoryBundle(...)` with the
/// five arguments of the C++ constructor. The constructor without arguments is
/// `PendingURLLoaderFactoryBundle::default()`.
pub fn pending_bundle_new<L>(
    pending_default_factory: Option<PendingFactory>,
    pending_scheme_specific_factories: SchemeMap,
    pending_isolated_world_factories: OriginMap,
    local_resource_loader_config: Option<L>,
    bypass_redirect_checks: bool,
) -> PendingURLLoaderFactoryBundle<L> {
    PendingURLLoaderFactoryBundle::new(
        pending_default_factory,
        pending_scheme_specific_factories,
        pending_isolated_world_factories,
        local_resource_loader_config,
        bypass_redirect_checks,
    )
}

/// `PendingURLLoaderFactoryBundle::IsTrackedChildPendingURLLoaderFactoryBundle()`:
/// false for this class.
pub fn is_tracked_child_pending_url_loader_factory_bundle<L>(
    bundle: &PendingURLLoaderFactoryBundle<L>,
) -> bool {
    bundle.is_tracked_child_pending_url_loader_factory_bundle()
}

/// `PendingURLLoaderFactoryBundle::CreateFactory()`: moves the pending factories
/// into a bound bundle whose pipes use `queue`. The local resource loader
/// config stays with the pending bundle, as in C++.
pub fn create_factory<L>(
    bundle: PendingURLLoaderFactoryBundle<L>,
    queue: TaskQueue,
) -> URLLoaderFactoryBundle<L> {
    bundle.into_bundle(queue)
}

/// `URLLoaderFactoryBundle::URLLoaderFactoryBundle()`: an empty bound bundle
/// whose pipes use `queue`.
pub fn url_loader_factory_bundle_new<L>(queue: TaskQueue) -> URLLoaderFactoryBundle<L> {
    URLLoaderFactoryBundle::new(queue)
}

/// `URLLoaderFactoryBundle::URLLoaderFactoryBundle(std::unique_ptr<PendingURLLoaderFactoryBundle>)`:
/// a bound bundle that takes the factories of `pending` with `Update`.
pub fn url_loader_factory_bundle_from_pending<L>(
    queue: TaskQueue,
    pending: PendingURLLoaderFactoryBundle<L>,
) -> URLLoaderFactoryBundle<L> {
    URLLoaderFactoryBundle::from_pending(queue, pending)
}

/// `BindPendingRemoteMapToRemoteMap()`: for each key of `input`, the remote of
/// that key in `target` is released, and then bound to the pending remote. The
/// C++ `if (pending_factory)` test is not needed: a `PendingRemote` of this
/// port is always bound, so the key always gets a remote.
pub fn bind_pending_remote_map_to_remote_map<K: Ord>(
    target: &mut BTreeMap<K, FactoryRemote>,
    input: BTreeMap<K, PendingFactory>,
) {
    for (key, pending) in input {
        // `insert` drops the old remote of the key, which is the C++ `reset()`.
        target.insert(key, pending.bind());
    }
}

/// `URLLoaderFactoryBundle::CreateLoaderAndStart()`: the factory of the request
/// is chosen by `request.url` and `isolated_world_origin`, as in C++ `GetFactory`.
#[allow(clippy::too_many_arguments)]
pub fn url_loader_factory_bundle_create_loader_and_start<L>(
    bundle: &URLLoaderFactoryBundle<L>,
    loader: PendingReceiver<dyn URLLoader>,
    request_id: i32,
    options: u32,
    request: URLRequest,
    isolated_world_origin: Option<&Origin>,
    client: PendingRemote<dyn URLLoaderClient>,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
) {
    bundle.create_loader_and_start(
        loader,
        request_id,
        options,
        request,
        isolated_world_origin,
        client,
        traffic_annotation,
    );
}

/// `URLLoaderFactoryBundle::Clone(PendingReceiver<URLLoaderFactory>)`. In C++
/// this is `NOTREACHED()`, and the port panics the same way.
pub fn url_loader_factory_bundle_clone_to_receiver<L>(
    bundle: &URLLoaderFactoryBundle<L>,
    receiver: PendingReceiver<dyn URLLoaderFactory>,
) {
    bundle.clone_to_receiver(receiver);
}

/// `URLLoaderFactoryBundle::Clone()`: a pending bundle with a clone of every
/// bound factory, and a copy of the other fields.
pub fn url_loader_factory_bundle_clone_pending<L: Clone>(
    bundle: &URLLoaderFactoryBundle<L>,
) -> PendingURLLoaderFactoryBundle<L> {
    bundle.clone_pending()
}

/// `URLLoaderFactoryBundle::BypassRedirectChecks()`.
pub fn url_loader_factory_bundle_bypass_redirect_checks<L>(
    bundle: &URLLoaderFactoryBundle<L>,
) -> bool {
    bundle.bypass_redirect_checks()
}

/// `URLLoaderFactoryBundle::Update()`: takes the factories of `pending`, and
/// keeps the bound factories that `pending` does not have.
pub fn url_loader_factory_bundle_update<L>(
    bundle: &mut URLLoaderFactoryBundle<L>,
    mut pending: PendingURLLoaderFactoryBundle<L>,
) {
    bundle.update(&mut pending);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{pipe, Receiver};
    use chromium_mojom::url::mojom::url::Url;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A factory that records the request ids of its loads.
    #[derive(Default)]
    struct RecordingFactory {
        request_ids: RefCell<Vec<i32>>,
    }

    impl URLLoaderFactory for RecordingFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.request_ids.borrow_mut().push(request_id);
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
    }

    /// A pipe whose receiver is bound to `factory`. The receiver is returned
    /// too, so that the pipe stays connected while the test runs.
    fn bound_pipe(
        queue: &TaskQueue,
        factory: &Rc<RecordingFactory>,
    ) -> (PendingFactory, Receiver<dyn URLLoaderFactory>) {
        let (pending, receiver) = pipe::<dyn URLLoaderFactory>(queue);
        let target: Rc<dyn URLLoaderFactory> = factory.clone();
        (pending, receiver.bind(target))
    }

    fn request_for(url: &str) -> URLRequest {
        URLRequest {
            url: Url {
                url: url.to_string(),
            },
            ..Default::default()
        }
    }

    #[test]
    fn pending_bundle_new_keeps_its_arguments() {
        let mut bundle =
            pending_bundle_new::<u32>(None, SchemeMap::new(), OriginMap::new(), Some(7), true);
        assert!(bundle.bypass_redirect_checks());
        assert!(!is_tracked_child_pending_url_loader_factory_bundle(&bundle));
        assert_eq!(bundle.local_resource_loader_config(), &mut Some(7));
        assert!(bundle.pending_default_factory().is_none());
    }

    #[test]
    fn create_factory_binds_the_default_and_keeps_the_config_pending() {
        let queue = TaskQueue::default();
        let factory = Rc::new(RecordingFactory::default());
        let (pending_default, _receiver) = bound_pipe(&queue, &factory);
        let pending = pending_bundle_new::<u32>(
            Some(pending_default),
            SchemeMap::new(),
            OriginMap::new(),
            Some(7),
            true,
        );
        let bundle = create_factory(pending, queue);
        assert!(bundle.has_bound_default_factory());
        assert!(url_loader_factory_bundle_bypass_redirect_checks(&bundle));
        assert_eq!(bundle.local_resource_loader_config(), None);
    }

    #[test]
    fn from_pending_takes_the_config_of_the_pending_bundle() {
        let queue = TaskQueue::default();
        let pending =
            pending_bundle_new::<u32>(None, SchemeMap::new(), OriginMap::new(), Some(7), false);
        let bundle = url_loader_factory_bundle_from_pending(queue, pending);
        assert_eq!(bundle.local_resource_loader_config(), Some(&7));
        assert!(!bundle.has_bound_default_factory());
    }

    #[test]
    fn new_bundle_is_empty() {
        let bundle = url_loader_factory_bundle_new::<u32>(TaskQueue::default());
        assert!(!bundle.has_bound_default_factory());
        assert!(!url_loader_factory_bundle_bypass_redirect_checks(&bundle));
        assert_eq!(bundle.local_resource_loader_config(), None);
    }

    #[test]
    fn update_keeps_the_bound_default_when_the_pending_bundle_has_none() {
        let queue = TaskQueue::default();
        let factory = Rc::new(RecordingFactory::default());
        let (pending_default, _receiver) = bound_pipe(&queue, &factory);
        let mut bundle = url_loader_factory_bundle_new::<u32>(queue);
        url_loader_factory_bundle_update(
            &mut bundle,
            pending_bundle_new::<u32>(
                Some(pending_default),
                SchemeMap::new(),
                OriginMap::new(),
                None,
                false,
            ),
        );
        assert!(bundle.has_bound_default_factory());
        url_loader_factory_bundle_update(
            &mut bundle,
            pending_bundle_new::<u32>(None, SchemeMap::new(), OriginMap::new(), Some(3), true),
        );
        assert!(bundle.has_bound_default_factory());
        assert!(url_loader_factory_bundle_bypass_redirect_checks(&bundle));
        assert_eq!(bundle.local_resource_loader_config(), Some(&3));
    }

    #[test]
    fn bind_map_binds_each_key() {
        let queue = TaskQueue::default();
        let factory = Rc::new(RecordingFactory::default());
        let (pending, _receiver) = bound_pipe(&queue, &factory);
        let mut input = SchemeMap::new();
        input.insert("custom".to_string(), pending);
        let mut target = BTreeMap::<String, FactoryRemote>::new();
        bind_pending_remote_map_to_remote_map(&mut target, input);
        assert_eq!(target.len(), 1);
        assert!(target["custom"].is_connected());
    }

    #[test]
    fn clone_pending_keeps_the_config_and_clones_the_default() {
        let queue = TaskQueue::default();
        let factory = Rc::new(RecordingFactory::default());
        let (pending_default, _receiver) = bound_pipe(&queue, &factory);
        // `from_pending` keeps the config, where `create_factory` does not.
        let bundle = url_loader_factory_bundle_from_pending(
            queue,
            pending_bundle_new::<u32>(
                Some(pending_default),
                SchemeMap::new(),
                OriginMap::new(),
                Some(5),
                true,
            ),
        );
        let mut cloned = url_loader_factory_bundle_clone_pending(&bundle);
        assert!(cloned.pending_default_factory().is_some());
        assert!(cloned.bypass_redirect_checks());
        assert_eq!(cloned.local_resource_loader_config(), &mut Some(5));
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn clone_to_receiver_is_not_reached() {
        let queue = TaskQueue::default();
        let bundle = url_loader_factory_bundle_new::<u32>(queue.clone());
        let (_pending, receiver) = pipe::<dyn URLLoaderFactory>(&queue);
        url_loader_factory_bundle_clone_to_receiver(&bundle, receiver);
    }

    #[test]
    fn create_loader_and_start_uses_the_scheme_factory_then_the_default() {
        let queue = TaskQueue::default();
        let default_factory = Rc::new(RecordingFactory::default());
        let custom_factory = Rc::new(RecordingFactory::default());
        let (pending_default, _default_receiver) = bound_pipe(&queue, &default_factory);
        let (pending_custom, _custom_receiver) = bound_pipe(&queue, &custom_factory);
        let mut schemes = SchemeMap::new();
        schemes.insert("custom".to_string(), pending_custom);
        let mut bundle = url_loader_factory_bundle_new::<u32>(queue.clone());
        url_loader_factory_bundle_update(
            &mut bundle,
            pending_bundle_new::<u32>(
                Some(pending_default),
                schemes,
                OriginMap::new(),
                None,
                false,
            ),
        );

        let start = |bundle: &URLLoaderFactoryBundle<u32>, url: &str, request_id: i32| {
            let (_loader_remote, loader) = pipe::<dyn URLLoader>(&queue);
            let (client, _client_receiver) = pipe::<dyn URLLoaderClient>(&queue);
            url_loader_factory_bundle_create_loader_and_start(
                bundle,
                loader,
                request_id,
                0,
                request_for(url),
                None,
                client,
                MutableNetworkTrafficAnnotationTag::default(),
            );
        };
        start(&bundle, "custom:page", 1);
        start(&bundle, "https://example.test/", 2);
        queue.run_until_idle();
        assert_eq!(*custom_factory.request_ids.borrow(), vec![1]);
        assert_eq!(*default_factory.request_ids.borrow(), vec![2]);
    }
}
