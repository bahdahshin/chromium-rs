// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/fido_discovery_base.h` and `.cc`.
//!
//! `FidoAuthenticator` is not in any crate yet, so the authenticator type is a
//! type parameter `A`. The C++ raw pointers to authenticators become `Rc<A>`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;

/// `FidoDiscoveryBase::Observer`. `discovery_started` has an empty default, as
/// in the C++ code. The other two methods are required.
pub trait FidoDiscoveryObserver<A: ?Sized + 'static> {
    /// `DiscoveryStarted(discovery, success, authenticators)`. It is never
    /// called synchronously from `start`.
    fn discovery_started(
        &self,
        _discovery: &dyn FidoDiscovery<A>,
        _success: bool,
        _authenticators: Vec<Rc<A>>,
    ) {
    }

    /// `AuthenticatorAdded(discovery, authenticator)`: a device found after
    /// the start.
    fn authenticator_added(&self, discovery: &dyn FidoDiscovery<A>, authenticator: Rc<A>);

    /// `AuthenticatorRemoved(discovery, authenticator)`.
    fn authenticator_removed(&self, discovery: &dyn FidoDiscovery<A>, authenticator: Rc<A>);
}

/// `EventStream<T>`: an unbuffered pipe. The callback returned by [`new`] can
/// be kept, and the stream is connected to a receiver later. Events written
/// before a receiver is connected, or after the stream is dropped, are
/// dropped.
///
/// [`new`]: EventStream::new
pub struct EventStream<T: 'static> {
    inner: Rc<EventStreamInner<T>>,
}

/// The state that the callback and the stream share.
/// A callback that receives events of type `T`.
type Callback<T> = Rc<dyn Fn(T)>;

struct EventStreamInner<T: 'static> {
    /// `connection_`.
    connection: RefCell<Option<Callback<T>>>,
}

impl<T: 'static> EventStream<T> {
    /// `EventStream<T>::New()`: returns the callback for writing events, and
    /// the stream that can be connected to receive them. The callback may
    /// outlive the stream.
    pub fn new() -> (Rc<dyn Fn(T)>, Self) {
        let inner = Rc::new(EventStreamInner {
            connection: RefCell::new(None),
        });
        let weak: Weak<EventStreamInner<T>> = Rc::downgrade(&inner);
        let callback: Rc<dyn Fn(T)> = Rc::new(move |event: T| {
            if let Some(inner) = weak.upgrade() {
                Self::transmit(&inner, event);
            }
        });
        (callback, Self { inner })
    }

    /// `Connect(connection)`: the receiver for the events. A later connect
    /// replaces the earlier one.
    pub fn connect(&self, connection: Rc<dyn Fn(T)>) {
        *self.inner.connection.borrow_mut() = Some(connection);
    }

    /// `Transmit(t)`: runs the connection, if any. The borrow is released
    /// before the connection runs, so the connection may connect again.
    fn transmit(inner: &EventStreamInner<T>, event: T) {
        let connection = inner.connection.borrow().clone();
        if let Some(connection) = connection {
            connection(event);
        }
    }
}

/// `FidoDiscoveryBase`: the state that every discovery has.
pub struct FidoDiscoveryBase<A: ?Sized + 'static> {
    /// `transport_`.
    transport: FidoTransportProtocol,
    /// `observer_`. Not owned, as with the C++ raw pointer.
    observer: RefCell<Option<Weak<dyn FidoDiscoveryObserver<A>>>>,
}

impl<A: ?Sized + 'static> FidoDiscoveryBase<A> {
    /// `FidoDiscoveryBase(transport)`.
    pub fn new(transport: FidoTransportProtocol) -> Self {
        Self {
            transport,
            observer: RefCell::new(None),
        }
    }

    /// `observer()`. A dropped observer reads as no observer.
    pub fn observer(&self) -> Option<Rc<dyn FidoDiscoveryObserver<A>>> {
        self.observer.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `set_observer(observer)`. Only one observer is supported.
    ///
    /// # Panics in debug builds
    ///
    /// When an observer is set while another one is set, as the C++ `DCHECK`
    /// does.
    pub fn set_observer(&self, observer: Option<&Rc<dyn FidoDiscoveryObserver<A>>>) {
        debug_assert!(
            observer.is_none() || self.observer().is_none(),
            "Only one observer is supported."
        );
        *self.observer.borrow_mut() = observer.map(Rc::downgrade);
    }

    /// `transport()`.
    pub fn transport(&self) -> FidoTransportProtocol {
        self.transport
    }
}

/// `FidoDiscoveryBase`'s pure virtual and virtual methods. A discovery
/// implements `start`, and may override `stop`.
pub trait FidoDiscovery<A: ?Sized + 'static> {
    /// The base state of the discovery.
    fn base(&self) -> &FidoDiscoveryBase<A>;

    /// `Start()`: starts the discovery. The observer must have been set. It
    /// calls `discovery_started` asynchronously.
    fn start(&self);

    /// `Stop()`: stops discovering new devices. The base implementation does
    /// nothing.
    fn stop(&self) {}
}
