// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/user_message.h`
//! and `.cc`.
//!
//! The C++ base class `UserMessage` has virtual methods that subclasses
//! override. Here the trait [`UserMessage`] has the same methods, with the
//! defaults of the base class, and [`BaseUserMessage`] is the base class itself.

/// `UserMessage::TypeInfo`. Each subclass has one static value, and the value
/// is compared by address to tell the subclasses apart.
#[derive(Debug, PartialEq, Eq)]
pub struct TypeInfo;

/// `mojo_legacy::core::ports::UserMessage`: an embedder-defined message.
pub trait UserMessage {
    /// `type_info()`: the type of the message, by address.
    fn type_info(&self) -> &'static TypeInfo;

    /// `WillBeRoutedExternally()`: invoked before the system asks the embedder
    /// to forward the message to an external node. Returns false if the
    /// message must be destroyed without routing. The base class returns true.
    fn will_be_routed_externally(&mut self) -> bool {
        true
    }

    /// `GetSizeIfSerialized()`: the size in bytes of the message if it is
    /// serialized, or zero otherwise. The base class returns zero.
    fn get_size_if_serialized(&self) -> usize {
        0
    }
}

/// `UserMessage` itself, with no overrides.
#[derive(Debug)]
pub struct BaseUserMessage {
    type_info: &'static TypeInfo,
}

impl BaseUserMessage {
    /// `UserMessage(type_info)`.
    pub fn new(type_info: &'static TypeInfo) -> Self {
        Self { type_info }
    }
}

impl UserMessage for BaseUserMessage {
    fn type_info(&self) -> &'static TypeInfo {
        self.type_info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static KIND: TypeInfo = TypeInfo;

    #[test]
    fn base_defaults() {
        let mut message = BaseUserMessage::new(&KIND);
        assert!(std::ptr::eq(message.type_info(), &KIND));
        assert!(message.will_be_routed_externally());
        assert_eq!(message.get_size_if_serialized(), 0);
    }
}
