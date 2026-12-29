// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Metadata for input injectors. Ports `remoting/host/input_injector_metadata.h`.

/// `InputInjectorMetadata`. The C++ field `session_details` is only there when
/// `WEBRTC_USE_PIPEWIRE` is set. It is the webrtc XDG portal session type,
/// which no ported crate has. So the type is a parameter here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputInjectorMetadata<SessionDetails> {
    /// Details of the XDG desktop portal session. The Wayland input injector
    /// needs them.
    pub session_details: SessionDetails,
}
