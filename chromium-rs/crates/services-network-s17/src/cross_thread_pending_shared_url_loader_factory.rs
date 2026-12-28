// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_thread_pending_shared_url_loader_factory.{h,cc}`.
//!
//! The C++ pending factory can be moved to another thread, where it makes a
//! factory whose calls are posted back to the thread of the base factory. The
//! posting branch cannot be ported here. The factories hold `Rc` values, which
//! are not `Send`, so a factory never leaves the thread that made it. Each
//! forwarding function below is the C++ branch for a caller that already runs
//! on the base factory's sequence, and that is the only branch this crate can
//! reach. The rows of the posting branches are `missing` in `PORTED.tsv`.
//!
//! Differences from the C++:
//! - `task_runner` is the [`TaskQueue`] of the thread that made the pending
//!   factory. It is given to [`CrossThreadPendingSharedURLLoaderFactory::new`].
//! - The C++ `State` is shared by reference count and deleted on its own
//!   thread. Here it is an `Rc` that is dropped on the one thread.
//! - `CloneTraits`-style empty pending remotes are `None`, as in
//!   `services::network::WrapperPendingSharedURLLoaderFactory`.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};

/// `CrossThreadPendingSharedURLLoaderFactory::State`: the base factory, and the
/// queue of the thread it lives on. It is shared by all the factories and
/// pending factories of one chain of `Clone()` calls.
pub struct State {
    base_factory: Rc<dyn SharedURLLoaderFactory>,
    task_runner: TaskQueue,
}

impl State {
    /// `State::State`: the queue is the one of the current thread.
    pub fn new(base_factory: Rc<dyn SharedURLLoaderFactory>, task_runner: TaskQueue) -> Self {
        Self {
            base_factory,
            task_runner,
        }
    }

    /// `task_runner()`: the queue that the base factory lives on.
    pub fn task_runner(&self) -> &TaskQueue {
        &self.task_runner
    }

    /// `base_factory()`: the wrapped factory.
    pub fn base_factory(&self) -> &Rc<dyn SharedURLLoaderFactory> {
        &self.base_factory
    }

    /// `State::CreateLoaderAndStart`: forwards to the base factory. Runs on its sequence.
    pub fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.base_factory.create_loader_and_start(
            loader,
            request_id,
            options,
            request,
            client,
            traffic_annotation,
        );
    }

    /// `State::Clone`: forwards to the base factory. Runs on its sequence.
    pub fn clone_receiver(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        URLLoaderFactory::clone(self.base_factory.as_ref(), receiver);
    }
}

/// `CrossThreadPendingSharedURLLoaderFactory`: a pending factory that makes
/// factories for the base factory.
pub struct CrossThreadPendingSharedURLLoaderFactory {
    state: Rc<State>,
}

impl CrossThreadPendingSharedURLLoaderFactory {
    /// Makes the pending factory. It must be made on the thread of `base_factory`,
    /// and `task_runner` is the queue of that thread.
    pub fn new(base_factory: Rc<dyn SharedURLLoaderFactory>, task_runner: TaskQueue) -> Self {
        Self {
            state: Rc::new(State::new(base_factory, task_runner)),
        }
    }

    /// The constructor for `Clone()`: shares the state of another pending factory.
    fn from_state(state: Rc<State>) -> Self {
        Self { state }
    }

    /// `state()`: the state that this pending factory shares.
    pub fn state(&self) -> &Rc<State> {
        &self.state
    }
}

impl PendingSharedURLLoaderFactory for CrossThreadPendingSharedURLLoaderFactory {
    /// `CreateFactory`: the factory uses the same state.
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        Rc::new(CrossThreadSharedURLLoaderFactory { state: self.state })
    }
}

/// `CrossThreadSharedURLLoaderFactory`: the factory made by
/// [`CrossThreadPendingSharedURLLoaderFactory::create_factory`].
pub struct CrossThreadSharedURLLoaderFactory {
    state: Rc<State>,
}

impl CrossThreadSharedURLLoaderFactory {
    /// The constructor: shares `state`.
    pub fn new(state: Rc<State>) -> Self {
        Self { state }
    }
}

impl URLLoaderFactory for CrossThreadSharedURLLoaderFactory {
    /// `CreateLoaderAndStart`, for a caller on the base factory's sequence. The
    /// posting branch for other callers is not ported. See the module docs.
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
            request,
            client,
            traffic_annotation,
        );
    }

    /// `Clone(receiver)`, for a caller on the base factory's sequence. The
    /// posting branch for other callers is not ported. See the module docs.
    fn clone(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        self.state.clone_receiver(receiver);
    }
}

impl SharedURLLoaderFactory for CrossThreadSharedURLLoaderFactory {
    /// `Clone()`: a pending factory that shares this factory's state.
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(CrossThreadPendingSharedURLLoaderFactory::from_state(
            self.state.clone(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_mojom::bindings;

    use super::*;

    /// The base factory of the tests. It counts the calls that reach it.
    #[derive(Default)]
    struct CountingFactory {
        loads: Cell<u32>,
        clones: Cell<u32>,
    }

    impl URLLoaderFactory for CountingFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.loads.set(self.loads.get() + 1);
        }

        fn clone(&self, _receiver: PendingReceiver<dyn URLLoaderFactory>) {
            self.clones.set(self.clones.get() + 1);
        }
    }

    impl SharedURLLoaderFactory for CountingFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            panic!("the tests do not clone the base factory");
        }
    }

    /// Starts a load through `factory`, with fresh pipes.
    fn start_load(factory: &dyn SharedURLLoaderFactory, queue: &TaskQueue) {
        let (_loader_remote, loader_receiver) = bindings::pipe::<dyn URLLoader>(queue);
        let (client_remote, _client_receiver) = bindings::pipe::<dyn URLLoaderClient>(queue);
        factory.create_loader_and_start(
            loader_receiver,
            1,
            0,
            URLRequest::default(),
            client_remote,
            MutableNetworkTrafficAnnotationTag::default(),
        );
    }

    #[test]
    fn created_factory_forwards_loads_to_the_base_factory() {
        let queue = TaskQueue::default();
        let base = Rc::new(CountingFactory::default());
        let pending = Box::new(CrossThreadPendingSharedURLLoaderFactory::new(
            base.clone(),
            queue.clone(),
        ));
        let factory = pending.create_factory();
        start_load(factory.as_ref(), &queue);
        assert_eq!(base.loads.get(), 1);
    }

    #[test]
    fn cloned_pending_factory_shares_the_base_factory() {
        let queue = TaskQueue::default();
        let base = Rc::new(CountingFactory::default());
        let pending = Box::new(CrossThreadPendingSharedURLLoaderFactory::new(
            base.clone(),
            queue.clone(),
        ));
        let factory = pending.create_factory();
        let cloned = factory.clone_pending().create_factory();
        start_load(cloned.as_ref(), &queue);
        assert_eq!(base.loads.get(), 1);
    }

    #[test]
    fn clone_receiver_forwards_to_the_base_factory() {
        let queue = TaskQueue::default();
        let base = Rc::new(CountingFactory::default());
        let pending = Box::new(CrossThreadPendingSharedURLLoaderFactory::new(
            base.clone(),
            queue.clone(),
        ));
        let factory = pending.create_factory();
        let (_remote, receiver) = bindings::pipe::<dyn URLLoaderFactory>(&queue);
        URLLoaderFactory::clone(factory.as_ref(), receiver);
        assert_eq!(base.clones.get(), 1);
    }
}
