// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_http_transaction_factory_override.h`
//! and `net/url_request/url_request_http_transaction_factory_override.cc`.
//!
//! The C++ handle is a `base::RefCounted` object, so it is an `Rc` here. The
//! C++ `HttpTransactionFactoryOverride` is a `base::SupportsUserData::Data`
//! attached to a `URLRequest`. The Rust `URLRequest` does not have user data
//! yet, so the attachment is written against the [`UserDataStore`] trait,
//! which the request port implements.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The user data of a request: `base::SupportsUserData`, the store of values
/// by key. A value is stored under a `TypeId` key, which takes the place of
/// the C++ `kKey` address.
pub trait UserDataStore {
    /// `SetUserData(key, data)`: stores `data` under `key`, replacing any
    /// value there.
    fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>);

    /// `GetUserData(key)`: the value stored under `key`, if any.
    fn get_user_data(&self, key: TypeId) -> Option<&dyn Any>;
}

/// The part of [`HttpTransactionFactoryHandle`] that does not depend on the
/// factory type. The override stores the handle in this form.
pub trait HttpTransactionFactoryHandleBase: Any {
    /// `disables_network_quality_estimation()`.
    fn disables_network_quality_estimation(&self) -> bool;
    /// The handle itself, to downcast it to its factory type.
    fn as_any(&self) -> &dyn Any;
}

/// A ref-counted handle to an `HttpTransactionFactory`. It is stored both by
/// the owner of the factory and by the [`HttpTransactionFactoryOverride`] on
/// each request. The handle is cleared (the factory set to nothing) when the
/// owner destroys the session.
///
/// Because a request consults the override only when it creates a new
/// transaction, clearing it affects *subsequent* transaction creations on an
/// in-flight request, which fall back to the default factory. A transaction
/// that already exists keeps running on the session it was created from.
///
/// The factory is held as a `Weak` pointer, because the owner keeps it alive
/// and the handle must not keep it alive.
pub struct HttpTransactionFactoryHandle<F: ?Sized + 'static> {
    /// `factory_`. `None` after [`Self::reset`].
    factory: RefCell<Option<Weak<RefCell<F>>>>,
    /// `destruction_callback_`: the guard that keeps the owner alive while any
    /// handle reference exists. It runs when the handle is dropped.
    destruction_callback: Option<Box<dyn FnOnce()>>,
    /// `disables_network_quality_estimation_`: set when the factory simulates
    /// network conditions, so that its requests do not feed the estimator.
    disables_network_quality_estimation: bool,
}

impl<F: ?Sized + 'static> HttpTransactionFactoryHandle<F> {
    /// Creates a handle for `factory`. `destruction_callback` is run when the
    /// last reference to the handle is released, and may be `None`.
    pub fn new(
        factory: Weak<RefCell<F>>,
        destruction_callback: Option<Box<dyn FnOnce()>>,
        disables_network_quality_estimation: bool,
    ) -> Self {
        Self {
            factory: RefCell::new(Some(factory)),
            destruction_callback,
            disables_network_quality_estimation,
        }
    }

    /// `factory()`: the factory, or `None` after a reset or when the factory
    /// is gone.
    pub fn factory(&self) -> Option<Rc<RefCell<F>>> {
        self.factory.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `disables_network_quality_estimation()`.
    pub fn disables_network_quality_estimation(&self) -> bool {
        self.disables_network_quality_estimation
    }

    /// `Reset()`: the next transaction an in-flight request creates sees no
    /// factory and falls back to the default one. The `destruction_callback`
    /// is deliberately not released here: requests that already created a
    /// transaction still use the owner's session. The callback is released
    /// when the last handle reference goes away.
    pub fn reset(&self) {
        *self.factory.borrow_mut() = None;
    }
}

impl<F: ?Sized + 'static> Drop for HttpTransactionFactoryHandle<F> {
    fn drop(&mut self) {
        // Clear the factory before running the callback, because the callback
        // typically releases the last reference to the factory's owner.
        *self.factory.borrow_mut() = None;
        if let Some(callback) = self.destruction_callback.take() {
            callback();
        }
    }
}

impl<F: ?Sized + 'static> HttpTransactionFactoryHandleBase for HttpTransactionFactoryHandle<F> {
    fn disables_network_quality_estimation(&self) -> bool {
        HttpTransactionFactoryHandle::disables_network_quality_estimation(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Attaches an alternate `HttpTransactionFactory` to a request. When present,
/// the request uses this factory instead of the context's default factory to
/// create the HTTP transaction. This routes a request to an isolated
/// `HttpNetworkSession`.
pub struct HttpTransactionFactoryOverride {
    handle: Rc<dyn HttpTransactionFactoryHandleBase>,
}

impl HttpTransactionFactoryOverride {
    /// `HttpTransactionFactoryOverride(handle)`.
    pub fn new(handle: Rc<dyn HttpTransactionFactoryHandleBase>) -> Self {
        Self { handle }
    }

    /// `Set(request, handle)`: attaches the override to `request`.
    pub fn set(request: &mut dyn UserDataStore, handle: Rc<dyn HttpTransactionFactoryHandleBase>) {
        request.set_user_data(
            TypeId::of::<HttpTransactionFactoryOverride>(),
            Box::new(HttpTransactionFactoryOverride::new(handle)),
        );
    }

    /// `factory()` of the override, for the factory type `F`. `None` if the
    /// session was destroyed, or if the handle holds a different type.
    pub fn factory<F: ?Sized + 'static>(&self) -> Option<Rc<RefCell<F>>> {
        self.handle
            .as_any()
            .downcast_ref::<HttpTransactionFactoryHandle<F>>()
            .and_then(HttpTransactionFactoryHandle::factory)
    }

    /// `Get(request)`: the factory of type `F` of `request`, or `None` if not
    /// set or if the session is gone.
    pub fn get<F: ?Sized + 'static>(request: &dyn UserDataStore) -> Option<Rc<RefCell<F>>> {
        Self::of_request(request).and_then(|overridden| overridden.factory::<F>())
    }

    /// `DisablesNetworkQualityEstimation(request)`: true if an override is
    /// attached to `request` whose handle disables network quality estimation.
    /// Unlike [`Self::get`], this stays true after the handle is reset.
    pub fn disables_network_quality_estimation(request: &dyn UserDataStore) -> bool {
        Self::of_request(request)
            .is_some_and(|overridden| overridden.handle.disables_network_quality_estimation())
    }

    /// The override attached to `request`, if any.
    fn of_request(request: &dyn UserDataStore) -> Option<&HttpTransactionFactoryOverride> {
        request
            .get_user_data(TypeId::of::<HttpTransactionFactoryOverride>())
            .and_then(|data| data.downcast_ref::<HttpTransactionFactoryOverride>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashMap;

    /// A request with user data, for the tests.
    #[derive(Default)]
    struct TestRequest {
        data: HashMap<TypeId, Box<dyn Any>>,
    }

    impl UserDataStore for TestRequest {
        fn set_user_data(&mut self, key: TypeId, data: Box<dyn Any>) {
            self.data.insert(key, data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<&dyn Any> {
            self.data.get(&key).map(|value| value.as_ref())
        }
    }

    /// A factory type for the tests.
    struct FakeFactory {
        id: i32,
    }

    /// A factory type that is not the one the handles use.
    struct OtherFactory;

    fn handle_for(
        factory: &Rc<RefCell<FakeFactory>>,
        disables: bool,
    ) -> Rc<HttpTransactionFactoryHandle<FakeFactory>> {
        Rc::new(HttpTransactionFactoryHandle::new(
            Rc::downgrade(factory),
            None,
            disables,
        ))
    }

    #[test]
    fn request_without_override_has_no_factory() {
        let request = TestRequest::default();
        assert!(HttpTransactionFactoryOverride::get::<FakeFactory>(&request).is_none());
        assert!(!HttpTransactionFactoryOverride::disables_network_quality_estimation(&request));
    }

    #[test]
    fn set_and_get_returns_the_factory() {
        let factory = Rc::new(RefCell::new(FakeFactory { id: 7 }));
        let handle = handle_for(&factory, false);
        let mut request = TestRequest::default();
        HttpTransactionFactoryOverride::set(&mut request, handle);
        let got = HttpTransactionFactoryOverride::get::<FakeFactory>(&request);
        assert_eq!(got.map(|f| f.borrow().id), Some(7));
        assert!(!HttpTransactionFactoryOverride::disables_network_quality_estimation(&request));
    }

    #[test]
    fn get_with_another_factory_type_is_none() {
        let factory = Rc::new(RefCell::new(FakeFactory { id: 1 }));
        let mut request = TestRequest::default();
        HttpTransactionFactoryOverride::set(&mut request, handle_for(&factory, false));
        assert!(HttpTransactionFactoryOverride::get::<OtherFactory>(&request).is_none());
    }

    #[test]
    fn reset_clears_the_factory_but_keeps_the_disable_flag() {
        let factory = Rc::new(RefCell::new(FakeFactory { id: 2 }));
        let handle = handle_for(&factory, true);
        let mut request = TestRequest::default();
        HttpTransactionFactoryOverride::set(&mut request, handle.clone());
        handle.reset();
        assert!(HttpTransactionFactoryOverride::get::<FakeFactory>(&request).is_none());
        assert!(HttpTransactionFactoryOverride::disables_network_quality_estimation(&request));
    }

    #[test]
    fn factory_gone_gives_none() {
        let factory = Rc::new(RefCell::new(FakeFactory { id: 3 }));
        let handle = handle_for(&factory, false);
        let mut request = TestRequest::default();
        HttpTransactionFactoryOverride::set(&mut request, handle);
        drop(factory);
        assert!(HttpTransactionFactoryOverride::get::<FakeFactory>(&request).is_none());
    }

    #[test]
    fn destruction_callback_runs_when_last_reference_is_released() {
        let factory = Rc::new(RefCell::new(FakeFactory { id: 4 }));
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = ran.clone();
        let handle = Rc::new(HttpTransactionFactoryHandle::new(
            Rc::downgrade(&factory),
            Some(Box::new(move || ran_in_callback.set(true))),
            false,
        ));
        let mut request = TestRequest::default();
        HttpTransactionFactoryOverride::set(&mut request, handle.clone());
        drop(handle);
        assert!(!ran.get(), "the request still holds the handle");
        request.data.clear();
        assert!(ran.get());
    }

    #[test]
    fn reset_does_not_run_the_destruction_callback() {
        let factory = Rc::new(RefCell::new(FakeFactory { id: 5 }));
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = ran.clone();
        let handle = HttpTransactionFactoryHandle::new(
            Rc::downgrade(&factory),
            Some(Box::new(move || ran_in_callback.set(true))),
            false,
        );
        handle.reset();
        assert!(!ran.get());
        assert!(handle.factory().is_none());
    }
}
