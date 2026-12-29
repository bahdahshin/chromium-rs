// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/connector.{h,cc}.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::service_manager::public::mojom::connector::{
    BindInterfacePriority, ConnectResult, Connector as WireConnector, Identity as WireIdentity,
    ProcessMetadata as WireProcessMetadata, ServiceInfo,
};
use chromium_mojom::services::service_manager::public::mojom::service::Service as WireService;

use crate::identity::Identity;
use crate::service_filter::ServiceFilter;
use crate::stand_ins::{InterfaceName, ScopedMessagePipeHandle};

/// Called with the result of a bind, and the identity of the instance.
pub type BindInterfaceCallback = Box<dyn FnOnce(ConnectResult, Option<Identity>)>;

/// Called with the result of a warm, and the identity of the instance.
pub type WarmServiceCallback = Box<dyn FnOnce(ConnectResult, Option<Identity>)>;

/// Called with the result of a register.
pub type RegisterServiceInstanceCallback = Box<dyn FnOnce(ConnectResult)>;

/// Called with the information of a service, if it is known.
pub type QueryServiceCallback = Box<dyn FnOnce(Option<ServiceInfo>)>;

/// A binder for a local override, a RepeatingCallback of the pipe.
pub type Binder = Rc<dyn Fn(ScopedMessagePipeHandle)>;

type BinderOverrides = BTreeMap<String, Binder>;

/// The state of a Connector. It is shared with the disconnect handler, which
/// only holds a weak reference.
pub struct ConnectorState {
    queue: TaskQueue,
    unbound_state: RefCell<Option<PendingRemote<dyn WireConnector>>>,
    connector: RefCell<Option<Remote<dyn WireConnector>>>,
    local_binder_overrides: RefCell<BTreeMap<ServiceFilter, BinderOverrides>>,
}

impl ConnectorState {
    /// Forgets the connection when the Service Manager closes it.
    fn on_connection_error(&self) {
        self.connector.borrow_mut().take();
    }
}

/// The brokering interface of the Service Manager, by which connections between
/// services are made. Clones share nothing: each one is its own connection.
pub struct Connector {
    state: Rc<ConnectorState>,
}

/// Test helpers that override binders of a Connector.
pub struct TestApi<'a> {
    connector: &'a Connector,
}

impl<'a> TestApi<'a> {
    pub fn new(connector: &'a Connector) -> Self {
        Self { connector }
    }

    pub fn override_binder_for_testing(
        &self,
        filter: &ServiceFilter,
        interface_name: &str,
        binder: &Binder,
    ) {
        self.connector
            .override_binder_for_testing(filter, interface_name, binder);
    }

    pub fn has_binder_override(&self, filter: &ServiceFilter, interface_name: &str) -> bool {
        self.connector
            .has_binder_override_for_testing(filter, interface_name)
    }

    pub fn clear_binder_override(&self, filter: &ServiceFilter, interface_name: &str) {
        self.connector
            .clear_binder_override_for_testing(filter, interface_name);
    }

    pub fn clear_binder_overrides(&self) {
        self.connector.clear_binder_overrides_for_testing();
    }
}

/// Makes a callback for the mojom reply, which reads the identity.
fn identity_callback(
    callback: Option<BindInterfaceCallback>,
) -> Box<dyn FnOnce(ConnectResult, Option<WireIdentity>)> {
    Box::new(move |result, identity| {
        if let Some(callback) = callback {
            callback(result, identity.and_then(Identity::from_mojom));
        }
    })
}

/// Watches the remote, and forgets it when the other end closes.
fn watch_connector(state: &Rc<ConnectorState>, remote: &Remote<dyn WireConnector>) {
    let weak = Rc::downgrade(state);
    remote.set_disconnect_handler(move || {
        if let Some(state) = weak.upgrade() {
            state.on_connection_error();
        }
    });
}

impl Connector {
    /// A connector that is bound to `unbound_state` when it is first used.
    pub fn new(unbound_state: PendingRemote<dyn WireConnector>, task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(ConnectorState {
                queue: task_queue,
                unbound_state: RefCell::new(Some(unbound_state)),
                connector: RefCell::new(None),
                local_binder_overrides: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// A connector that is already bound to `connector`.
    pub fn from_bound(connector: Remote<dyn WireConnector>, task_queue: TaskQueue) -> Self {
        let state = Rc::new(ConnectorState {
            queue: task_queue,
            unbound_state: RefCell::new(None),
            connector: RefCell::new(None),
            local_binder_overrides: RefCell::new(BTreeMap::new()),
        });
        watch_connector(&state, &connector);
        *state.connector.borrow_mut() = Some(connector);
        Self { state }
    }

    /// Makes a connector and the receiver of its other end.
    pub fn create(task_queue: TaskQueue) -> (Connector, PendingReceiver<dyn WireConnector>) {
        let (proxy, receiver) = pipe::<dyn WireConnector>(&task_queue);
        (Connector::new(proxy, task_queue), receiver)
    }

    /// Asks the Service Manager to start a service that matches `filter`, so
    /// that later binds are quicker.
    pub fn warm_service(&self, filter: &ServiceFilter, callback: Option<WarmServiceCallback>) {
        if !self.bind_connector_if_necessary() {
            return;
        }
        let wire_filter = filter.to_mojom();
        if let Some(connector) = self.state.connector.borrow().as_ref() {
            connector.call(move |c| c.warm_service(wire_filter, identity_callback(callback)));
        }
    }

    /// Registers a service instance that this process runs. Its pipe is taken
    /// and given to the Service Manager.
    pub fn register_service_instance(
        &self,
        identity: &Identity,
        service: PendingRemote<dyn WireService>,
        metadata_receiver: PendingReceiver<dyn WireProcessMetadata>,
        callback: Option<RegisterServiceInstanceCallback>,
    ) {
        if !self.bind_connector_if_necessary() {
            return;
        }
        let wire_identity = identity.to_mojom();
        let service_handle = ScopedMessagePipeHandle::from_remote(service).into_handle();
        if let Some(connector) = self.state.connector.borrow().as_ref() {
            connector.call(move |c| {
                c.register_service_instance(
                    wire_identity,
                    service_handle,
                    Some(metadata_receiver),
                    Box::new(move |result| {
                        if let Some(callback) = callback {
                            callback(result);
                        }
                    }),
                )
            });
        }
    }

    /// Asks for the information of `service_name` from the catalog.
    pub fn query_service(&self, service_name: &str, callback: QueryServiceCallback) {
        if !self.bind_connector_if_necessary() {
            return;
        }
        let service_name = service_name.to_string();
        if let Some(connector) = self.state.connector.borrow().as_ref() {
            connector.call(move |c| c.query_service(service_name, callback));
        }
    }

    /// Connects `receiver` to an instance matching `filter`, with a priority.
    pub fn connect_with_priority<T: InterfaceName + ?Sized + 'static>(
        &self,
        filter: &ServiceFilter,
        receiver: PendingReceiver<T>,
        priority: BindInterfacePriority,
    ) {
        self.bind_interface(
            filter,
            T::NAME,
            ScopedMessagePipeHandle::from_receiver(receiver),
            priority,
            None,
        );
    }

    /// Connects `receiver` to any instance of the service `service_name`.
    pub fn connect_by_name<T: InterfaceName + ?Sized + 'static>(
        &self,
        service_name: &str,
        receiver: PendingReceiver<T>,
    ) {
        self.bind_interface_by_service_name(service_name, receiver);
    }

    /// Connects `receiver` to an instance matching `filter`, and then calls
    /// `callback` with the result.
    pub fn connect_with_callback<T: InterfaceName + ?Sized + 'static>(
        &self,
        filter: &ServiceFilter,
        receiver: PendingReceiver<T>,
        callback: BindInterfaceCallback,
    ) {
        self.bind_interface_typed(filter, receiver, Some(callback));
    }

    /// Binds `receiver` to an instance matching `filter`.
    pub fn bind_interface_typed<T: InterfaceName + ?Sized + 'static>(
        &self,
        filter: &ServiceFilter,
        receiver: PendingReceiver<T>,
        callback: Option<BindInterfaceCallback>,
    ) {
        self.bind_interface_untyped(
            filter,
            T::NAME,
            ScopedMessagePipeHandle::from_receiver(receiver),
            callback,
        );
    }

    /// Binds `receiver` to any instance of `service_name`.
    pub fn bind_interface_by_service_name<T: InterfaceName + ?Sized + 'static>(
        &self,
        service_name: &str,
        receiver: PendingReceiver<T>,
    ) {
        self.bind_interface_typed(&ServiceFilter::by_name(service_name), receiver, None);
    }

    /// Binds `receiver` to an instance matching `filter`, with a priority.
    pub fn bind_interface_with_priority<T: InterfaceName + ?Sized + 'static>(
        &self,
        filter: &ServiceFilter,
        receiver: PendingReceiver<T>,
        priority: BindInterfacePriority,
    ) {
        self.bind_interface(
            filter,
            T::NAME,
            ScopedMessagePipeHandle::from_receiver(receiver),
            priority,
            None,
        );
    }

    /// Binds the pipe of the interface called `interface_name`, with the
    /// important priority.
    pub fn bind_interface_untyped(
        &self,
        filter: &ServiceFilter,
        interface_name: &str,
        interface_pipe: ScopedMessagePipeHandle,
        callback: Option<BindInterfaceCallback>,
    ) {
        self.bind_interface(
            filter,
            interface_name,
            interface_pipe,
            BindInterfacePriority::kImportant,
            callback,
        );
    }

    /// Binds the pipe of the interface called `interface_name` to an instance
    /// matching `filter`. A local override is used if there is one.
    pub fn bind_interface(
        &self,
        filter: &ServiceFilter,
        interface_name: &str,
        interface_pipe: ScopedMessagePipeHandle,
        priority: BindInterfacePriority,
        callback: Option<BindInterfaceCallback>,
    ) {
        let binder = self
            .state
            .local_binder_overrides
            .borrow()
            .get(filter)
            .and_then(|overrides| overrides.get(interface_name))
            .cloned();
        if let Some(binder) = binder {
            binder(interface_pipe);
            return;
        }
        if !self.bind_connector_if_necessary() {
            return;
        }
        let wire_filter = filter.to_mojom();
        let name = interface_name.to_string();
        let handle = interface_pipe.into_handle();
        if let Some(connector) = self.state.connector.borrow().as_ref() {
            connector.call(move |c| {
                c.bind_interface(
                    wire_filter,
                    name,
                    handle,
                    priority,
                    identity_callback(callback),
                )
            });
        }
    }

    /// A new connector to the same service manager.
    pub fn clone_connector(&self) -> Connector {
        let (proxy, receiver) = pipe::<dyn WireConnector>(&self.state.queue);
        if self.bind_connector_if_necessary() {
            if let Some(connector) = self.state.connector.borrow().as_ref() {
                connector.call(move |c| c.clone(receiver));
            }
        }
        Connector::new(proxy, self.state.queue.clone())
    }

    /// Whether the connector is bound to a connection.
    pub fn is_bound(&self) -> bool {
        self.state.connector.borrow().is_some()
    }

    /// Binds `receiver` to the other end of this connector.
    pub fn bind_connector_receiver(&self, receiver: PendingReceiver<dyn WireConnector>) {
        if self.bind_connector_if_necessary() {
            if let Some(connector) = self.state.connector.borrow().as_ref() {
                connector.call(move |c| c.clone(receiver));
            }
        }
    }

    /// A weak reference to the connector state.
    pub fn get_weak_ptr(&self) -> Weak<ConnectorState> {
        Rc::downgrade(&self.state)
    }

    pub fn override_binder_for_testing(
        &self,
        filter: &ServiceFilter,
        interface_name: &str,
        binder: &Binder,
    ) {
        self.state
            .local_binder_overrides
            .borrow_mut()
            .entry(filter.clone())
            .or_default()
            .insert(interface_name.to_string(), Rc::clone(binder));
    }

    pub fn has_binder_override_for_testing(
        &self,
        filter: &ServiceFilter,
        interface_name: &str,
    ) -> bool {
        self.state
            .local_binder_overrides
            .borrow()
            .get(filter)
            .is_some_and(|overrides| overrides.contains_key(interface_name))
    }

    pub fn clear_binder_override_for_testing(&self, filter: &ServiceFilter, interface_name: &str) {
        if let Some(overrides) = self
            .state
            .local_binder_overrides
            .borrow_mut()
            .get_mut(filter)
        {
            overrides.remove(interface_name);
        }
    }

    pub fn clear_binder_overrides_for_testing(&self) {
        self.state.local_binder_overrides.borrow_mut().clear();
    }

    /// Binds the connection on first use. Returns false if it is not possible,
    /// because the link to the Service Manager is gone.
    fn bind_connector_if_necessary(&self) -> bool {
        if self.state.connector.borrow().is_some() {
            return true;
        }
        let Some(unbound) = self.state.unbound_state.borrow_mut().take() else {
            return false;
        };
        let remote = unbound.bind();
        watch_connector(&self.state, &remote);
        *self.state.connector.borrow_mut() = Some(remote);
        true
    }
}
