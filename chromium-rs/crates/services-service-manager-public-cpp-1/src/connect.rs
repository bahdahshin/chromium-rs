// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/connect.h.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::service_manager::public::mojom::interface_provider::InterfaceProvider as WireInterfaceProvider;

use crate::stand_ins::{InterfaceName, ScopedMessagePipeHandle};

/// Binds `receiver` to an implementation of `T` in the remote `interfaces`.
pub fn get_interface<T: InterfaceName + ?Sized + 'static>(
    interfaces: &dyn WireInterfaceProvider,
    receiver: PendingReceiver<T>,
) {
    let handle = ScopedMessagePipeHandle::from_receiver(receiver).into_handle();
    interfaces.get_interface(T::NAME.to_string(), handle);
}
