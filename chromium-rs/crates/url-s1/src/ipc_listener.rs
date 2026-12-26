// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ipc/ipc_listener.h`: the callbacks of an IPC channel.

/// The receiver of channel events: `IPC::Listener` in C++.
///
/// The default methods do nothing, as the C++ ones do. `ToDebugString` is
/// declared in the C++ header, but defined in `ipc_listener.cc`, which is not
/// ported.
pub trait Listener {
    /// Called when the channel is connected, and the peer's hello message has
    /// been received.
    fn on_channel_connected(&mut self, _peer_pid: i32) {}

    /// Called when an error closes the channel. It is not called for a normal
    /// close.
    fn on_channel_error(&mut self) {}
}
