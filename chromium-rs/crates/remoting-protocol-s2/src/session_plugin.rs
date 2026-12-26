// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/session_plugin.h`.
//!
//! The C++ `remoting::Attachment` is not in the source tree, so it is the
//! associated type `Attachment`.

/// `SessionPlugin`: adds attachments to the messages of a session, and handles
/// the attachments that arrive.
pub trait SessionPlugin {
    /// `remoting::Attachment`.
    type Attachment;

    /// Returns an attachment if the plugin has something to attach to the
    /// outgoing message.
    fn get_next_message(&mut self) -> Option<Self::Attachment>;

    /// Handles the messages in `attachment`.
    fn on_incoming_message(&mut self, attachment: &Self::Attachment);
}
