// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls that the FTL listeners of this crate make on `FtlSignalStrategy`.
//!
//! The C++ listeners hold a `FtlSignalStrategy*` and call three methods on it.
//! Here those calls are the trait [`FtlListenerHost`], so that the tests can use
//! a fake in place of `MockFtlSignalStrategy`. `FtlSignalStrategy` implements it
//! by forwarding to its own methods.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::ftl::v1::chromoting_message::ChromotingMessage;
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_s2::ftl_signal_strategy::{FtlListener, FtlSignalStrategy};

/// The methods of `FtlSignalStrategy` that the FTL listeners call.
pub trait FtlListenerHost {
    /// `FtlSignalStrategy::AddFtlListener()`.
    fn add_ftl_listener(&mut self, listener: Weak<RefCell<dyn FtlListener>>);

    /// `FtlSignalStrategy::RemoveFtlListener()`.
    fn remove_ftl_listener(&mut self, listener: &Weak<RefCell<dyn FtlListener>>);

    /// `FtlSignalStrategy::SendFtlMessage()`. Returns false if the message could
    /// not be sent.
    fn send_ftl_message(
        &mut self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
    ) -> bool;
}

impl<C: 'static> FtlListenerHost for FtlSignalStrategy<C> {
    fn add_ftl_listener(&mut self, listener: Weak<RefCell<dyn FtlListener>>) {
        FtlSignalStrategy::add_ftl_listener(self, listener);
    }

    fn remove_ftl_listener(&mut self, listener: &Weak<RefCell<dyn FtlListener>>) {
        FtlSignalStrategy::remove_ftl_listener(self, listener);
    }

    fn send_ftl_message(
        &mut self,
        destination_address: &SignalingAddress,
        message: ChromotingMessage,
    ) -> bool {
        FtlSignalStrategy::send_ftl_message(self, destination_address, message)
    }
}
