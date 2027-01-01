// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/webauthn/webauthn_request_registrar.h` and
//! `.cc`.
//!
//! `aura::Window` is not in the source tree, so a window is passed as an
//! `Rc<dyn Any>` handle. The C++ singleton is per thread here, and holds a
//! `Weak`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `GenerateRequestIdCallback`. Not thread-safe, as in the C++.
pub type GenerateRequestIdCallback = Rc<dyn Fn() -> Vec<u8>>;

/// `chromeos::webauthn::WebAuthnRequestRegistrar`: the pure virtual methods.
pub trait WebAuthnRequestRegistrar {
    /// Returns a callback that generates a request id for `window`.
    fn get_register_callback(&self, window: &Rc<dyn Any>) -> GenerateRequestIdCallback;
    /// Returns the window registered with `request_id`, or `None`.
    fn get_window_for_request_id(&self, request_id: &[u8]) -> Option<Rc<dyn Any>>;
}

thread_local! {
    /// `g_instance` of the C++ file.
    static INSTANCE: RefCell<Option<Weak<dyn WebAuthnRequestRegistrar>>> =
        const { RefCell::new(None) };
}

/// `WebAuthnRequestRegistrar::Get()`.
pub fn get() -> Option<Rc<dyn WebAuthnRequestRegistrar>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// Makes a registrar the instance that [`get`] returns, as the C++
/// constructor does. Dropping the guard ends it, as the C++ destructor does.
pub struct WebAuthnRequestRegistrarRegistration {
    registrar: Weak<dyn WebAuthnRequestRegistrar>,
}

impl WebAuthnRequestRegistrarRegistration {
    pub fn new(registrar: &Rc<dyn WebAuthnRequestRegistrar>) -> Self {
        INSTANCE.with(|instance| {
            debug_assert!(
                instance.borrow().is_none(),
                "a registrar is already registered"
            );
            *instance.borrow_mut() = Some(Rc::downgrade(registrar));
        });
        Self {
            registrar: Rc::downgrade(registrar),
        }
    }
}

impl Drop for WebAuthnRequestRegistrarRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| Weak::ptr_eq(current, &self.registrar));
            debug_assert!(is_this, "the registered registrar is not this one");
            *instance.borrow_mut() = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeRegistrar {
        counter: Cell<u8>,
    }

    impl WebAuthnRequestRegistrar for FakeRegistrar {
        fn get_register_callback(&self, _window: &Rc<dyn Any>) -> GenerateRequestIdCallback {
            Rc::new(|| vec![0x00, 0xff, 0x41])
        }
        fn get_window_for_request_id(&self, request_id: &[u8]) -> Option<Rc<dyn Any>> {
            self.counter.set(self.counter.get() + 1);
            (request_id == [0x00, 0xff, 0x41]).then(|| Rc::new(7_u32) as Rc<dyn Any>)
        }
    }

    #[test]
    fn get_is_empty_until_registered() {
        assert!(get().is_none());
        let registrar: Rc<dyn WebAuthnRequestRegistrar> = Rc::new(FakeRegistrar {
            counter: Cell::new(0),
        });
        {
            let _registration = WebAuthnRequestRegistrarRegistration::new(&registrar);
            let current = get();
            assert!(current.is_some_and(|current| Rc::ptr_eq(&current, &registrar)));
        }
        assert!(get().is_none());
    }

    #[test]
    fn request_ids_are_bytes_and_lookups_go_to_the_registrar() {
        let registrar = FakeRegistrar {
            counter: Cell::new(0),
        };
        let window: Rc<dyn Any> = Rc::new(1_u8);
        let callback = registrar.get_register_callback(&window);
        let id = callback();
        assert_eq!(id, vec![0x00, 0xff, 0x41]);
        assert!(registrar.get_window_for_request_id(&id).is_some());
        assert!(registrar.get_window_for_request_id(b"other").is_none());
        assert_eq!(registrar.counter.get(), 2);
    }
}
