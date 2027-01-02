// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/lazy_shared_url_loader_factory.h` and `.cc`.
//!
//! `LazySharedURLLoaderFactory` defers cloning the real URL loader factory
//! until the first request or clone. The clone callback must run on the main
//! thread, so a request that arrives earlier is buffered, and the clone is
//! done by a task on the main thread. When the main thread is the current
//! sequence, the clone is done at once.
//!
//! Threads in this port: the object is `Rc`-based and is owned by one thread,
//! the worker. Its main thread is another `SequencedTaskRunner`, which may or
//! may not run on this thread. `base::SequencedTaskRunner::GetCurrentDefault()`
//! is the thread-local `current_default_task_runner`.

use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s2::net_error_list::ERR_FAILED;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s4::url_loader_completion_status::from_error_code;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `base::SequencedTaskRunner`, as far as this file uses it.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask()`: runs `task` later, on this sequence.
    fn post_task(&self, task: Box<dyn FnOnce()>);

    /// `base::TimeTicks::Now()`, as seen by this sequence.
    fn now_ticks(&self) -> TimeTicks;
}

thread_local! {
    static CURRENT_DEFAULT: RefCell<Option<Rc<dyn SequencedTaskRunner>>> = const { RefCell::new(None) };
}

/// `base::SequencedTaskRunner::SetCurrentDefaultHandle`: sets the task runner
/// that `current_default_task_runner` returns on this thread.
pub fn set_current_default_task_runner(runner: Option<Rc<dyn SequencedTaskRunner>>) {
    CURRENT_DEFAULT.with(|current| *current.borrow_mut() = runner);
}

/// `base::SequencedTaskRunner::GetCurrentDefault()`. `None` if this thread has
/// no default.
pub fn current_default_task_runner() -> Option<Rc<dyn SequencedTaskRunner>> {
    CURRENT_DEFAULT.with(|current| current.borrow().clone())
}

/// `LazySharedURLLoaderFactory::CloneCallback`: clones the real factory bundle.
/// It runs on the main thread, and returns `None` when there is nothing to
/// clone.
pub type CloneCallback = Rc<dyn Fn() -> Option<Box<dyn PendingSharedURLLoaderFactory>>>;

/// `ReleaseCallbackOnMainThread`: drops `callback` on the main thread. When the
/// caller is on another sequence, the drop is posted to the main thread.
fn release_callback_on_main_thread(
    main_thread_task_runner: &Rc<dyn SequencedTaskRunner>,
    callback: Option<CloneCallback>,
) {
    let Some(callback) = callback else {
        return;
    };
    if !main_thread_task_runner.runs_tasks_in_current_sequence() {
        main_thread_task_runner.post_task(Box::new(move || drop(callback)));
    }
}

/// `LazySharedURLLoaderFactory::PendingRequest`: a request waiting for the
/// real factory.
struct PendingRequest {
    loader: PendingReceiver<dyn URLLoader>,
    request_id: i32,
    options: u32,
    request: URLRequest,
    client: PendingRemote<dyn URLLoaderClient>,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
}

/// Where the real factory comes from.
enum Source {
    /// Not bound yet. The clone callback is still held.
    Unbound(CloneCallback),
    /// Bound. The callback has been released on the main thread.
    Bound(Rc<dyn SharedURLLoaderFactory>),
    /// There was no clone callback to begin with, or it was taken by the
    /// destructor. Nothing can be cloned from here.
    Released,
}

struct State {
    source: Source,
    /// True while a clone is on its way. It stops a second clone being started.
    binding_in_progress: bool,
    pending_requests: Vec<PendingRequest>,
    pending_clone_receivers: Vec<PendingReceiver<dyn URLLoaderFactory>>,
}

/// `content::LazySharedURLLoaderFactory`.
///
/// Created on the worker thread, by `LazyPendingSharedURLLoaderFactory::
/// create_factory` or `new`. `new` takes the worker from the current default
/// task runner, like the C++ constructor.
pub struct LazySharedURLLoaderFactory {
    weak_self: Weak<LazySharedURLLoaderFactory>,
    main_thread_task_runner: Rc<dyn SequencedTaskRunner>,
    worker_task_runner: Rc<dyn SequencedTaskRunner>,
    state: RefCell<State>,
}

impl LazySharedURLLoaderFactory {
    /// # Panics
    ///
    /// Panics when this thread has no current default task runner, like the
    /// C++ `CHECK(worker_task_runner_)`.
    pub fn new(
        main_thread_task_runner: Rc<dyn SequencedTaskRunner>,
        clone_callback: Option<CloneCallback>,
    ) -> Rc<Self> {
        let worker_task_runner = current_default_task_runner();
        assert!(
            worker_task_runner.is_some(),
            "CHECK(worker_task_runner_) failed"
        );
        let Some(worker_task_runner) = worker_task_runner else {
            unreachable!("checked above");
        };
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            main_thread_task_runner,
            worker_task_runner,
            state: RefCell::new(State {
                source: match clone_callback {
                    Some(callback) => Source::Unbound(callback),
                    None => Source::Released,
                },
                binding_in_progress: false,
                pending_requests: Vec::new(),
                pending_clone_receivers: Vec::new(),
            }),
        })
    }

    /// `TriggerMainThreadClone()`: starts the clone, once.
    fn trigger_main_thread_clone(&self) {
        let callback = {
            let mut state = self.state.borrow_mut();
            // Avoids posting several clones while one is in flight.
            if state.binding_in_progress {
                return;
            }
            state.binding_in_progress = true;
            match &state.source {
                Source::Unbound(callback) => Rc::clone(callback),
                // Bound factories never use the callback again. Released ones
                // have none. Either way nothing is started, and the flag is
                // reset by `on_bind_complete` when a clone finishes.
                Source::Bound(_) | Source::Released => return,
            }
        };

        if self
            .main_thread_task_runner
            .runs_tasks_in_current_sequence()
        {
            // On the main thread the clone and the bind happen at once.
            let pending = callback();
            self.on_bind_complete(pending);
            return;
        }

        // Hop to the main thread for the clone, which must happen there. The
        // result goes back to the worker, unless this object is gone by then.
        let weak = self.weak_self.clone();
        let worker = Rc::clone(&self.worker_task_runner);
        self.main_thread_task_runner.post_task(Box::new(move || {
            // CloneOnMainThread
            let pending = callback();
            worker.post_task(Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_bind_complete(pending);
                }
            }));
        }));
    }

    /// `OnBindComplete()`: binds the real factory, then flushes the requests and
    /// clone receivers that were buffered.
    fn on_bind_complete(&self, pending_factory: Option<Box<dyn PendingSharedURLLoaderFactory>>) {
        let mut released_callback = None;
        let (requests, clone_receivers) = {
            let mut state = self.state.borrow_mut();
            if let Some(pending_factory) = pending_factory {
                let factory = pending_factory.create_factory();
                // Keep the callback if binding failed, so that later requests
                // do not find a missing callback. On success, release it on the
                // main thread below.
                let old = std::mem::replace(&mut state.source, Source::Bound(factory));
                if let Source::Unbound(callback) = old {
                    released_callback = Some(callback);
                }
            }
            state.binding_in_progress = false;
            (
                std::mem::take(&mut state.pending_requests),
                std::mem::take(&mut state.pending_clone_receivers),
            )
        };
        // Dropping the callback can run code, so it is done without the borrow.
        release_callback_on_main_thread(&self.main_thread_task_runner, released_callback);

        let real_factory = match &self.state.borrow().source {
            Source::Bound(factory) => Some(Rc::clone(factory)),
            Source::Unbound(_) | Source::Released => None,
        };

        // 1. Flush all buffered resource load requests.
        for req in requests {
            match &real_factory {
                Some(factory) => {
                    URLLoaderFactory::create_loader_and_start(
                        factory.as_ref(),
                        req.loader,
                        req.request_id,
                        req.options,
                        req.request,
                        req.client,
                        req.traffic_annotation,
                    );
                }
                None => {
                    // The bind failed, for example because the frame was
                    // destroyed. Fail the request at once. A client without a
                    // pipe ignores the call, which is the C++ `is_valid()` check.
                    let now = self.worker_task_runner.now_ticks();
                    let client = req.client.bind();
                    client.call(move |c| {
                        c.on_complete(from_error_code(ERR_FAILED, now));
                    });
                }
            }
        }

        // 2. Flush all buffered Mojo Clone requests.
        if let Some(factory) = &real_factory {
            for receiver in clone_receivers {
                URLLoaderFactory::clone(factory.as_ref(), receiver);
            }
        }
    }
}

impl Drop for LazySharedURLLoaderFactory {
    fn drop(&mut self) {
        let callback = match std::mem::replace(&mut self.state.get_mut().source, Source::Released) {
            Source::Unbound(callback) => Some(callback),
            Source::Bound(_) | Source::Released => None,
        };
        release_callback_on_main_thread(&self.main_thread_task_runner, callback);
    }
}

impl URLLoaderFactory for LazySharedURLLoaderFactory {
    /// `CreateLoaderAndStart()`. The request waits for the real factory, and the
    /// clone starts.
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let real_factory = match &self.state.borrow().source {
            Source::Bound(factory) => Some(Rc::clone(factory)),
            Source::Unbound(_) | Source::Released => None,
        };
        // If the real factory is bound, forward the request without buffering.
        if let Some(factory) = real_factory {
            URLLoaderFactory::create_loader_and_start(
                factory.as_ref(),
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            );
            return;
        }
        self.state
            .borrow_mut()
            .pending_requests
            .push(PendingRequest {
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            });
        self.trigger_main_thread_clone();
    }

    /// `Clone(receiver)`, the mojom method. It is buffered until the real
    /// factory is bound.
    fn clone(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        let real_factory = match &self.state.borrow().source {
            Source::Bound(factory) => Some(Rc::clone(factory)),
            Source::Unbound(_) | Source::Released => None,
        };
        if let Some(factory) = real_factory {
            URLLoaderFactory::clone(factory.as_ref(), receiver);
            return;
        }
        self.state
            .borrow_mut()
            .pending_clone_receivers
            .push(receiver);
        self.trigger_main_thread_clone();
    }
}

impl SharedURLLoaderFactory for LazySharedURLLoaderFactory {
    /// `Clone()`, the C++ method that returns a pending factory. Before binding
    /// it returns a lazy pending factory, which keeps the laziness.
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        let state = self.state.borrow();
        match &state.source {
            Source::Bound(factory) => factory.clone_pending(),
            Source::Unbound(callback) => Box::new(LazyPendingSharedURLLoaderFactory {
                main_thread_task_runner: Rc::clone(&self.main_thread_task_runner),
                clone_callback: Some(Rc::clone(callback)),
            }),
            Source::Released => Box::new(LazyPendingSharedURLLoaderFactory {
                main_thread_task_runner: Rc::clone(&self.main_thread_task_runner),
                clone_callback: None,
            }),
        }
    }
}

/// `content::LazyPendingSharedURLLoaderFactory`: passes the lazy setup from the
/// main thread to the worker thread.
pub struct LazyPendingSharedURLLoaderFactory {
    main_thread_task_runner: Rc<dyn SequencedTaskRunner>,
    clone_callback: Option<CloneCallback>,
}

impl LazyPendingSharedURLLoaderFactory {
    pub fn new(
        main_thread_task_runner: Rc<dyn SequencedTaskRunner>,
        clone_callback: CloneCallback,
    ) -> Self {
        Self {
            main_thread_task_runner,
            clone_callback: Some(clone_callback),
        }
    }
}

impl Drop for LazyPendingSharedURLLoaderFactory {
    fn drop(&mut self) {
        let callback = self.clone_callback.take();
        release_callback_on_main_thread(&self.main_thread_task_runner, callback);
    }
}

impl PendingSharedURLLoaderFactory for LazyPendingSharedURLLoaderFactory {
    /// `CreateFactory()`: creates the `LazySharedURLLoaderFactory` on the
    /// calling worker thread.
    fn create_factory(mut self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        // The new factory takes over the callback. This object then releases
        // nothing when it is dropped.
        let callback = self.clone_callback.take();
        LazySharedURLLoaderFactory::new(Rc::clone(&self.main_thread_task_runner), callback)
    }
}

/// `CreateLazyPendingURLLoaderFactory()`: a pending factory that clones
/// `factory_to_clone` on the main thread, when it is first used.
///
/// # Panics
///
/// Panics if `factory_to_clone` is not set, like the C++ `CHECK`. The main
/// thread runner is a `Rc`, so it is never missing.
pub fn create_lazy_pending_url_loader_factory(
    factory_to_clone: Rc<dyn SharedURLLoaderFactory>,
    main_thread_task_runner: Rc<dyn SequencedTaskRunner>,
) -> Box<dyn PendingSharedURLLoaderFactory> {
    let callback: CloneCallback = Rc::new(move || Some(factory_to_clone.clone_pending()));
    Box::new(LazyPendingSharedURLLoaderFactory::new(
        main_thread_task_runner,
        callback,
    ))
}
