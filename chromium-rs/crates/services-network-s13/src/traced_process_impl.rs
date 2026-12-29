// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/tracing/public/cpp/traced_process_impl.h` and `.cc`.
//!
//! The C++ singleton is a `base::NoDestructor`, and it is per thread here, as
//! the other singletons of this crate are. The C++ `ThreadPoolInstance::Get()`
//! check is a flag, which the process sets with
//! [`TracedProcessImpl::set_thread_pool_available`]. It is `true` by default.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::tracing::public::mojom::system_tracing_service::SystemTracingService;
use chromium_mojom::services::tracing::public::mojom::traced_process::{
    ConnectToTracingRequest, TracedProcess,
};
use services_tracing_s2::perfetto_traced_process::PerfettoTracedProcess;

thread_local! {
    /// The instance of `GetInstance()`, created by the first call.
    static INSTANCE: RefCell<Option<Rc<TracedProcessImpl>>> = const { RefCell::new(None) };
}

/// The target of the receiver. It holds the implementation weakly, so the
/// receiver does not keep the implementation alive.
struct ReceiverTarget(Weak<TracedProcessImpl>);

impl TracedProcess for ReceiverTarget {
    fn connect_to_tracing_service(
        &self,
        request: ConnectToTracingRequest,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(traced_process) = self.0.upgrade() {
            traced_process.connect_to_tracing_service(request, callback);
        } else {
            // The implementation is gone, so the call is acknowledged and dropped.
            callback();
        }
    }
}

/// `tracing::TracedProcessImpl`.
pub struct TracedProcessImpl {
    this: Weak<Self>,
    receiver: RefCell<Option<Receiver<dyn TracedProcess>>>,
    system_tracing_service: RefCell<Option<Remote<dyn SystemTracingService>>>,
    thread_pool_available: Cell<bool>,
}

impl TracedProcessImpl {
    /// `GetInstance()`: the instance of this thread, created on the first call.
    pub fn get_instance() -> Rc<Self> {
        INSTANCE.with(|instance| {
            instance
                .borrow_mut()
                .get_or_insert_with(|| {
                    Rc::new_cyclic(|this| Self {
                        this: this.clone(),
                        receiver: RefCell::new(None),
                        system_tracing_service: RefCell::new(None),
                        thread_pool_available: Cell::new(true),
                    })
                })
                .clone()
        })
    }

    /// Sets whether `ThreadPoolInstance::Get()` is available. A process without
    /// it does not connect the producer.
    pub fn set_thread_pool_available(&self, available: bool) {
        self.thread_pool_available.set(available);
    }

    /// `ResetTracedProcessReceiver()`.
    pub fn reset_traced_process_receiver(&self) {
        self.receiver.borrow_mut().take();
    }

    /// `OnTracedProcessRequest(receiver)`. A second request is ignored while
    /// the first receiver is bound.
    pub fn on_traced_process_request(&self, receiver: PendingReceiver<dyn TracedProcess>) {
        if self.receiver.borrow().is_some() {
            return;
        }
        let target: Rc<dyn TracedProcess> = Rc::new(ReceiverTarget(self.this.clone()));
        let bound = receiver.bind(target);
        let this = self.this.clone();
        bound.set_disconnect_handler(move || {
            if let Some(traced_process) = this.upgrade() {
                traced_process.reset_traced_process_receiver();
            }
        });
        *self.receiver.borrow_mut() = Some(bound);
    }

    /// `system_tracing_service()`: the remote, which may be unbound. It is used
    /// only on the Perfetto task runner.
    pub fn system_tracing_service(&self) -> Ref<'_, Option<Remote<dyn SystemTracingService>>> {
        debug_assert!(PerfettoTracedProcess::get_task_runner()
            .is_some_and(|task_runner| task_runner.runs_tasks_in_current_sequence()));
        self.system_tracing_service.borrow()
    }

    /// `EnableSystemTracingService(remote)`. The remote is bound on the Perfetto
    /// task runner: when this is another sequence, the call is posted there.
    pub fn enable_system_tracing_service(&self, remote: PendingRemote<dyn SystemTracingService>) {
        let task_runner = PerfettoTracedProcess::get_task_runner();
        if let Some(task_runner) =
            task_runner.filter(|task_runner| !task_runner.runs_tasks_in_current_sequence())
        {
            let this = self.this.clone();
            task_runner.post_task(Box::new(move || {
                if let Some(traced_process) = this.upgrade() {
                    traced_process.enable_system_tracing_service(remote);
                }
            }));
            return;
        }
        *self.system_tracing_service.borrow_mut() = Some(remote.bind());
    }

    /// `ConnectToTracingService(request, callback)`. The callback runs first,
    /// to acknowledge the message. Then, when the process has a thread pool,
    /// the producer connects to the service.
    pub fn connect_to_tracing_service(
        &self,
        request: ConnectToTracingRequest,
        callback: Box<dyn FnOnce()>,
    ) {
        callback();
        if !self.thread_pool_available.get() {
            return;
        }
        PerfettoTracedProcess::get().connect_producer(request.perfetto_service);
    }
}

impl TracedProcess for TracedProcessImpl {
    fn connect_to_tracing_service(
        &self,
        request: ConnectToTracingRequest,
        callback: Box<dyn FnOnce()>,
    ) {
        TracedProcessImpl::connect_to_tracing_service(self, request, callback);
    }
}
