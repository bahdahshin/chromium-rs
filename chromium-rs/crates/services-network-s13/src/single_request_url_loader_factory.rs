// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/single_request_url_loader_factory.h` and `.cc`.
//!
//! A factory that hands each request to one handler, which runs once. The C++
//! `scoped_refptr<HandlerState>` is an `Rc`. The handler runs on the task queue
//! that the factory was created with. Every caller is on that queue's thread,
//! since the state is not `Send`, so the C++ repost to the handler sequence
//! never happens here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};

/// `SingleRequestURLLoaderFactory::RequestHandler`. The request is given by
/// reference, as the `const ResourceRequest&` of C++.
pub type RequestHandler = Box<
    dyn FnOnce(&URLRequest, PendingReceiver<dyn URLLoader>, PendingRemote<dyn URLLoaderClient>),
>;

/// `SingleRequestURLLoaderFactory::FullRequestHandler`: all the arguments of
/// `CreateLoaderAndStart()`.
pub type FullRequestHandler = Box<
    dyn FnOnce(
        PendingReceiver<dyn URLLoader>,
        i32,
        u32,
        &URLRequest,
        PendingRemote<dyn URLLoaderClient>,
        &MutableNetworkTrafficAnnotationTag,
    ),
>;

/// `SingleRequestURLLoaderFactory::HandlerState`.
struct HandlerState {
    /// Taken by the one run. Moving a C++ `OnceCallback` also leaves it empty.
    handler: RefCell<Option<FullRequestHandler>>,
    handler_task_queue: TaskQueue,
}

impl HandlerState {
    fn new(handler_task_queue: TaskQueue, handler: FullRequestHandler) -> Self {
        Self {
            handler: RefCell::new(Some(handler)),
            handler_task_queue,
        }
    }

    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: &URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: &MutableNetworkTrafficAnnotationTag,
    ) {
        // The borrow ends before the handler runs, since the handler can use
        // this factory again.
        let handler = self.handler.borrow_mut().take();
        debug_assert!(handler.is_some(), "the handler runs only once");
        match handler {
            Some(handler) => handler(
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            ),
            // Without a handler the pipes close, as they do when the C++ null
            // callback is dropped with them.
            None => {
                drop(loader);
                drop(client);
            }
        }
    }
}

impl Drop for HandlerState {
    fn drop(&mut self) {
        // The C++ destructor destroys the handler on the handler sequence, so
        // that the handler's objects are not destroyed on this one.
        if let Some(handler) = self.handler.get_mut().take() {
            self.handler_task_queue.post(move || drop(handler));
        }
    }
}

/// `SingleRequestURLLoaderFactory::PendingFactory`.
struct PendingFactory {
    state: Rc<HandlerState>,
}

impl PendingSharedURLLoaderFactory for PendingFactory {
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        SingleRequestURLLoaderFactory::from_state(self.state)
    }
}

/// `network::SingleRequestURLLoaderFactory`.
///
/// The C++ `Clone(receiver)` adds a receiver whose context keeps the factory
/// alive. Here the factory keeps a `Weak` pointer to itself, and each receiver
/// holds an `Rc` of it.
pub struct SingleRequestURLLoaderFactory {
    state: Rc<HandlerState>,
    receivers: ReceiverSet<dyn URLLoaderFactory>,
    this: Weak<Self>,
}

impl SingleRequestURLLoaderFactory {
    /// The constructor that takes a `RequestHandler`. The C++ wraps it in a
    /// full handler that drops the id, options and annotation.
    pub fn new(handler_task_queue: TaskQueue, handler: RequestHandler) -> Rc<Self> {
        Self::new_full(
            handler_task_queue,
            Box::new(
                move |loader, _request_id, _options, request, client, _annotation| {
                    handler(request, loader, client)
                },
            ),
        )
    }

    /// The constructor that takes a `FullRequestHandler`.
    pub fn new_full(handler_task_queue: TaskQueue, full_handler: FullRequestHandler) -> Rc<Self> {
        Self::from_state(Rc::new(HandlerState::new(handler_task_queue, full_handler)))
    }

    fn from_state(state: Rc<HandlerState>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            state,
            receivers: ReceiverSet::default(),
            this: this.clone(),
        })
    }
}

impl URLLoaderFactory for SingleRequestURLLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.state.create_loader_and_start(
            loader,
            request_id,
            options,
            &request,
            client,
            &traffic_annotation,
        );
    }

    fn clone(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        // Pass the factory as the receiver context, so that it stays alive
        // while it has receivers.
        if let Some(this) = self.this.upgrade() {
            self.receivers.add(this, receiver);
        }
    }
}

impl SharedURLLoaderFactory for SingleRequestURLLoaderFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(PendingFactory {
            state: self.state.clone(),
        })
    }
}
