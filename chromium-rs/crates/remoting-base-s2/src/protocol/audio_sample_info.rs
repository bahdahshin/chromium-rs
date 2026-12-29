// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The format of audio samples. Ports `remoting/protocol/audio_sample_info.h`.

/// The sampling rate and channel count of audio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioSampleInfo {
    /// The sampling rate in Hz (e.g. 48000).
    pub sampling_rate: u32,
    /// The number of audio channels (e.g. 2 for stereo).
    pub channels: u8,
}
