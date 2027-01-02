// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/chromebox_for_meetings/cpp/ash/service_connection_ash.cc`.
//!
//! On ash, there is no Chromebox for Meetings daemon. Each binding of the
//! `CfmServiceContext` is therefore closed at once, with the reason
//! `kServiceUnavailableCode` and the description `kServiceUnavailableMessage`.
//!
//! The base class `chromeos::cfm::ServiceConnection` is in no slice of this
//! tree, so the interface is the trait [`ServiceConnection`] here. The mojo
//! receiver is the trait [`PendingCfmServiceContextReceiver`], whose one call
//! is `ResetWithReason`.
//!
//! Differences from the C++: the C++ `NoDestructor` singleton is a `static` here,
//! since the implementation has no state.

/// `mojom::DisconnectReason::kServiceUnavailableCode` of
/// `chromeos/services/chromebox_for_meetings/public/mojom/cfm_service_manager.mojom`.
pub const SERVICE_UNAVAILABLE_CODE: u32 = 1;

/// `mojom::DisconnectReason::kServiceUnavailableMessage` of the same mojom.
pub const SERVICE_UNAVAILABLE_MESSAGE: &str = "Hotline Disabled";

/// The receiver of the `CfmServiceContext`, for the one call that this
/// implementation makes on it.
pub trait PendingCfmServiceContextReceiver {
    /// `ResetWithReason`: closes the pipe with the reason and the description.
    fn reset_with_reason(self: Box<Self>, reason: u32, description: String);
}

/// `chromeos::cfm::ServiceConnection`.
pub trait ServiceConnection {
    /// `BindServiceContext`: binds a `CfmServiceContext` receiver to this
    /// connection, which forwards the requests to the daemon.
    fn bind_service_context(&self, receiver: Box<dyn PendingCfmServiceContextReceiver>);
}

/// `ash::cfm::ServiceConnectionAshImpl`.
pub struct ServiceConnectionAshImpl;

impl ServiceConnection for ServiceConnectionAshImpl {
    /// `BindServiceContext`: closes the receiver, since no daemon is there.
    fn bind_service_context(&self, receiver: Box<dyn PendingCfmServiceContextReceiver>) {
        receiver.reset_with_reason(
            SERVICE_UNAVAILABLE_CODE,
            SERVICE_UNAVAILABLE_MESSAGE.to_owned(),
        );
    }
}

static SERVICE_CONNECTION: ServiceConnectionAshImpl = ServiceConnectionAshImpl;

/// `ServiceConnection::GetInstanceForCurrentPlatform`: the connection of ash,
/// the same one on every call.
pub fn get_instance_for_current_platform() -> &'static dyn ServiceConnection {
    &SERVICE_CONNECTION
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records the reason and the description that the receiver is reset with.
    struct FakeReceiver {
        reset: Rc<RefCell<Option<(u32, String)>>>,
    }

    impl PendingCfmServiceContextReceiver for FakeReceiver {
        fn reset_with_reason(self: Box<Self>, reason: u32, description: String) {
            *self.reset.borrow_mut() = Some((reason, description));
        }
    }

    #[test]
    fn bind_service_context_closes_the_receiver_as_unavailable() {
        let reset = Rc::new(RefCell::new(None));
        let receiver = Box::new(FakeReceiver {
            reset: Rc::clone(&reset),
        });
        get_instance_for_current_platform().bind_service_context(receiver);
        assert_eq!(
            Some((1, "Hotline Disabled".to_owned())),
            reset.borrow().clone()
        );
    }

    #[test]
    fn the_constants_are_the_mojom_values() {
        assert_eq!(1, SERVICE_UNAVAILABLE_CODE);
        assert_eq!("Hotline Disabled", SERVICE_UNAVAILABLE_MESSAGE);
    }

    #[test]
    fn the_instance_is_the_same_on_every_call() {
        let first = get_instance_for_current_platform() as *const dyn ServiceConnection;
        let second = get_instance_for_current_platform() as *const dyn ServiceConnection;
        assert!(std::ptr::addr_eq(first, second));
    }
}
