// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/audio_stream.h`.

/// A running audio stream of a session.
pub trait AudioStream {
    /// Pauses or resumes audio on a running session. This leaves the audio
    /// capturer running, and only affects whether or not the captured audio is
    /// encoded and sent on the wire.
    fn pause(&mut self, pause: bool);
}
