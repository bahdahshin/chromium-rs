// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The receiver of microphone control messages. Ports
//! `remoting/protocol/microphone_stub.h`.

use chromium_proto::remoting::proto::control::MicrophoneControl;

pub trait MicrophoneStub {
    /// Sends a microphone control message.
    fn control_microphone(&mut self, control: &MicrophoneControl);
}
