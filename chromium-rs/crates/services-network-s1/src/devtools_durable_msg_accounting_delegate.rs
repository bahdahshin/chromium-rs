// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/devtools_durable_msg_accounting_delegate.h`.
//!
//! `DevtoolsDurableMessage` is not ported, so the message type is a parameter.

/// `DevtoolsDurableMessageAccountingDelegate`: told when a message's size
/// changes or when it goes away. The methods take `&self` because C++ calls
/// them through a pointer that is shared.
pub trait DevtoolsDurableMessageAccountingDelegate<Message: ?Sized> {
    fn will_add_bytes(&self, message: &mut Message, chunk_size: i64);
    fn will_remove_bytes(&self, message: &mut Message);
    fn will_destroy_message(&self, message: &mut Message);
}
