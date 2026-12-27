// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/security_key/security_key_auth_handler.h` and `.cc`.
//!
//! The C++ class is an interface. Its implementations, the Mojo handler and the
//! POSIX handler, are not in any crate. [`create`] takes their constructors as
//! parameters, so its own logic is complete.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::remoting::host::mojom::remote_security_key::SecurityKeyForwarder;

/// Sends a security key extension message to the client. The arguments are the
/// connection ID and the data. This is `SecurityKeyAuthHandler::SendMessageCallback`.
pub type SendMessageCallback = Rc<dyn Fn(i32, &[u8])>;

/// Makes the handler that the tests use instead of the platform handler. This
/// is `SecurityKeyAuthHandler::CreateHandlerCallbackForTesting`.
pub type CreateHandlerCallbackForTesting = Rc<dyn Fn() -> Box<dyn SecurityKeyAuthHandler>>;

static USE_MOJO_HANDLER: AtomicBool = AtomicBool::new(false);

thread_local! {
    // `GetTestingCallback()` in C++. It is kept per thread, since the tests run
    // on several threads.
    static CREATE_HANDLER_CALLBACK_FOR_TESTING: RefCell<Option<CreateHandlerCallbackForTesting>> =
        const { RefCell::new(None) };
}

/// `SecurityKeyAuthHandler::set_use_mojo_handler()`: selects the Mojo handler
/// instead of the platform handler, for the handlers that [`create`] makes.
pub fn set_use_mojo_handler(use_mojo_handler: bool) {
    USE_MOJO_HANDLER.store(use_mojo_handler, Ordering::SeqCst);
}

/// `SecurityKeyAuthHandler::Create()`. The testing callback is used if one is
/// set. Otherwise the Mojo handler is made if [`set_use_mojo_handler`] selected
/// it, and the POSIX handler is made in the other case.
///
/// The C++ classes `SecurityKeyAuthHandlerMojo` and
/// `SecurityKeyAuthHandlerPosix` are in no crate, so the caller passes their
/// constructors as `make_mojo_handler` and `make_posix_handler`. The C++ on
/// other systems than POSIX makes no handler and returns null. That branch is
/// not ported, since this port is for Linux.
pub fn create(
    make_mojo_handler: &dyn Fn() -> Box<dyn SecurityKeyAuthHandler>,
    make_posix_handler: &dyn Fn() -> Box<dyn SecurityKeyAuthHandler>,
) -> Box<dyn SecurityKeyAuthHandler> {
    if let Some(callback) = get_testing_callback() {
        return callback();
    }
    if USE_MOJO_HANDLER.load(Ordering::SeqCst) {
        make_mojo_handler()
    } else {
        make_posix_handler()
    }
}

/// `SecurityKeyAuthHandler::SetCreateHandlerCallbackForTesting()`. `None` is a
/// null callback in C++.
pub fn set_create_handler_callback_for_testing(callback: Option<CreateHandlerCallbackForTesting>) {
    CREATE_HANDLER_CALLBACK_FOR_TESTING.with(|slot| *slot.borrow_mut() = callback);
}

/// Returns the callback that [`set_create_handler_callback_for_testing`] set
/// for this thread.
pub fn get_testing_callback() -> Option<CreateHandlerCallbackForTesting> {
    CREATE_HANDLER_CALLBACK_FOR_TESTING.with(|slot| slot.borrow().clone())
}

/// Handles the security key requests of the client.
pub trait SecurityKeyAuthHandler {
    /// Binds a `SecurityKeyForwarder` receiver for the security key requests.
    /// The base class does not implement it, and the receiver is dropped.
    fn bind_security_key_forwarder(&mut self, receiver: PendingReceiver<dyn SecurityKeyForwarder>) {
        drop(receiver);
    }

    /// Sets the callback that sends messages to the client, for the client
    /// that `client_id` identifies. The C++ uses the `this` pointer of the
    /// transport as that identifier.
    fn set_send_message_callback(&mut self, callback: SendMessageCallback, client_id: *const ());

    /// Clears the callback if the registered `client_id` is the caller.
    fn clear_send_message_callback(&mut self, client_id: *const ());

    /// Returns a weak pointer to this handler. An implementation stores its own
    /// `Weak`, made when it is created in an `Rc`.
    fn get_weak_ptr(&self) -> Weak<dyn SecurityKeyAuthHandler>;

    /// Creates the platform-specific connection that handles the security key
    /// requests.
    fn create_security_key_connection(&mut self);

    /// Returns whether `security_key_connection_id` is a valid connection.
    fn is_valid_connection_id(&self, security_key_connection_id: i32) -> bool;

    /// Sends the security key response from the client to the local security
    /// key agent.
    fn send_client_response(&mut self, security_key_connection_id: i32, response: &[u8]);

    /// Closes the key connection that `security_key_connection_id` represents.
    fn send_error_and_close_connection(&mut self, security_key_connection_id: i32);

    /// Returns the number of active security key connections.
    fn get_active_connection_count_for_test(&self) -> usize;

    /// Sets the timeout that is used when waiting for a security key response.
    fn set_request_timeout_for_test(&mut self, timeout: Duration);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handler whose active connection count is the value it was made with,
    /// so that a test can tell which constructor made it.
    struct FakeHandler {
        count: usize,
    }

    impl SecurityKeyAuthHandler for FakeHandler {
        fn set_send_message_callback(
            &mut self,
            _callback: SendMessageCallback,
            _client_id: *const (),
        ) {
        }
        fn clear_send_message_callback(&mut self, _client_id: *const ()) {}
        fn get_weak_ptr(&self) -> Weak<dyn SecurityKeyAuthHandler> {
            // The fake is never shared, so the weak pointer never upgrades.
            Weak::<Self>::new()
        }
        fn create_security_key_connection(&mut self) {}
        fn is_valid_connection_id(&self, _security_key_connection_id: i32) -> bool {
            false
        }
        fn send_client_response(&mut self, _security_key_connection_id: i32, _response: &[u8]) {}
        fn send_error_and_close_connection(&mut self, _security_key_connection_id: i32) {}
        fn get_active_connection_count_for_test(&self) -> usize {
            self.count
        }
        fn set_request_timeout_for_test(&mut self, _timeout: Duration) {}
    }

    fn make_mojo() -> Box<dyn SecurityKeyAuthHandler> {
        Box::new(FakeHandler { count: 1 })
    }

    fn make_posix() -> Box<dyn SecurityKeyAuthHandler> {
        Box::new(FakeHandler { count: 2 })
    }

    #[test]
    fn create_makes_the_selected_handler() {
        set_create_handler_callback_for_testing(None);
        set_use_mojo_handler(false);
        assert_eq!(
            create(&make_mojo, &make_posix).get_active_connection_count_for_test(),
            2
        );
        set_use_mojo_handler(true);
        assert_eq!(
            create(&make_mojo, &make_posix).get_active_connection_count_for_test(),
            1
        );
        set_use_mojo_handler(false);
    }

    #[test]
    fn testing_callback_is_used_by_create_and_can_be_cleared() {
        assert!(get_testing_callback().is_none());
        set_create_handler_callback_for_testing(Some(Rc::new(
            || -> Box<dyn SecurityKeyAuthHandler> { Box::new(FakeHandler { count: 3 }) },
        )));
        assert!(get_testing_callback().is_some());
        assert_eq!(
            create(&make_mojo, &make_posix).get_active_connection_count_for_test(),
            3
        );
        set_create_handler_callback_for_testing(None);
        assert!(get_testing_callback().is_none());
    }
}
