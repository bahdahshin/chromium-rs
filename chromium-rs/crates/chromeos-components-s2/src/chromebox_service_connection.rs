// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/chromebox_for_meetings/public/cpp/
//! service_connection.h` and `.cc`.
//!
//! The `chromeos.cfm.mojom.CfmServiceContext` and `CfmServiceAdaptor`
//! interfaces are generated from `cfm_service_manager.mojom`, which no crate
//! has. [`CfmServiceContext`] and [`CfmServiceAdaptor`] hold the calls of
//! those interfaces that this crate makes. Their receivers and remotes are
//! `PendingReceiver` and `Remote` of `chromium-mojom`, and a raw message pipe
//! is a [`Handle`]. The platform implementations are in
//! `service_connection_ash.cc` and `service_connection_lacros.cc`, which are
//! not in this slice, so [`get_instance`] takes them as a parameter.
//!
//! `ResetWithReason` of the C++ default implementation is not in
//! `chromium-mojom`: the receiver is dropped, which closes the pipe without a
//! disconnect reason.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{Handle, PendingReceiver, PendingRemote};

/// `chromeos::cfm::mojom::CfmServiceContext`: the calls that this crate makes.
pub trait CfmServiceContext {
    /// `ProvideAdaptor`. Replies with `success`.
    fn provide_adaptor(
        &self,
        interface_name: String,
        adaptor_remote: PendingRemote<dyn CfmServiceAdaptor>,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `RequestBindService`. Replies with `success`.
    fn request_bind_service(
        &self,
        interface_name: String,
        receiver_pipe: Handle,
        callback: Box<dyn FnOnce(bool)>,
    );
}

/// `chromeos::cfm::mojom::CfmServiceAdaptor`: the calls that the context makes.
pub trait CfmServiceAdaptor {
    /// `OnBindService`: a bind request for the adaptor's interface.
    fn on_bind_service(&self, receiver_pipe: Handle);
}

/// `cfm::ServiceConnection`.
pub trait ServiceConnection {
    /// Binds a `CfmServiceContext` receiver to the implementation.
    fn bind_service_context(&self, receiver: PendingReceiver<dyn CfmServiceContext>);

    /// Binds a receiver that may only request allowlisted services. The
    /// default implementation closes the receiver, which the C++ does with a
    /// "service unavailable" reason.
    fn bind_restricted_service_context(&self, receiver: PendingReceiver<dyn CfmServiceContext>) {
        drop(receiver);
    }
}

thread_local! {
    /// The `g_fake_service_connection_for_testing` of the C++ file.
    static FAKE_FOR_TESTING: RefCell<Option<Weak<dyn ServiceConnection>>> =
        const { RefCell::new(None) };
}

/// `ServiceConnection::GetInstance()`: the test fake if one has been set,
/// else the result of `get_instance_for_current_platform`.
pub fn get_instance(
    get_instance_for_current_platform: impl FnOnce() -> Option<Rc<dyn ServiceConnection>>,
) -> Option<Rc<dyn ServiceConnection>> {
    let fake = FAKE_FOR_TESTING.with(|fake| fake.borrow().as_ref().and_then(Weak::upgrade));
    fake.or_else(get_instance_for_current_platform)
}

/// `ServiceConnection::UseFakeServiceConnectionForTesting`. The fake is not
/// owned; `None` removes the override.
pub fn use_fake_service_connection_for_testing(fake: Option<&Rc<dyn ServiceConnection>>) {
    FAKE_FOR_TESTING.with(|slot| *slot.borrow_mut() = fake.map(Rc::downgrade));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::{RunLoop, TaskQueue};
    use chromium_mojom::bindings::pipe;

    use super::*;
    use crate::chromebox_fakes::FakeServiceConnection;

    struct NoopConnection;

    impl ServiceConnection for NoopConnection {
        fn bind_service_context(&self, _receiver: PendingReceiver<dyn CfmServiceContext>) {}
    }

    #[test]
    fn fake_overrides_the_platform_instance() {
        let fake: Rc<dyn ServiceConnection> = Rc::new(NoopConnection);
        let platform: Rc<dyn ServiceConnection> = Rc::new(NoopConnection);
        use_fake_service_connection_for_testing(Some(&fake));
        let got = get_instance(|| Some(platform.clone()));
        assert!(got.is_some_and(|got| Rc::ptr_eq(&got, &fake)));
        use_fake_service_connection_for_testing(None);
        let got = get_instance(|| Some(platform.clone()));
        assert!(got.is_some_and(|got| Rc::ptr_eq(&got, &platform)));
    }

    #[test]
    fn fake_bind_service_context() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        let fake = Rc::new(FakeServiceConnection::new(queue.clone()));
        let fake_dyn: Rc<dyn ServiceConnection> = fake.clone();
        use_fake_service_connection_for_testing(Some(&fake_dyn));

        let test_success = Rc::new(Cell::new(false));
        fake.set_callback(Box::new({
            let test_success = test_success.clone();
            let quit = run_loop.quit_closure();
            move |_receiver, success| {
                test_success.set(success);
                quit();
            }
        }));

        let (pending_remote, pending_receiver) = pipe::<dyn CfmServiceContext>(&queue);
        // The remote is bound by the pair; the receiver is passed to the fake.
        let _remote = pending_remote.bind();
        let connection = get_instance(|| None).expect("the fake is set");
        connection.bind_service_context(pending_receiver);

        assert!(run_loop.run(&queue));
        assert!(test_success.get());
    }
}
