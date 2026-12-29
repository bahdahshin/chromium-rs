// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/wrapper_shared_url_loader_factory.h` and `.cc`.
//!
//! A shared factory that forwards every call to a remote. The C++ template
//! `WrapperSharedURLLoaderFactoryBase<RemoteTemplateType>` is ported only for
//! `mojo::Remote`, which is the one instantiation of the C++ alias
//! `WrapperSharedURLLoaderFactory`. The C++ `mojo::Remote` that is null is an
//! `Option` here: a remote that is bound but whose receiver is closed still
//! exists, and a call on it does nothing.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};

/// `network::WrapperPendingSharedURLLoaderFactory`.
pub struct WrapperPendingSharedURLLoaderFactory {
    queue: TaskQueue,
    /// `None` is the empty pending remote of the default constructor.
    factory_remote: Option<PendingRemote<dyn URLLoaderFactory>>,
}

impl WrapperPendingSharedURLLoaderFactory {
    /// The default constructor: an empty pending remote.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            factory_remote: None,
        }
    }

    /// The constructor that takes a pending remote.
    pub fn from_remote(
        queue: TaskQueue,
        factory_remote: PendingRemote<dyn URLLoaderFactory>,
    ) -> Self {
        Self {
            queue,
            factory_remote: Some(factory_remote),
        }
    }
}

impl PendingSharedURLLoaderFactory for WrapperPendingSharedURLLoaderFactory {
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        Rc::new(WrapperSharedURLLoaderFactory {
            queue: self.queue,
            factory_remote: self.factory_remote.map(PendingRemote::bind),
        })
    }
}

/// `network::WrapperSharedURLLoaderFactory`, the `mojo::Remote` instantiation.
pub struct WrapperSharedURLLoaderFactory {
    /// Used to make the pipes of `clone_pending`.
    queue: TaskQueue,
    /// `None` is the null `mojo::Remote`. Calls on it do nothing.
    factory_remote: Option<Remote<dyn URLLoaderFactory>>,
}

impl WrapperSharedURLLoaderFactory {
    /// The constructor that takes a `mojo::Remote`.
    pub fn new(queue: TaskQueue, factory_remote: Remote<dyn URLLoaderFactory>) -> Self {
        Self {
            queue,
            factory_remote: Some(factory_remote),
        }
    }

    /// The constructor that takes a pending remote, which it binds.
    pub fn from_pending(
        queue: TaskQueue,
        pending_factory_remote: PendingRemote<dyn URLLoaderFactory>,
    ) -> Self {
        Self {
            queue,
            factory_remote: Some(pending_factory_remote.bind()),
        }
    }
}

impl URLLoaderFactory for WrapperSharedURLLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        // Without a remote, the arguments are dropped, and the pipes close.
        if let Some(factory_remote) = &self.factory_remote {
            factory_remote.call(move |factory| {
                factory.create_loader_and_start(
                    loader,
                    request_id,
                    options,
                    request,
                    client,
                    traffic_annotation,
                )
            });
        }
    }

    fn clone(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        if let Some(factory_remote) = &self.factory_remote {
            factory_remote.call(move |factory| URLLoaderFactory::clone(factory, receiver));
        }
    }
}

impl SharedURLLoaderFactory for WrapperSharedURLLoaderFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        let pending_factory_remote = self.factory_remote.as_ref().map(|factory_remote| {
            let (pending, receiver) = pipe::<dyn URLLoaderFactory>(&self.queue);
            factory_remote.call(move |factory| URLLoaderFactory::clone(factory, receiver));
            pending
        });
        Box::new(match pending_factory_remote {
            Some(pending) => {
                WrapperPendingSharedURLLoaderFactory::from_remote(self.queue.clone(), pending)
            }
            None => WrapperPendingSharedURLLoaderFactory::new(self.queue.clone()),
        })
    }
}
