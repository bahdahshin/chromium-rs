// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/ftl_echo_message_listener.h` and
//! `remoting/host/ftl_echo_message_listener.cc`.
//!
//! ## Differences from the C++
//!
//! - `LOG(WARNING)` and `HOST_LOG` are not ported.
//! - The echo payload is a proto `string`, which the generated type keeps as
//!   `String`. The C++ keeps the first 16 bytes of the payload. Here the cut is
//!   moved back to a character boundary when it would split a multi-byte
//!   character, so that the reply is still valid text. The payloads in the tests
//!   are ASCII, where both give the same result.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingEchoMessage, ChromotingMessage, ChromotingMessage_MessageOneof,
};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_s2::ftl_signal_strategy::FtlListener;

use crate::ftl_listener_host::FtlListenerHost;

/// `kMaxEchoMessageLength`: the longest payload that is echoed, in bytes.
const MAX_ECHO_MESSAGE_LENGTH: usize = 16;

/// The number of bytes of `text` to echo: at most `MAX_ECHO_MESSAGE_LENGTH`,
/// cut back to a character boundary.
fn echo_prefix_len(text: &str) -> usize {
    if text.len() <= MAX_ECHO_MESSAGE_LENGTH {
        return text.len();
    }
    let mut len = MAX_ECHO_MESSAGE_LENGTH;
    while !text.is_char_boundary(len) {
        len -= 1;
    }
    len
}

/// Echoes the echo messages that come from the owner of the machine.
///
/// The listener registers itself with the strategy when it is made, and
/// removes itself when it is dropped.
pub struct FtlEchoMessageListener<H: FtlListenerHost + 'static> {
    check_access_permission_callback: Box<dyn Fn(&str) -> bool>,
    ftl_signal_strategy: Rc<RefCell<H>>,
    // The registration, which is removed when the listener is dropped.
    registered: Weak<RefCell<dyn FtlListener>>,
}

impl<H: FtlListenerHost + 'static> FtlEchoMessageListener<H> {
    /// Makes the listener and registers it with `ftl_signal_strategy`. The
    /// strategy must outlive the listener; the listener keeps a handle to it.
    ///
    /// `check_access_permission_callback` gets the email of the sender, and
    /// returns true if the sender may receive the echo.
    pub fn new(
        check_access_permission_callback: Box<dyn Fn(&str) -> bool>,
        ftl_signal_strategy: Rc<RefCell<H>>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak: &Weak<RefCell<Self>>| {
            let registered: Weak<RefCell<dyn FtlListener>> = weak.clone();
            ftl_signal_strategy
                .borrow_mut()
                .add_ftl_listener(registered.clone());
            RefCell::new(Self {
                check_access_permission_callback,
                ftl_signal_strategy: Rc::clone(&ftl_signal_strategy),
                registered,
            })
        })
    }
}

impl<H: FtlListenerHost + 'static> Drop for FtlEchoMessageListener<H> {
    fn drop(&mut self) {
        self.ftl_signal_strategy
            .borrow_mut()
            .remove_ftl_listener(&self.registered);
    }
}

impl<H: FtlListenerHost + 'static> FtlListener for FtlEchoMessageListener<H> {
    fn on_incoming_ftl_message(
        &mut self,
        sender_address: &SignalingAddress,
        message: &ChromotingMessage,
    ) -> bool {
        if !message.has_echo() || !message.echo().has_message() {
            return false;
        }
        let Some(sender_email) = sender_address.get_ftl_sender_email() else {
            return false;
        };
        // Only respond to echo messages from the machine owner.
        if !(self.check_access_permission_callback)(&sender_email) {
            return false;
        }
        let request_message_payload = message.echo().message();
        let response_len = echo_prefix_len(request_message_payload);
        let response_message_payload = &request_message_payload[..response_len];
        let response_message = ChromotingMessage {
            message: Some(ChromotingMessage_MessageOneof::Echo(
                ChromotingEchoMessage {
                    message: Some(response_message_payload.to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        self.ftl_signal_strategy
            .borrow_mut()
            .send_ftl_message(sender_address, response_message);
        true
    }
}

#[cfg(test)]
mod tests;
