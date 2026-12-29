// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Injects client input into the desktop. Ports `remoting/host/input_injector.h`.
//!
//! `InputInjector::Create` and `SupportsTouchEvents` are declared in the header
//! and defined by the platforms, outside this slice.

use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;
use remoting_base_s2::protocol::input_stub::InputStub;

use crate::input_injector_metadata::InputInjectorMetadata;

/// `InputInjector`.
pub trait InputInjector: ClipboardStub + InputStub {
    /// The portal session type of `InputInjectorMetadata`.
    type SessionDetails;

    /// Initializes what is needed to run events. `client_clipboard` receives
    /// the clipboard of the desktop.
    fn start(&mut self, client_clipboard: Box<dyn ClipboardStub>);

    /// Sets metadata that the injector may need to work. The Wayland injector
    /// uses it to get the portal session details from the capturer.
    fn set_metadata(&mut self, _metadata: InputInjectorMetadata<Self::SessionDetails>) {}
}
