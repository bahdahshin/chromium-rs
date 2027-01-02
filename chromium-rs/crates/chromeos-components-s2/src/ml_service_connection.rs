// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/machine_learning/public/cpp/service_connection.h`
//! and `.cc`.
//!
//! The real connection is made in `service_connection_ash.cc` and
//! `service_connection_lacros.cc`, which are not in this slice. So
//! [`get_instance`] takes the constructor of the real instance as a
//! parameter, as `CreateRealInstance()` is called in the C++. The test
//! override is per thread and holds a `Weak`, as the C++ does not own it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::MachineLearningService;

/// `machine_learning::ServiceConnection`: the pure virtual methods.
pub trait ServiceConnection {
    /// Gets the primordial top-level machine learning service interface. It
    /// must be called on the sequence that the instance is created on.
    fn get_machine_learning_service(&self) -> &dyn MachineLearningService;
    /// Binds the receiver to a clone of the primordial top-level interface.
    /// May be called from any sequence.
    fn bind_machine_learning_service(&self, receiver: PendingReceiver<dyn MachineLearningService>);
    /// Called once at startup, on the sequence that owns the Mojo connection.
    fn initialize(&self);
}

thread_local! {
    /// The `g_fake_service_connection_for_testing` of the C++ file.
    static FAKE_FOR_TESTING: RefCell<Option<Weak<dyn ServiceConnection>>> =
        const { RefCell::new(None) };
}

/// `ServiceConnection::GetInstance()`: the test fake if one has been set,
/// else the result of `create_real_instance`.
pub fn get_instance(
    create_real_instance: impl FnOnce() -> Option<Rc<dyn ServiceConnection>>,
) -> Option<Rc<dyn ServiceConnection>> {
    let fake = FAKE_FOR_TESTING.with(|fake| fake.borrow().as_ref().and_then(Weak::upgrade));
    fake.or_else(create_real_instance)
}

/// `ServiceConnection::UseFakeServiceConnectionForTesting`. The fake is not
/// owned: the caller keeps it alive, and `None` removes the override.
pub fn use_fake_service_connection_for_testing(fake: Option<&Rc<dyn ServiceConnection>>) {
    FAKE_FOR_TESTING.with(|slot| *slot.borrow_mut() = fake.map(Rc::downgrade));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoopConnection;

    impl ServiceConnection for NoopConnection {
        fn get_machine_learning_service(&self) -> &dyn MachineLearningService {
            unreachable!("not used by these tests")
        }
        fn bind_machine_learning_service(
            &self,
            _receiver: PendingReceiver<dyn MachineLearningService>,
        ) {
        }
        fn initialize(&self) {}
    }

    #[test]
    fn real_instance_is_used_without_a_fake() {
        let real: Rc<dyn ServiceConnection> = Rc::new(NoopConnection);
        let got = get_instance(|| Some(real.clone()));
        assert!(got.is_some_and(|got| Rc::ptr_eq(&got, &real)));
    }

    #[test]
    fn fake_overrides_the_real_instance_until_removed() {
        let fake: Rc<dyn ServiceConnection> = Rc::new(NoopConnection);
        let real: Rc<dyn ServiceConnection> = Rc::new(NoopConnection);
        use_fake_service_connection_for_testing(Some(&fake));
        let got = get_instance(|| Some(real.clone()));
        assert!(got.is_some_and(|got| Rc::ptr_eq(&got, &fake)));
        use_fake_service_connection_for_testing(None);
        let got = get_instance(|| Some(real.clone()));
        assert!(got.is_some_and(|got| Rc::ptr_eq(&got, &real)));
    }
}
