// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/local_interface_provider.h.

use chromium_mojom::bindings::PendingReceiver;

use crate::stand_ins::{InterfaceName, ScopedMessagePipeHandle};

/// Something that binds interfaces in this process.
pub trait LocalInterfaceProvider {
    /// Binds the interface called `name` to the pipe.
    fn get_interface_by_name(&self, name: &str, request_handle: ScopedMessagePipeHandle);

    /// Binds the interface `T` to `receiver`.
    fn get_interface<T: InterfaceName + ?Sized + 'static>(&self, receiver: PendingReceiver<T>)
    where
        Self: Sized,
    {
        self.get_interface_by_name(T::NAME, ScopedMessagePipeHandle::from_receiver(receiver));
    }
}
