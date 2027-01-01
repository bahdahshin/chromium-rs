// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/aura/client/transient_window_client.h` and `.cc`.
//!
//! `aura::Window` and `TransientWindowClientObserver` are not in any crate. The
//! client is a trait over them, with associated types for both.

/// `aura::client::TransientWindowClient`.
pub trait TransientWindowClient {
    /// `aura::Window`.
    type Window: ?Sized;
    /// `aura::client::TransientWindowClientObserver`.
    type Observer: ?Sized;

    /// `AddTransientChild(parent, child)`.
    fn add_transient_child(&mut self, parent: &Self::Window, child: &Self::Window);

    /// `RemoveTransientChild(parent, child)`.
    fn remove_transient_child(&mut self, parent: &Self::Window, child: &Self::Window);

    /// `GetTransientParent`, for both the const and the non-const overload.
    fn get_transient_parent(&self, window: &Self::Window) -> Option<&Self::Window>;

    /// `GetTransientChildren(parent)`.
    fn get_transient_children(&self, parent: &Self::Window) -> Vec<&Self::Window>;

    /// `AddObserver(observer)`.
    fn add_observer(&mut self, observer: &Self::Observer);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&mut self, observer: &Self::Observer);
}

/// The process-wide slot of `g_transient_window_client_instance`. The C++ keeps
/// a raw pointer that the caller owns. Rust keeps the client in the slot, since
/// a generic type cannot be a process-wide static.
#[derive(Debug)]
pub struct TransientWindowClientSlot<C> {
    client: Option<C>,
}

impl<C> Default for TransientWindowClientSlot<C> {
    fn default() -> Self {
        Self { client: None }
    }
}

impl<C> TransientWindowClientSlot<C> {
    /// `SetTransientWindowClient(client)`: `None` removes the client.
    pub fn set_transient_window_client(&mut self, client: Option<C>) {
        self.client = client;
    }

    /// `GetTransientWindowClient()`.
    pub fn get_transient_window_client(&self) -> Option<&C> {
        self.client.as_ref()
    }

    /// `GetTransientWindowClient()` with the mutable reference.
    pub fn get_transient_window_client_mut(&mut self) -> Option<&mut C> {
        self.client.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_keeps_the_client_until_it_is_replaced() {
        let mut slot: TransientWindowClientSlot<u32> = TransientWindowClientSlot::default();
        assert!(slot.get_transient_window_client().is_none());
        slot.set_transient_window_client(Some(7));
        assert_eq!(slot.get_transient_window_client(), Some(&7));
        slot.set_transient_window_client(None);
        assert!(slot.get_transient_window_client().is_none());
    }
}
