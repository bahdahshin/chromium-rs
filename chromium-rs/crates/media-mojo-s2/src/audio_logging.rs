// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interfaces for audio logging, `media/audio/audio_logging.h`.

use media_base_s1::audio_parameters::AudioParameters;

/// `media::AudioLog`: receives the events of one audio component.
///
/// The implementation is supplied by the caller. The C++ virtual destructor is
/// the Rust `Drop` of the implementation.
pub trait AudioLog {
    /// Called when an audio component is created. `params` are the parameters
    /// of the created stream. `device_id` is the id of the audio device opened
    /// by the created stream.
    fn on_created(&mut self, params: &AudioParameters, device_id: &str);

    /// Called when an audio component is started, generally this is synonymous
    /// with "playing".
    fn on_started(&mut self);

    /// Called when an audio component is stopped, generally this is synonymous
    /// with "paused".
    fn on_stopped(&mut self);

    /// Called when an audio component is closed, generally this is synonymous
    /// with "deleted".
    fn on_closed(&mut self);

    /// Called when an audio component encounters an error.
    fn on_error(&mut self);

    /// Called when an audio component changes volume. `volume` is the new
    /// volume.
    fn on_set_volume(&mut self, volume: f64);

    /// Called with information about audio processing set-up for an audio
    /// component.
    fn on_processing_state_changed(&mut self, message: &str);

    /// Called when an audio component wants to forward a log message.
    fn on_log_message(&mut self, message: &str);
}

/// `media::AudioLogFactory::AudioComponent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioComponent {
    /// Input controllers have a 1:1 mapping with streams, so there is no need
    /// to track both controllers and streams.
    AudioInputController,
    /// Output controllers may or may not be backed by an active stream, so both
    /// controllers and streams are tracked. The name keeps the spelling of the
    /// C++ enum.
    AudioOuputController,
    AudioOutputStream,
    /// The C++ name, which keeps its spelling, for the number of components.
    AudiocomponentMax,
}

/// `media::AudioLogFactory`: creates one `AudioLog` for each instance of an
/// owning class.
pub trait AudioLogFactory {
    /// Creates a new `AudioLog` for tracking the behaviour of one instance of
    /// `component`. Each instance of an owning class creates its own `AudioLog`.
    fn create_audio_log(
        &mut self,
        component: AudioComponent,
        component_id: i32,
    ) -> Box<dyn AudioLog>;
}
