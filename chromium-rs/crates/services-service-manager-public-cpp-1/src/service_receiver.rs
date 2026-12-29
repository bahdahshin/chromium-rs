// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/service_receiver.{h,cc}.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::service_manager::public::mojom::connector::{
    Connector as WireConnector, Identity as WireIdentity, ProcessMetadata as WireProcessMetadata,
};
use chromium_mojom::services::service_manager::public::mojom::service::{
    BindSourceInfo as WireBindSourceInfo, Service as MojomService,
};
use chromium_mojom::services::service_manager::public::mojom::service_control::ServiceControl;

use crate::bind_source_info::BindSourceInfo;
use crate::connector::Connector;
use crate::identity::Identity;
use crate::service::Service;
use crate::stand_ins::ScopedMessagePipeHandle;

/// Receives the Service interface for a service, and calls its Service.
///
/// The receiver holds an Rc to itself while it is bound, so Close() must be
/// called to release it.
pub struct ServiceReceiver {
    service: Rc<dyn Service>,
    task_queue: TaskQueue,
    pending_connector_receiver: RefCell<Option<PendingReceiver<dyn WireConnector>>>,
    receiver: RefCell<Option<Receiver<dyn MojomService>>>,
    identity: RefCell<Identity>,
    connector: RefCell<Option<Rc<Connector>>>,
    service_control: RefCell<Option<Remote<dyn ServiceControl>>>,
    request_closure_on_start: Cell<bool>,
}

impl ServiceReceiver {
    /// A receiver that is not bound yet.
    pub fn new(service: Rc<dyn Service>, task_queue: TaskQueue) -> Rc<Self> {
        Self::new_bound(service, task_queue, None)
    }

    /// A receiver that is bound to `receiver`, if there is one.
    pub fn new_bound(
        service: Rc<dyn Service>,
        task_queue: TaskQueue,
        receiver: Option<PendingReceiver<dyn MojomService>>,
    ) -> Rc<Self> {
        let this = Rc::new(Self {
            service,
            task_queue,
            pending_connector_receiver: RefCell::new(None),
            receiver: RefCell::new(None),
            identity: RefCell::new(Identity::default()),
            connector: RefCell::new(None),
            service_control: RefCell::new(None),
            request_closure_on_start: Cell::new(false),
        });
        if let Some(receiver) = receiver {
            this.bind(receiver);
        }
        this
    }

    pub fn is_bound(&self) -> bool {
        self.receiver.borrow().is_some()
    }

    /// The identity that the Service Manager gave this service.
    pub fn identity(&self) -> Identity {
        self.identity.borrow().clone()
    }

    /// The connector of this service, made when it is first asked for.
    pub fn get_connector(&self) -> Rc<Connector> {
        if let Some(connector) = self.connector.borrow().as_ref() {
            return Rc::clone(connector);
        }
        let (connector, receiver) = Connector::create(self.task_queue.clone());
        *self.pending_connector_receiver.borrow_mut() = Some(receiver);
        let connector = Rc::new(connector);
        *self.connector.borrow_mut() = Some(Rc::clone(&connector));
        connector
    }

    /// Binds `receiver` to this service.
    pub fn bind(self: &Rc<Self>, receiver: PendingReceiver<dyn MojomService>) {
        let target: Rc<dyn MojomService> = self.clone();
        let bound = receiver.bind(target);
        let weak = Rc::downgrade(self);
        bound.set_disconnect_handler(move || {
            if let Some(this) = weak.upgrade() {
                this.on_connection_error();
            }
        });
        *self.receiver.borrow_mut() = Some(bound);
    }

    /// Asks the Service Manager to close this service. The request is sent when
    /// the service has started.
    pub fn request_close(&self) {
        if !self.is_bound() {
            return;
        }
        let control = self.service_control.borrow();
        match control.as_ref() {
            Some(control) => control.call(|control| control.request_quit()),
            None => self.request_closure_on_start.set(true),
        }
    }

    /// Releases the receiver, the service control and the connector.
    pub fn close(&self) {
        self.receiver.borrow_mut().take();
        self.service_control.borrow_mut().take();
        self.connector.borrow_mut().take();
    }

    fn on_connection_error(&self) {
        self.service.on_disconnected();
    }
}

impl MojomService for ServiceReceiver {
    fn on_start(
        &self,
        identity: WireIdentity,
        callback: Box<
            dyn FnOnce(PendingReceiver<dyn WireConnector>, PendingReceiver<dyn ServiceControl>),
        >,
    ) {
        let Some(identity) = Identity::from_mojom(identity) else {
            return;
        };
        *self.identity.borrow_mut() = identity;
        let connector_receiver = match self.pending_connector_receiver.borrow_mut().take() {
            Some(receiver) => receiver,
            None => {
                let (connector, receiver) = Connector::create(self.task_queue.clone());
                *self.connector.borrow_mut() = Some(Rc::new(connector));
                receiver
            }
        };
        let (control, control_receiver) = pipe::<dyn ServiceControl>(&self.task_queue);
        *self.service_control.borrow_mut() = Some(control.bind());
        callback(connector_receiver, control_receiver);
        self.service.on_start();
        if self.request_closure_on_start.get() {
            if let Some(control) = self.service_control.borrow().as_ref() {
                control.call(|control| control.request_quit());
            }
        }
    }

    fn on_bind_interface(
        &self,
        source_info: WireBindSourceInfo,
        interface_name: String,
        interface_pipe: chromium_mojom::bindings::Handle,
        callback: Box<dyn FnOnce()>,
    ) {
        let Some(source) = BindSourceInfo::from_mojom(source_info) else {
            return;
        };
        callback();
        let pipe = ScopedMessagePipeHandle::from_handle(interface_pipe);
        self.service.on_connect(&source, &interface_name, pipe);
    }

    fn create_packaged_service_instance(
        &self,
        identity: WireIdentity,
        receiver: PendingReceiver<dyn MojomService>,
        metadata: PendingRemote<dyn WireProcessMetadata>,
    ) {
        let Some(identity) = Identity::from_mojom(identity) else {
            return;
        };
        self.service.create_packaged_service_instance(
            identity.name(),
            receiver,
            Box::new(move |pid: Option<ProcessId>| {
                if let Some(pid) = pid {
                    let metadata = metadata.bind();
                    metadata.call(move |metadata| metadata.set_pid(pid));
                }
            }),
        );
    }
}
