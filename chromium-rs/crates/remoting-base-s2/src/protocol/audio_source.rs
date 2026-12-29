// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The source of captured audio. Ports `remoting/protocol/audio_source.h`.

use std::rc::Rc;

use chromium_proto::remoting::proto::audio::AudioPacket;

/// The callback that receives each captured packet. `base::RepeatingCallback`:
/// it can be called many times, and it is shared by reference counting.
pub type PacketCapturedCallback = Rc<dyn Fn(Box<AudioPacket>)>;

/// A source of audio packets.
pub trait AudioSource {
    /// Starts capturing. Capturers sample at 44.1 or 48 kHz, in uncompressed
    /// PCM stereo format, and may choose the number of frames per packet.
    /// Returns true on success.
    fn start(&mut self, callback: PacketCapturedCallback) -> bool;
}
