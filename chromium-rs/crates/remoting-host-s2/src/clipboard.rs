// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/clipboard.h`.
//!
//! `Clipboard::Create` is missing. On Linux it is defined in `clipboard_x11.cc`,
//! which no crate has.

use chromium_proto::remoting::proto::event::ClipboardEvent;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;

/// All `Clipboard` methods run on the UI thread, so that the clipboard can get
/// change notifications.
pub trait Clipboard {
    /// Initialises the objects needed to read from or write to the clipboard.
    fn start(&mut self, client_clipboard: Box<dyn ClipboardStub>);

    /// Writes an item to the clipboard. It must be called after `start()`.
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent);
}
