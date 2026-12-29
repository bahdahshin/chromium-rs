// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/standalone_connector_impl.{h,cc}.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Handle, PendingReceiver, PendingRemote, ReceiverSet};
use chromium_mojom::services::service_manager::public::mojom::connector::{
    BindInterfacePriority, ConnectResult, Connector as WireConnector, Identity as WireIdentity,
    ProcessMetadata as WireProcessMetadata, ServiceInfo,
};
use chromium_mojom::services::service_manager::public::mojom::service_filter::ServiceFilter as WireServiceFilter;

use crate::service_filter::ServiceFilter;
use crate::stand_ins::{GenericPendingReceiver, ScopedMessagePipeHandle};

/// Gets the requests of a StandaloneConnectorImpl.
pub trait Delegate {
    /// A client asked the service `service_name` to bind the interface in
    /// `receiver`.
    fn on_connect(&self, service_name: &str, receiver: GenericPendingReceiver);
}

struct Inner {
    delegate: Rc<dyn Delegate>,
    task_queue: TaskQueue,
    receivers: ReceiverSet<dyn WireConnector>,
    self_ref: Weak<Inner>,
}

/// Routes Connector requests to a Delegate, without the Service Manager.
///
/// The receivers hold the implementation, so the receivers are cleared when
/// this object is dropped.
pub struct StandaloneConnectorImpl {
    inner: Rc<Inner>,
}

impl StandaloneConnectorImpl {
    pub fn new(delegate: Rc<dyn Delegate>, task_queue: TaskQueue) -> Self {
        Self {
            inner: Rc::new_cyclic(|weak| Inner {
                delegate,
                task_queue,
                receivers: ReceiverSet::default(),
                self_ref: weak.clone(),
            }),
        }
    }

    /// A new remote Connector whose requests go to the delegate. It can be sent
    /// in a message, and turned into a Connector.
    ///
    /// Connectors bound to it, or to its clones, support only BindInterface,
    /// Connect and Clone.
    pub fn make_remote(&self) -> PendingRemote<dyn WireConnector> {
        let (remote, receiver) = pipe::<dyn WireConnector>(&self.inner.task_queue);
        let target: Rc<dyn WireConnector> = self.inner.clone();
        self.inner.receivers.add(target, receiver);
        remote
    }
}

impl Drop for StandaloneConnectorImpl {
    fn drop(&mut self) {
        self.inner.receivers.clear();
    }
}

impl WireConnector for Inner {
    fn bind_interface(
        &self,
        filter: WireServiceFilter,
        interface_name: String,
        interface_pipe: Handle,
        _priority: BindInterfacePriority,
        callback: Box<dyn FnOnce(ConnectResult, Option<WireIdentity>)>,
    ) {
        let filter = ServiceFilter::from_mojom(filter);
        let receiver = GenericPendingReceiver::new(
            &interface_name,
            ScopedMessagePipeHandle::from_handle(interface_pipe),
        );
        self.delegate.on_connect(&filter.service_name, receiver);
        callback(ConnectResult::SUCCEEDED, None);
    }

    fn query_service(&self, service_name: String, callback: Box<dyn FnOnce(Option<ServiceInfo>)>) {
        eprintln!("QueryService is not supported by StandaloneConnectorImpl: {service_name}");
        callback(None);
    }

    fn warm_service(
        &self,
        _filter: WireServiceFilter,
        callback: Box<dyn FnOnce(ConnectResult, Option<WireIdentity>)>,
    ) {
        eprintln!("WarmService is not supported by StandaloneConnectorImpl.");
        callback(ConnectResult::INVALID_ARGUMENT, None);
    }

    fn register_service_instance(
        &self,
        _identity: WireIdentity,
        _service: Handle,
        _metadata_receiver: Option<PendingReceiver<dyn WireProcessMetadata>>,
        callback: Box<dyn FnOnce(ConnectResult)>,
    ) {
        eprintln!("RegisterServiceInstance is not supported by StandaloneConnectorImpl.");
        callback(ConnectResult::INVALID_ARGUMENT);
    }

    fn clone(&self, receiver: PendingReceiver<dyn WireConnector>) {
        if let Some(this) = self.self_ref.upgrade() {
            let target: Rc<dyn WireConnector> = this;
            self.receivers.add(target, receiver);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use super::*;
    use crate::connector::Connector;
    use crate::stand_ins::InterfaceName;

    /// Stand-ins for the test mojom interfaces Foo and Bar.
    trait Foo {}
    trait Bar {}

    impl InterfaceName for dyn Foo {
        const NAME: &'static str = "service_manager.standalone_connector_impl_unittest.Foo";
    }

    impl InterfaceName for dyn Bar {
        const NAME: &'static str = "service_manager.standalone_connector_impl_unittest.Bar";
    }

    type Requests = Rc<RefCell<Vec<(String, Option<String>)>>>;

    type OnConnectFn = Box<dyn Fn(&str, &GenericPendingReceiver)>;

    /// Calls `on_connect` with each request.
    struct TestConnectorDelegate {
        on_connect: OnConnectFn,
    }

    impl Delegate for TestConnectorDelegate {
        fn on_connect(&self, service_name: &str, receiver: GenericPendingReceiver) {
            (self.on_connect)(service_name, &receiver);
        }
    }

    #[test]
    fn connect() {
        let foo_service_name = "foo_service";
        let bar_service_name = "bar_service";
        let queue = TaskQueue::default();
        let requests: Requests = Rc::new(RefCell::new(Vec::new()));
        let delegate = Rc::new(TestConnectorDelegate {
            on_connect: {
                let requests = Rc::clone(&requests);
                Box::new(move |service_name, receiver| {
                    assert!(receiver.is_valid());
                    requests.borrow_mut().push((
                        service_name.to_string(),
                        receiver.interface_name().map(str::to_string),
                    ));
                })
            },
        });
        let impl_ = StandaloneConnectorImpl::new(delegate, queue.clone());
        let connector = Connector::new(impl_.make_remote(), queue.clone());

        let (_foo, foo_receiver) = pipe::<dyn Foo>(&queue);
        connector.connect_by_name(foo_service_name, foo_receiver);
        queue.run_until_idle();
        assert_eq!(1, requests.borrow().len());
        assert_eq!(
            (
                foo_service_name.to_string(),
                Some(<dyn Foo as InterfaceName>::NAME.to_string())
            ),
            requests.borrow()[0]
        );

        let (_bar, bar_receiver) = pipe::<dyn Bar>(&queue);
        connector.connect_by_name(bar_service_name, bar_receiver);
        queue.run_until_idle();
        assert_eq!(2, requests.borrow().len());
        assert_eq!(
            (
                bar_service_name.to_string(),
                Some(<dyn Bar as InterfaceName>::NAME.to_string())
            ),
            requests.borrow()[1]
        );
    }

    #[test]
    fn clone() {
        let foo_service_name = "foo_service";
        let queue = TaskQueue::default();
        let seen = Rc::new(Cell::new(false));
        let delegate = Rc::new(TestConnectorDelegate {
            on_connect: {
                let seen = Rc::clone(&seen);
                Box::new(move |service_name, receiver| {
                    assert!(receiver.is_valid());
                    assert_eq!(foo_service_name, service_name);
                    assert_eq!(
                        Some(<dyn Foo as InterfaceName>::NAME),
                        receiver.interface_name()
                    );
                    seen.set(true);
                })
            },
        });
        let impl_ = StandaloneConnectorImpl::new(delegate, queue.clone());
        let connector = Connector::new(impl_.make_remote(), queue.clone());

        let clone = connector.clone_connector();
        let (_foo, foo_receiver) = pipe::<dyn Foo>(&queue);
        clone.connect_by_name(foo_service_name, foo_receiver);
        queue.run_until_idle();
        assert!(seen.get());
    }
}
