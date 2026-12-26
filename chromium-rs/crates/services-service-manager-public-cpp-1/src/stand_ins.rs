// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Pieces of base/ and mojo/ that the shared crates do not have yet.
//!
//! These are not ports of Chromium code. They are small types with the behaviour
//! the service manager public API needs.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;

use chromium_mojom::bindings::{Handle, PendingReceiver, PendingRemote};
use chromium_mojom::mojo::public::mojom::base::token::Token;
use chromium_mojom::services::service_manager::public::mojom::{
    connector, constants, interface_provider, service, service_control,
};

/// The C++ `Interface::Name_` of a mojom interface.
pub trait InterfaceName {
    const NAME: &'static str;
}

impl InterfaceName for dyn connector::Connector {
    const NAME: &'static str = "service_manager.mojom.Connector";
}

impl InterfaceName for dyn connector::ProcessMetadata {
    const NAME: &'static str = "service_manager.mojom.ProcessMetadata";
}

impl InterfaceName for dyn service::Service {
    const NAME: &'static str = "service_manager.mojom.Service";
}

impl InterfaceName for dyn service_control::ServiceControl {
    const NAME: &'static str = "service_manager.mojom.ServiceControl";
}

impl InterfaceName for dyn interface_provider::InterfaceProvider {
    const NAME: &'static str = "service_manager.mojom.InterfaceProvider";
}

/// `base::Token::is_zero()`.
pub fn is_zero(token: &Token) -> bool {
    token.high == 0 && token.low == 0
}

/// `base::Token::ToString()`: 32 hex digits, the high half first.
pub fn token_to_string(token: &Token) -> String {
    format!("{:016x}{:016x}", token.high, token.low)
}

/// The group of the system instances, `base::Token` made from the mojom constants.
pub const SYSTEM_INSTANCE_GROUP_TOKEN: Token = Token {
    high: constants::kSystemInstanceGroupHigh,
    low: constants::kSystemInstanceGroupLow,
};

#[derive(Default)]
struct PipeTable {
    last: u64,
    ends: BTreeMap<u64, Box<dyn Any>>,
}

thread_local! {
    static PIPE_TABLE: RefCell<PipeTable> = RefCell::new(PipeTable::default());
}

/// `mojo::ScopedMessagePipeHandle`: one end of a pipe, of any interface, not
/// yet bound. An empty handle is not valid.
#[derive(Default)]
pub struct ScopedMessagePipeHandle(Option<Box<dyn Any>>);

impl ScopedMessagePipeHandle {
    /// An empty handle, which is not valid.
    pub fn empty() -> Self {
        Self(None)
    }

    /// Takes the receiving end of a pipe, as `PassPipe()` does.
    pub fn from_receiver<T: ?Sized + 'static>(receiver: PendingReceiver<T>) -> Self {
        Self(Some(Box::new(receiver)))
    }

    /// Takes the calling end of a pipe, as `PassPipe()` does.
    pub fn from_remote<T: ?Sized + 'static>(remote: PendingRemote<T>) -> Self {
        Self(Some(Box::new(remote)))
    }

    /// Whether the handle holds a pipe end.
    pub fn is_valid(&self) -> bool {
        self.0.is_some()
    }

    /// Returns the receiving end, or None if the handle holds another interface.
    pub fn into_receiver<T: ?Sized + 'static>(self) -> Option<PendingReceiver<T>> {
        let end = self.0?;
        end.downcast::<PendingReceiver<T>>().ok().map(|end| *end)
    }

    /// Returns the calling end, or None if the handle holds another interface.
    pub fn into_remote<T: ?Sized + 'static>(self) -> Option<PendingRemote<T>> {
        let end = self.0?;
        end.downcast::<PendingRemote<T>>().ok().map(|end| *end)
    }

    /// Puts the pipe in the handle table and returns its number. An empty handle
    /// gives `Handle(0)`, which is never taken.
    pub fn into_handle(self) -> Handle {
        let Some(end) = self.0 else {
            return Handle(0);
        };
        PIPE_TABLE.with(|table| {
            let mut table = table.borrow_mut();
            table.last += 1;
            let id = table.last;
            table.ends.insert(id, end);
            Handle(id)
        })
    }

    /// Takes the pipe with the number `handle` from the table. An unknown number
    /// gives an empty handle.
    pub fn from_handle(handle: Handle) -> Self {
        PIPE_TABLE.with(|table| Self(table.borrow_mut().ends.remove(&handle.0)))
    }
}

/// `mojo::GenericPendingReceiver`: a pipe end and the name of its interface.
pub struct GenericPendingReceiver {
    interface_name: Option<String>,
    handle: ScopedMessagePipeHandle,
}

impl GenericPendingReceiver {
    pub fn new(interface_name: &str, handle: ScopedMessagePipeHandle) -> Self {
        Self {
            interface_name: Some(interface_name.to_string()),
            handle,
        }
    }

    /// The interface name, if the receiver has one.
    pub fn interface_name(&self) -> Option<&str> {
        self.interface_name.as_deref()
    }

    /// Whether the receiver holds a pipe end.
    pub fn is_valid(&self) -> bool {
        self.handle.is_valid()
    }

    /// Returns the receiving end for interface `T`, if the pipe holds that.
    pub fn into_receiver<T: ?Sized + 'static>(self) -> Option<PendingReceiver<T>> {
        self.handle.into_receiver()
    }

    /// Returns the pipe end, without its interface name.
    pub fn into_handle_only(self) -> ScopedMessagePipeHandle {
        self.handle
    }
}
