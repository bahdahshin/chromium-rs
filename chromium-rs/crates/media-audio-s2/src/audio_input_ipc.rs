// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_input_ipc.h` and `.cc`.
//!
//! The C++ `base::SyncSocket::ScopedHandle` is an `OwnedFd` here, and the
//! C++ delegate pointer is a `Weak` reference to the delegate.

use std::os::fd::OwnedFd;
use std::rc::Weak;

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s14::audio_capturer_source::{AudioProcessorControls, ErrorCode};

/// Contains IPC notifications for the state of the server side
/// (AudioInputController) audio state changes and when an AudioInputController
/// has been created. Implemented by AudioInputDevice.
pub trait AudioInputIPCDelegate {
    /// Called when an AudioInputController has been created.
    /// See media/mojo/mojom/audio_data_pipe.mojom for documentation of
    /// `shared_memory_region` and `socket_handle`.
    fn on_stream_created(
        &self,
        shared_memory_region: UnsafeSharedMemoryRegion,
        socket_handle: OwnedFd,
        initially_muted: bool,
    );

    /// Called when state of an audio stream has changed.
    fn on_error(&self, code: ErrorCode);

    /// Called when an audio stream is muted or unmuted.
    fn on_muted(&self, is_muted: bool);

    /// Called when the AudioInputIPC object is going away and/or when the
    /// IPC channel has been closed and no more IPC requests can be made.
    /// Implementations must not invoke further AudioInputIPC methods after this
    /// call, though they may defer deleting the AudioInputIPC instance until
    /// teardown if pointers such as GetProcessorControls() remain in use.
    fn on_ipc_closed(&self);
}

/// Provides IPC functionality for an AudioInputIPCDelegate (e.g., an
/// AudioInputDevice). The implementation should asynchronously deliver the
/// messages to an AudioInputController object (or create one in the case of
/// CreateStream()), that may live in a separate process.
pub trait AudioInputIPC {
    /// Sends a request to create an AudioInputController object in the peer
    /// process, and configures it to use the specified audio `params`. The
    /// `total_segments` indicates number of equal-lengthed segments in the
    /// shared memory buffer. Once the stream has been created, the
    /// implementation will notify `delegate` by calling on_stream_created().
    fn create_stream(
        &mut self,
        delegate: Weak<dyn AudioInputIPCDelegate>,
        params: &AudioParameters,
        automatic_gain_control: bool,
        total_segments: u32,
    );

    /// Corresponds to a call to AudioInputController::Record() on the server
    /// side.
    fn record_stream(&mut self);

    /// Sets the volume of the audio stream.
    fn set_volume(&mut self, volume: f64);

    /// Sets the output device from which to cancel echo, if supported. The
    /// `output_device_id` can be gotten from a device enumeration. Must not be
    /// called before the stream has been successfully created.
    fn set_output_device_for_aec(&mut self, output_device_id: &str);

    /// If the input has built-in processing, returns its processing controls.
    /// Valid after the stream has been created. The C++ default returns
    /// nullptr, which is `None` here.
    fn get_processor_controls(&self) -> Option<&dyn AudioProcessorControls> {
        None
    }

    /// Closes the audio stream, which should shut down the corresponding
    /// AudioInputController in the peer process.
    fn close_stream(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoOpIpc;

    impl AudioInputIPC for NoOpIpc {
        fn create_stream(
            &mut self,
            _delegate: Weak<dyn AudioInputIPCDelegate>,
            _params: &AudioParameters,
            _automatic_gain_control: bool,
            _total_segments: u32,
        ) {
        }
        fn record_stream(&mut self) {}
        fn set_volume(&mut self, _volume: f64) {}
        fn set_output_device_for_aec(&mut self, _output_device_id: &str) {}
        fn close_stream(&mut self) {}
    }

    #[test]
    fn default_processor_controls_is_none() {
        assert!(NoOpIpc.get_processor_controls().is_none());
    }
}
