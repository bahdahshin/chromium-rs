// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/weak_wrapper_shared_url_loader_factory.h` and
//! `.cc`.
//!
//! A shared factory that calls a `URLLoaderFactory` it does not own. The C++
//! raw pointer is a `Weak` here. Once the factory is dropped, or `detach` is
//! called, every call does nothing, as the C++ null pointer does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};

use crate::wrapper_shared_url_loader_factory::WrapperPendingSharedURLLoaderFactory;

/// `make_factory_ptr_`: returns the factory, or `None` for a null factory.
pub type MakeFactoryPtr = Box<dyn FnOnce() -> Option<Weak<dyn URLLoaderFactory>>>;

/// `network::WeakWrapperSharedURLLoaderFactory`.
pub struct WeakWrapperSharedURLLoaderFactory {
    queue: TaskQueue,
    /// Taken by the first use. Moving a C++ `OnceCallback` also leaves it empty.
    make_factory_ptr: RefCell<Option<MakeFactoryPtr>>,
    /// Not owned.
    factory_ptr: RefCell<Option<Weak<dyn URLLoaderFactory>>>,
}

impl WeakWrapperSharedURLLoaderFactory {
    /// The constructor that takes the factory. The factory must be kept alive
    /// by its owner, or every call does nothing.
    pub fn new(queue: TaskQueue, factory_ptr: Weak<dyn URLLoaderFactory>) -> Rc<Self> {
        Rc::new(Self {
            queue,
            make_factory_ptr: RefCell::new(None),
            factory_ptr: RefCell::new(Some(factory_ptr)),
        })
    }

    /// The lazy constructor. `make_factory_ptr` runs at the first use of the
    /// factory.
    pub fn lazy(queue: TaskQueue, make_factory_ptr: MakeFactoryPtr) -> Rc<Self> {
        Rc::new(Self {
            queue,
            make_factory_ptr: RefCell::new(Some(make_factory_ptr)),
            factory_ptr: RefCell::new(None),
        })
    }

    /// `Detach()`: forgets the factory. Later calls do nothing.
    pub fn detach(&self) {
        *self.factory_ptr.borrow_mut() = None;
        self.make_factory_ptr.borrow_mut().take();
    }

    /// `factory()`: the factory, or `None` if it is null or gone.
    fn factory(&self) -> Option<Rc<dyn URLLoaderFactory>> {
        // The borrow ends before `make` runs, since it can use this object.
        let make = self.make_factory_ptr.borrow_mut().take();
        if let Some(make) = make {
            debug_assert!(self.factory_ptr.borrow().is_none());
            let factory_ptr = make();
            *self.factory_ptr.borrow_mut() = factory_ptr;
        }
        self.factory_ptr.borrow().as_ref().and_then(Weak::upgrade)
    }
}

impl URLLoaderFactory for WeakWrapperSharedURLLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        if let Some(factory) = self.factory() {
            factory.create_loader_and_start(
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
        if let Some(factory) = self.factory() {
            URLLoaderFactory::clone(factory.as_ref(), receiver);
        }
    }
}

impl SharedURLLoaderFactory for WeakWrapperSharedURLLoaderFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        let pending_factory_remote = self.factory().map(|factory| {
            let (pending, receiver) = pipe::<dyn URLLoaderFactory>(&self.queue);
            URLLoaderFactory::clone(factory.as_ref(), receiver);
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
