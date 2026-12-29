// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/snoopable.h`.
//!
//! The C++ `Snooper` is a raw pointer that the caller owns. Here a snooper is
//! passed as `&dyn Snooper`, and `on_data` takes `&self`, so that a snooper can
//! be shared with the audio thread.

use chromium_base::time::TimeTicks;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;

/// `audio::Snoopable::Snooper`.
pub trait Snooper {
    /// Receives read-only access to the data that flows through a group
    /// member. It must execute quickly, since it is called on a realtime
    /// thread, or audio glitches may occur.
    fn on_data(&self, audio_bus: &AudioBus<'_>, reference_time: TimeTicks, volume: f64);
}

/// `audio::Snoopable`: a group member whose audio data can be observed.
pub trait Snoopable {
    /// Returns the audio parameters of the audio data. They do not change for
    /// the lifetime of this group member, but may differ from those of other
    /// members.
    fn get_audio_parameters(&self) -> &AudioParameters;

    /// Starts snooping on the audio data of this group member.
    fn start_snooping(&self, snooper: &dyn Snooper);

    /// Stops snooping on the audio data of this group member.
    fn stop_snooping(&self, snooper: &dyn Snooper);
}
