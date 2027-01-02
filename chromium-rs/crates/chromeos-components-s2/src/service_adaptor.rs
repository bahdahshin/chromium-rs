// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/chromebox_for_meetings/public/cpp/service_adaptor.h`
//! and `.cc`.
//!
//! [`ServiceAdaptor`] registers one interface with the CfM service context, and
//! passes on the bind requests that the context sends for it. The C++ class
//! makes two calls on the context, `ProvideAdaptor` and `RequestBindService`,
//! and receives one call, `OnBindService`. Those are
//! [`CfmServiceContext`] and [`CfmServiceAdaptor`], and the message pipes are
//! [`Handle`] values.
//!
//! The adaptor is held in an `Rc`, and its receiver is bound to a small target
//! that holds a `Weak` reference to it, so the receiver does not own the
//! adaptor. The delegate is held as a `Weak` too, as the C++ does not own it.
//!
//! The protected virtual methods of the C++ class are the methods of
//! [`Delegate`], since Rust has no subclass of this type.

use std::cell::{Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Handle, Receiver, Remote};

use crate::chromebox_service_connection::{
    self, CfmServiceAdaptor, CfmServiceContext, ServiceConnection,
};

/// `ServiceAdaptor::Delegate`. The C++ default implementations of the two
/// connection methods do nothing.
pub trait Delegate {
    /// Called when the adaptor has connected to the context, with the result.
    fn on_adaptor_connect(&self, _success: bool) {}

    /// Called if the connection to the primary context is disrupted.
    fn on_adaptor_disconnect(&self) {}

    /// Called when a bind request arrives for the interface of the adaptor.
    fn on_bind_service(&self, receiver_pipe: Handle);
}

/// `ServiceAdaptor`.
pub struct ServiceAdaptor {
    /// The name of the interface this adaptor proxies bind requests for.
    interface_name: String,
    delegate: Weak<dyn Delegate>,
    queue: TaskQueue,
    /// The platform instance that `ServiceConnection::GetInstance()` falls
    /// back to when no test fake is set.
    create_real_instance: fn() -> Option<Rc<dyn ServiceConnection>>,
    self_ref: Weak<ServiceAdaptor>,
    /// `context_`: bound on first use, and reset when the context disconnects.
    context: RefCell<Option<Remote<dyn CfmServiceContext>>>,
    /// `adaptor_`: bound by [`ServiceAdaptor::bind_service_adaptor`].
    adaptor: RefCell<Option<Receiver<dyn CfmServiceAdaptor>>>,
}

/// The target of the receiver of the adaptor. It passes the calls on to the
/// adaptor, if that still exists.
struct AdaptorTarget {
    owner: Weak<ServiceAdaptor>,
}

impl CfmServiceAdaptor for AdaptorTarget {
    fn on_bind_service(&self, receiver_pipe: Handle) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_bind_service(receiver_pipe);
        }
    }
}

impl ServiceAdaptor {
    /// `ServiceAdaptor::ServiceAdaptor(interface_name, delegate)`.
    /// `create_real_instance` gives the platform connection when no test fake
    /// is set.
    pub fn new(
        interface_name: impl Into<String>,
        delegate: Weak<dyn Delegate>,
        queue: TaskQueue,
        create_real_instance: fn() -> Option<Rc<dyn ServiceConnection>>,
    ) -> Rc<Self> {
        debug_assert!(delegate.strong_count() > 0, "DCHECK(delegate_)");
        Rc::new_cyclic(|self_ref| ServiceAdaptor {
            interface_name: interface_name.into(),
            delegate,
            queue,
            create_real_instance,
            self_ref: self_ref.clone(),
            context: RefCell::new(None),
            adaptor: RefCell::new(None),
        })
    }

    /// `GetContext()`: the primary context. It is bound on first use. Returns
    /// `None` when no connection is available, where the C++ returns a null
    /// pointer.
    pub fn get_context(&self) -> Option<Ref<'_, Remote<dyn CfmServiceContext>>> {
        if self.context.borrow().is_none() {
            let connection = chromebox_service_connection::get_instance(self.create_real_instance)?;
            let (pending_remote, pending_receiver) = pipe::<dyn CfmServiceContext>(&self.queue);
            connection.bind_service_context(pending_receiver);
            let remote = pending_remote.bind();
            // `context_.reset_on_disconnect()`.
            let weak = self.self_ref.clone();
            remote.set_disconnect_handler(move || {
                if let Some(adaptor) = weak.upgrade() {
                    let context = adaptor.context.borrow_mut().take();
                    drop(context);
                }
            });
            *self.context.borrow_mut() = Some(remote);
        }
        Ref::filter_map(self.context.borrow(), Option::as_ref).ok()
    }

    /// `BindServiceAdaptor()`: provides this adaptor to the context. Does
    /// nothing if it is already bound.
    pub fn bind_service_adaptor(&self) {
        if self.adaptor.borrow().is_some() {
            return;
        }
        let Some(context) = self.get_context() else {
            return;
        };
        let (pending_remote, pending_receiver) = pipe::<dyn CfmServiceAdaptor>(&self.queue);
        let receiver = pending_receiver.bind(Rc::new(AdaptorTarget {
            owner: self.self_ref.clone(),
        }));
        let interface_name = self.interface_name.clone();
        let weak = self.self_ref.clone();
        context.call(move |context| {
            context.provide_adaptor(
                interface_name,
                pending_remote,
                Box::new(move |success| {
                    if let Some(adaptor) = weak.upgrade() {
                        adaptor.on_adaptor_connect(success);
                    }
                }),
            );
        });
        drop(context);
        let weak = self.self_ref.clone();
        receiver.set_disconnect_handler(move || {
            if let Some(adaptor) = weak.upgrade() {
                adaptor.on_adaptor_disconnect();
            }
        });
        *self.adaptor.borrow_mut() = Some(receiver);
    }

    /// `GetService(interface_name, receiver_pipe, callback)`. The callback
    /// gets the success of the context. If no connection is available, the
    /// request is dropped and the callback does not run.
    ///
    /// The C++ template `GetService(mojo::Remote<Interface>&, callback)` is not
    /// here: `chromium-mojom` has no way to turn a typed pending receiver into
    /// a message pipe [`Handle`].
    pub fn get_service(
        &self,
        interface_name: &str,
        receiver_pipe: Handle,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(context) = self.get_context() else {
            return;
        };
        let interface_name = interface_name.to_string();
        context.call(move |context| {
            context.request_bind_service(interface_name, receiver_pipe, callback);
        });
    }

    /// `OnBindService`: passes the pipe on to the delegate.
    fn on_bind_service(&self, receiver_pipe: Handle) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_bind_service(receiver_pipe);
        }
    }

    /// `OnAdaptorConnect`. On failure the adaptor is reset, so that a later
    /// call can try again.
    fn on_adaptor_connect(&self, success: bool) {
        if !success {
            let adaptor = self.adaptor.borrow_mut().take();
            drop(adaptor);
        }
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_adaptor_connect(success);
        }
    }

    /// `OnAdaptorDisconnect`.
    fn on_adaptor_disconnect(&self) {
        let adaptor = self.adaptor.borrow_mut().take();
        drop(adaptor);
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_adaptor_disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    use chromium_base::task::{RunLoop, TaskQueue};
    use chromium_mojom::bindings::{Handle, Receiver, Remote};

    use super::{Delegate, ServiceAdaptor};
    use crate::chromebox_fakes::{FakeCfmServiceContext, FakeServiceConnection};
    use crate::chromebox_service_connection::{
        use_fake_service_connection_for_testing, CfmServiceAdaptor, CfmServiceContext,
        ServiceConnection,
    };

    type Callback = RefCell<Option<Box<dyn Fn()>>>;

    #[derive(Default)]
    struct FakeDelegate {
        connect_count: Cell<u32>,
        disconnect_count: Cell<u32>,
        bind_request_count: Cell<u32>,
        connect_callback: Callback,
        disconnect_callback: Callback,
        bind_service_callback: Callback,
    }

    fn run(callback: &Callback) {
        if let Some(callback) = callback.borrow().as_ref() {
            callback();
        }
    }

    impl Delegate for FakeDelegate {
        fn on_adaptor_connect(&self, _success: bool) {
            self.connect_count.set(self.connect_count.get() + 1);
            run(&self.connect_callback);
        }

        fn on_adaptor_disconnect(&self) {
            self.disconnect_count.set(self.disconnect_count.get() + 1);
            run(&self.disconnect_callback);
        }

        fn on_bind_service(&self, _receiver_pipe: Handle) {
            self.bind_request_count
                .set(self.bind_request_count.get() + 1);
            run(&self.bind_service_callback);
        }
    }

    #[test]
    fn bind_service_adaptor() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();

        // Intercept the connection to the context.
        let fake_context = Rc::new(FakeCfmServiceContext::default());
        let context_receiver: Rc<RefCell<Option<Receiver<dyn CfmServiceContext>>>> =
            Rc::new(RefCell::new(None));
        let connection = Rc::new(FakeServiceConnection::new(queue.clone()));
        connection.set_callback(Box::new({
            let fake_context = fake_context.clone();
            let context_receiver = context_receiver.clone();
            move |pending_receiver, _success| {
                *context_receiver.borrow_mut() = Some(pending_receiver.bind(fake_context));
            }
        }));
        let connection_dyn: Rc<dyn ServiceConnection> = connection.clone();
        use_fake_service_connection_for_testing(Some(&connection_dyn));

        // Fake out the next call to provide the adaptor.
        let adaptor_remote: Rc<RefCell<Option<Remote<dyn CfmServiceAdaptor>>>> =
            Rc::new(RefCell::new(None));
        fake_context.set_fake_provide_adaptor_callback(Box::new({
            let adaptor_remote = adaptor_remote.clone();
            move |_interface_name, pending_adaptor, callback| {
                *adaptor_remote.borrow_mut() = Some(pending_adaptor.bind());
                callback(true);
            }
        }));

        let delegate = Rc::new(FakeDelegate::default());
        *delegate.connect_callback.borrow_mut() = Some(Box::new({
            let adaptor_remote = adaptor_remote.clone();
            move || {
                // Force the call to the disconnect handler.
                let remote = adaptor_remote.borrow_mut().take();
                drop(remote);
            }
        }));
        *delegate.disconnect_callback.borrow_mut() = Some(Box::new(run_loop.quit_closure()));

        // Initiate the test.
        let delegate_dyn: Rc<dyn Delegate> = delegate.clone();
        let weak_delegate: Weak<dyn Delegate> = Rc::downgrade(&delegate_dyn);
        let adaptor = ServiceAdaptor::new("foo", weak_delegate, queue.clone(), || None);
        adaptor.bind_service_adaptor();

        assert!(run_loop.run(&queue));
        assert_eq!(delegate.connect_count.get(), 1);
        assert_eq!(delegate.disconnect_count.get(), 1);
    }

    // `GetService(interface_name, receiver_pipe, callback)`: the request goes to
    // the context with the name and the pipe, and the reply is passed on.
    #[test]
    fn get_service_passes_the_request_to_the_context() {
        let queue = TaskQueue::default();
        let fake_context = Rc::new(FakeCfmServiceContext::default());
        let connection = Rc::new(FakeServiceConnection::new(queue.clone()));
        connection.set_callback(Box::new({
            let fake_context = fake_context.clone();
            move |pending_receiver, _success| {
                // The receiver is kept alive by the test, as the C++ test does.
                let receiver = pending_receiver.bind(fake_context);
                std::mem::forget(receiver);
            }
        }));
        let connection_dyn: Rc<dyn ServiceConnection> = connection.clone();
        use_fake_service_connection_for_testing(Some(&connection_dyn));

        let requested: Rc<RefCell<Option<(String, Handle)>>> = Rc::new(RefCell::new(None));
        fake_context.set_fake_request_bind_service_callback(Box::new({
            let requested = requested.clone();
            move |interface_name, receiver_pipe, callback| {
                *requested.borrow_mut() = Some((interface_name, receiver_pipe));
                callback(true);
            }
        }));

        let delegate = Rc::new(FakeDelegate::default());
        let delegate_dyn: Rc<dyn Delegate> = delegate.clone();
        let adaptor =
            ServiceAdaptor::new("foo", Rc::downgrade(&delegate_dyn), queue.clone(), || None);
        let replies = Rc::new(Cell::new(None));
        let sink = replies.clone();
        adaptor.get_service(
            "bar",
            Handle(7),
            Box::new(move |success| sink.set(Some(success))),
        );
        queue.run_until_idle();

        let (interface_name, receiver_pipe) = requested
            .borrow_mut()
            .take()
            .expect("the context got the request");
        assert_eq!(interface_name, "bar");
        assert_eq!(receiver_pipe, Handle(7));
        assert_eq!(replies.get(), Some(true));
    }
}
