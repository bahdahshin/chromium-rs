// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/audio_stub.h`.

use chromium_proto::remoting::proto::audio::AudioPacket;

/// `AudioStub`: receives the audio packets that the host sends.
pub trait AudioStub {
    /// `ProcessAudioPacket()`. `done` is called when the packet is no longer
    /// needed, which may be after this call returns.
    fn process_audio_packet(&mut self, audio_packet: Box<AudioPacket>, done: Box<dyn FnOnce()>);
}
