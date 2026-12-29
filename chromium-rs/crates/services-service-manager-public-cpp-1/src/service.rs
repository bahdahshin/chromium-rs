// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/service.{h,cc}.
//!
//! The C++ class Service has virtual methods that a service overrides. Here
//! that is the trait Service, whose methods have the C++ defaults. The state
//! that the base class keeps is a ServiceCore, which the implementer holds.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::service_manager::public::mojom::service::Service as MojomService;

use crate::bind_source_info::{BindSourceInfo, ConnectSourceInfo};
use crate::stand_ins::ScopedMessagePipeHandle;

/// Called with the process id of the new service, if it has one.
pub type CreatePackagedServiceInstanceCallback = Box<dyn FnOnce(Option<ProcessId>)>;

/// The state that every Service keeps: the closure run when it terminates.
#[derive(Default)]
pub struct ServiceCore {
    termination_closure: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl ServiceCore {
    /// Sets the closure that runs when the service terminates.
    pub fn set_termination_closure(&self, callback: Box<dyn FnOnce()>) {
        *self.termination_closure.borrow_mut() = Some(callback);
    }
}

/// A service implementation. Its methods have the defaults of the C++ class.
pub trait Service {
    /// The state of the base class.
    fn core(&self) -> &ServiceCore;

    fn on_start(&self) {}

    fn on_connect(
        &self,
        source: &ConnectSourceInfo,
        interface_name: &str,
        receiver_pipe: ScopedMessagePipeHandle,
    ) {
        self.on_bind_interface(source, interface_name, receiver_pipe);
    }

    fn on_bind_interface(
        &self,
        _source: &BindSourceInfo,
        _interface_name: &str,
        _interface_pipe: ScopedMessagePipeHandle,
    ) {
    }

    /// Creates the instance of a packaged service, and reports its process id.
    fn create_packaged_service_instance(
        &self,
        _service_name: &str,
        _service_receiver: PendingReceiver<dyn MojomService>,
        callback: CreatePackagedServiceInstanceCallback,
    ) {
        callback(None);
    }

    fn on_disconnected(&self) {
        self.terminate();
    }

    /// Whether the service should stop when the Service Manager connection is lost.
    fn on_service_manager_connection_lost(&self) -> bool {
        true
    }

    /// Runs the termination closure, once.
    fn terminate(&self) {
        let callback = self.core().termination_closure.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// Runs `service` until it terminates. Then it is dropped, and `callback` runs.
pub fn run_async_until_termination(service: Rc<dyn Service>, callback: Option<Box<dyn FnOnce()>>) {
    let owner = Rc::clone(&service);
    owner.core().set_termination_closure(Box::new(move || {
        drop(service);
        if let Some(callback) = callback {
            callback();
        }
    }));
}
