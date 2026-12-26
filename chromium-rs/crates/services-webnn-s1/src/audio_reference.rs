// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/reference_output.h` and
//! `services/audio/reference_signal_provider.h`. These are interfaces only, so
//! they are traits. The implementations are elsewhere.

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;

/// `audio::ReferenceOutput`.
pub trait ReferenceOutput {
    /// `audio::ReferenceOutput::Listener`.
    type Listener: ReferenceOutputListener;

    /// Starts sending playout data to `listener`.
    fn start_listening(&mut self, listener: &mut Self::Listener);

    /// Stops sending playout data to `listener`.
    fn stop_listening(&mut self, listener: &mut Self::Listener);
}

/// `audio::ReferenceOutput::Listener`. The C++ listener is an object that the
/// output calls back.
pub trait ReferenceOutputListener {
    /// Receives one block of playout data.
    fn on_playout_data(
        &mut self,
        audio_bus: &AudioBus<'_>,
        sample_rate: i32,
        audio_delay: TimeDelta,
    );

    /// Called when the reference stream fails.
    fn on_reference_stream_error(&mut self);
}

/// `audio::ReferenceSignalProvider::ReferenceOpenOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceOpenOutcome {
    Success = 0,
    StreamCreateError = 1,
    StreamOpenError = 2,
    StreamOpenSystemPermissionsError = 3,
    StreamOpenDeviceInUseError = 4,
    StreamPreviousError = 5,
    StreamOpenDeviceRemovedError = 6,
}

impl ReferenceOpenOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::StreamOpenDeviceRemovedError;
}

/// `audio::ReferenceSignalProvider::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceSignalProviderType {
    OutputDeviceMixer,
    LoopbackReference,
}

/// `audio::ReferenceSignalProvider`.
pub trait ReferenceSignalProvider {
    /// The `Listener` type that is passed to `start_listening`.
    type Listener: ReferenceOutputListener;

    /// The kind of this provider.
    fn get_type(&self) -> ReferenceSignalProviderType;

    /// Starts listening for `device_id`. Returns the outcome.
    fn start_listening(
        &mut self,
        listener: &mut Self::Listener,
        device_id: &str,
    ) -> ReferenceOpenOutcome;

    /// Stops listening for `listener`.
    fn stop_listening(&mut self, listener: &mut Self::Listener);
}

/// `audio::ReferenceSignalProviderFactory`.
pub trait ReferenceSignalProviderFactory {
    /// The provider type that this factory creates.
    type Provider: ReferenceSignalProvider;

    /// Creates a provider.
    fn get_reference_signal_provider(&mut self) -> Self::Provider;
}
