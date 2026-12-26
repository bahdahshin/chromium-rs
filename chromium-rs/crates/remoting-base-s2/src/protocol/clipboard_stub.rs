// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of clipboard events. Ports `remoting/protocol/clipboard_stub.h`.

use chromium_proto::remoting::proto::event::ClipboardEvent;

pub trait ClipboardStub {
    /// Implementations must not assume the presence of the fields of `event`,
    /// nor that its data is correctly encoded for its MIME type.
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent);
}
