// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/url_loader_factory_bundle.h`
//! and `third_party/blink/common/loader/url_loader_factory_bundle.cc`.
//!
//! The bundle holds one default `URLLoaderFactory` and maps from URL scheme
//! and from isolated-world origin to further factories. Each pending bundle
//! holds mojo `PendingRemote`s; the bound bundle holds mojo `Remote`s.
//!
//! Deviations from the C++:
//! - The local resource loader config is the generic parameter `L`, because
//!   `blink::mojom::LocalResourceLoaderConfig` has no generated code in
//!   `chromium-mojom`. The bundle only stores it and clones it, so any
//!   `Clone` type works. The C++ null pointer is `None`.
//! - Mojo pipes are created on a [`TaskQueue`], which the C++ API gets from
//!   its message loop. The bound bundle keeps the queue, and uses it for the
//!   pipes of `clone` and for the fallback factory.
//! - The C++ `Clone(PendingReceiver)` override is `NOTREACHED()`. The port
//!   panics in [`URLLoaderFactoryBundle::clone_to_receiver`].
//! - The C++ `URLLoaderFactoryBundle` is a `SharedURLLoaderFactory`. Here the
//!   trait `SharedURLLoaderFactory` needs a `URLLoaderFactory` implementation
//!   whose `create_loader_and_start` takes a mojom `URLRequest`, which has no
//!   conversion from `network::ResourceRequest` in this tree. The bundle
//!   therefore has inherent methods instead: [`URLLoaderFactoryBundle::create_loader_and_start`]
//!   takes the scheme and the isolated-world origin that `GetFactory` reads
//!   from the request, and [`PendingURLLoaderFactoryBundle::into_bundle`]
//!   replaces `CreateFactory()`.
//! - The static `s_fallback_factory` is a per-bundle `OnceCell`, because a
//!   mojo `Remote` is not `Sync` and cannot be a C++ static here.
//! - The `DUMP_WILL_BE_NOTREACHED()` of `GetFactory` is not reported, since
//!   this crate has no logging sink. The fallback is still used.

// `Origin` has a lazily set nonce in a `Cell`, which clippy reports as interior
// mutability in a map key. The order of `Origin` comes from its scheme, host,
// port and nonce, and the nonce of the origins used as keys here is not set
// after they are inserted.
#![allow(clippy::mutable_key_type)]

use std::cell::OnceCell;
use std::collections::BTreeMap;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use services_network_s15::not_implemented_url_loader_factory::NotImplementedUrlLoaderFactory;
use url_s3::origin::Origin;

/// `mojo::PendingRemote<network::mojom::URLLoaderFactory>`.
pub type PendingFactory = PendingRemote<dyn URLLoaderFactory>;

/// `mojo::Remote<network::mojom::URLLoaderFactory>`.
pub type FactoryRemote = Remote<dyn URLLoaderFactory>;

/// `PendingURLLoaderFactoryBundle::SchemeMap`: URL scheme to pending factory.
pub type SchemeMap = BTreeMap<String, PendingFactory>;

/// `PendingURLLoaderFactoryBundle::OriginMap`: isolated-world origin to
/// pending factory.
pub type OriginMap = BTreeMap<Origin, PendingFactory>;

/// `PendingURLLoaderFactoryBundle`. The default factory is optional, as a
/// default-constructed `PendingRemote` is in C++.
pub struct PendingURLLoaderFactoryBundle<L = ()> {
    pending_default_factory: Option<PendingFactory>,
    pending_scheme_specific_factories: SchemeMap,
    pending_isolated_world_factories: OriginMap,
    local_resource_loader_config: Option<L>,
    bypass_redirect_checks: bool,
}

impl<L> Default for PendingURLLoaderFactoryBundle<L> {
    /// `PendingURLLoaderFactoryBundle()`.
    fn default() -> Self {
        Self {
            pending_default_factory: None,
            pending_scheme_specific_factories: SchemeMap::new(),
            pending_isolated_world_factories: OriginMap::new(),
            local_resource_loader_config: None,
            bypass_redirect_checks: false,
        }
    }
}

impl<L> PendingURLLoaderFactoryBundle<L> {
    /// The constructor with all the arguments.
    pub fn new(
        pending_default_factory: Option<PendingFactory>,
        scheme_specific_pending_factories: SchemeMap,
        isolated_world_pending_factories: OriginMap,
        local_resource_loader_config: Option<L>,
        bypass_redirect_checks: bool,
    ) -> Self {
        Self {
            pending_default_factory,
            pending_scheme_specific_factories: scheme_specific_pending_factories,
            pending_isolated_world_factories: isolated_world_pending_factories,
            local_resource_loader_config,
            bypass_redirect_checks,
        }
    }

    /// `pending_default_factory()`.
    pub fn pending_default_factory(&mut self) -> &mut Option<PendingFactory> {
        &mut self.pending_default_factory
    }

    /// `pending_scheme_specific_factories()`.
    pub fn pending_scheme_specific_factories(&mut self) -> &mut SchemeMap {
        &mut self.pending_scheme_specific_factories
    }

    /// `pending_isolated_world_factories()`.
    pub fn pending_isolated_world_factories(&mut self) -> &mut OriginMap {
        &mut self.pending_isolated_world_factories
    }

    /// `local_resource_loader_config()`.
    pub fn local_resource_loader_config(&mut self) -> &mut Option<L> {
        &mut self.local_resource_loader_config
    }

    /// `set_local_resource_loader_config()`.
    pub fn set_local_resource_loader_config(&mut self, config: Option<L>) {
        self.local_resource_loader_config = config;
    }

    /// `bypass_redirect_checks()`.
    pub fn bypass_redirect_checks(&self) -> bool {
        self.bypass_redirect_checks
    }

    /// `set_bypass_redirect_checks()`.
    pub fn set_bypass_redirect_checks(&mut self, bypass_redirect_checks: bool) {
        self.bypass_redirect_checks = bypass_redirect_checks;
    }

    /// `IsTrackedChildPendingURLLoaderFactoryBundle()`: false for the base class.
    pub fn is_tracked_child_pending_url_loader_factory_bundle(&self) -> bool {
        false
    }

    /// `PendingURLLoaderFactoryBundle::CreateFactory()`: moves every factory
    /// into a bundle that can be bound on `queue`. The local resource loader
    /// config is not moved, as in C++.
    pub fn into_bundle(mut self, queue: TaskQueue) -> URLLoaderFactoryBundle<L> {
        // C++ `CreateFactory()` does not move `local_resource_loader_config_`
        // into the new pending bundle, so the bound bundle has none.
        self.local_resource_loader_config = None;
        let mut bundle = URLLoaderFactoryBundle::<L>::new(queue);
        bundle.update(&mut self);
        bundle
    }
}

/// `URLLoaderFactoryBundle`: the bound bundle.
pub struct URLLoaderFactoryBundle<L = ()> {
    queue: TaskQueue,
    /// The default factory, `None` when it is not bound.
    default_factory: Option<FactoryRemote>,
    scheme_specific_factories: BTreeMap<String, FactoryRemote>,
    isolated_world_factories: BTreeMap<Origin, FactoryRemote>,
    /// The fallback used when there is no default factory. It is created the
    /// first time it is needed.
    fallback_factory: OnceCell<FactoryRemote>,
    local_resource_loader_config: Option<L>,
    bypass_redirect_checks: bool,
}

impl<L> URLLoaderFactoryBundle<L> {
    /// `URLLoaderFactoryBundle()`: an empty bundle whose pipes use `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            default_factory: None,
            scheme_specific_factories: BTreeMap::new(),
            isolated_world_factories: BTreeMap::new(),
            fallback_factory: OnceCell::new(),
            local_resource_loader_config: None,
            bypass_redirect_checks: false,
        }
    }

    /// `URLLoaderFactoryBundle(std::unique_ptr<PendingURLLoaderFactoryBundle>)`.
    pub fn from_pending(queue: TaskQueue, mut pending: PendingURLLoaderFactoryBundle<L>) -> Self {
        let mut bundle = Self::new(queue);
        bundle.update(&mut pending);
        bundle
    }

    /// `HasBoundDefaultFactory()`.
    pub fn has_bound_default_factory(&self) -> bool {
        self.default_factory.is_some()
    }

    /// `BypassRedirectChecks()`.
    pub fn bypass_redirect_checks(&self) -> bool {
        self.bypass_redirect_checks
    }

    /// `local_resource_loader_config()` of the bound bundle.
    pub fn local_resource_loader_config(&self) -> Option<&L> {
        self.local_resource_loader_config.as_ref()
    }

    /// `Update()`: replaces the factories that `pending` has, and keeps the
    /// others. The pending factories are taken out of `pending`.
    pub fn update(&mut self, pending: &mut PendingURLLoaderFactoryBundle<L>) {
        if let Some(pending_default) = pending.pending_default_factory.take() {
            // C++ `default_factory_.reset()` then `Bind()`.
            self.default_factory = Some(pending_default.bind());
        }
        bind_pending_map_to_remote_map(
            &mut self.scheme_specific_factories,
            std::mem::take(&mut pending.pending_scheme_specific_factories),
        );
        bind_pending_map_to_remote_map(
            &mut self.isolated_world_factories,
            std::mem::take(&mut pending.pending_isolated_world_factories),
        );
        self.bypass_redirect_checks = pending.bypass_redirect_checks;
        self.local_resource_loader_config = pending.local_resource_loader_config.take();
    }

    /// `GetFactory()`: the factory for a request with `scheme` and the
    /// isolated-world origin of the request, if it has one.
    fn get_factory(&self, scheme: &str, isolated_world_origin: Option<&Origin>) -> &FactoryRemote {
        if let Some(factory) = self.scheme_specific_factories.get(scheme) {
            return factory;
        }
        if let Some(origin) = isolated_world_origin {
            if let Some(factory) = self.isolated_world_factories.get(origin) {
                return factory;
            }
        }
        if let Some(factory) = &self.default_factory {
            return factory;
        }
        // A subresource load in a speculative frame reaches this point. The
        // fallback fails every load with ERR_NOT_IMPLEMENTED.
        self.fallback_factory.get_or_init(|| {
            NotImplementedUrlLoaderFactory::create(
                &self.queue,
                "third_party/blink/common/loader/url_loader_factory_bundle.cc",
            )
            .bind()
        })
    }

    /// `CreateLoaderAndStart()`. The scheme is the scheme of `request.url`,
    /// and `isolated_world_origin` is `request.isolated_world_origin`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        isolated_world_origin: Option<&Origin>,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let scheme = request
            .url
            .url
            .split_once(':')
            .map_or("", |(scheme, _)| scheme)
            .to_ascii_lowercase();
        let factory = self.get_factory(&scheme, isolated_world_origin);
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
    }

    /// `Clone(PendingReceiver<URLLoaderFactory>)`: `NOTREACHED()` in C++. The
    /// port panics, as `NOTREACHED()` ends the process, and the receiver is
    /// dropped by the unwinding.
    pub fn clone_to_receiver(&self, _receiver: PendingReceiver<dyn URLLoaderFactory>) {
        panic!("NOTREACHED: URLLoaderFactoryBundle::Clone(PendingReceiver)");
    }

    /// `Clone()`: a pending bundle with a clone of every bound factory, made
    /// by `URLLoaderFactory::Clone` on each remote.
    pub fn clone_pending(&self) -> PendingURLLoaderFactoryBundle<L>
    where
        L: Clone,
    {
        let pending_default_factory = self
            .default_factory
            .as_ref()
            .map(|factory| clone_remote(&self.queue, factory));
        PendingURLLoaderFactoryBundle::new(
            pending_default_factory,
            clone_remote_map(&self.queue, &self.scheme_specific_factories),
            clone_remote_map(&self.queue, &self.isolated_world_factories),
            self.local_resource_loader_config.clone(),
            self.bypass_redirect_checks,
        )
    }
}

/// `BindPendingRemoteMapToRemoteMap()`: each key of `input` gets a bound
/// remote, and an old remote of that key is dropped first.
fn bind_pending_map_to_remote_map<K: Ord>(
    target: &mut BTreeMap<K, FactoryRemote>,
    input: BTreeMap<K, PendingFactory>,
) {
    for (key, pending) in input {
        target.insert(key, pending.bind());
    }
}

/// `CloneRemoteMapToPendingRemoteMap()`: one pending clone per remote.
fn clone_remote_map<K: Ord + Clone>(
    queue: &TaskQueue,
    input: &BTreeMap<K, FactoryRemote>,
) -> BTreeMap<K, PendingFactory> {
    input
        .iter()
        .map(|(key, factory)| (key.clone(), clone_remote(queue, factory)))
        .collect()
}

/// `factory->Clone(pending_factory.InitWithNewPipeAndPassReceiver())`.
fn clone_remote(queue: &TaskQueue, factory: &FactoryRemote) -> PendingFactory {
    let (pending, receiver) = pipe::<dyn URLLoaderFactory>(queue);
    factory.call(move |factory| URLLoaderFactory::clone(factory, receiver));
    pending
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_factory_does_not_move_the_resource_loader_config() {
        // C++ `CreateFactory()` moves the factories and `bypass_redirect_checks`,
        // but not the local resource loader config, so the bound bundle has none.
        let mut pending = PendingURLLoaderFactoryBundle::<u32>::default();
        pending.set_local_resource_loader_config(Some(7));
        pending.set_bypass_redirect_checks(true);
        let bundle = pending.into_bundle(TaskQueue::default());
        assert_eq!(bundle.local_resource_loader_config(), None);
        assert!(bundle.bypass_redirect_checks());
    }

    #[test]
    fn update_moves_the_resource_loader_config() {
        let mut pending = PendingURLLoaderFactoryBundle::<u32>::default();
        pending.set_local_resource_loader_config(Some(7));
        let bundle = URLLoaderFactoryBundle::from_pending(TaskQueue::default(), pending);
        assert_eq!(bundle.local_resource_loader_config(), Some(&7));
        assert!(!bundle.has_bound_default_factory());
    }
}
