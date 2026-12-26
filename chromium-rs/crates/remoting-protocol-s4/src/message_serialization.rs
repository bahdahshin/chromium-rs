// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/message_serialization.h`.

use chromium_proto::wire::Message;
use remoting_base_s4::compound_buffer::CompoundBuffer;

/// `ParseMessage`: parses the whole buffer as a message of type `T`. Returns
/// `None` if the buffer is not a valid message, which includes a message with
/// missing required fields. The C++ logs a warning, which is left out.
pub fn parse_message<T: Message>(buffer: &CompoundBuffer) -> Option<Box<T>> {
    let mut data = vec![0u8; buffer.total_bytes()];
    buffer.copy_to(&mut data);
    T::decode(&data).ok().map(Box::new)
}
