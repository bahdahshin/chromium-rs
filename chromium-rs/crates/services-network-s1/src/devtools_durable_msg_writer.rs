// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/devtools_durable_msg_writer.h`.

use net_http_s1::source_stream_type::SourceStreamType;

/// `DevtoolsDurableMessageWriter`: stores the bytes of a durable message as
/// URLLoader sees them.
pub trait DevtoolsDurableMessageWriter {
    /// Adds bytes to the message. Durable messages are collected and stored as
    /// URLLoader sees them, decoded or not.
    fn add_bytes(&mut self, bytes: &[u8]);

    /// Marks that the message has completed writing. The message is then
    /// available for decoding and retrieval.
    fn mark_complete(&mut self);

    /// Sets the client decoding types, if URLLoader has identified any. The
    /// bytes are stored encoded, so these are needed to decode them on retrieval.
    fn set_client_decoding_types(&mut self, types: Vec<SourceStreamType>);
}
