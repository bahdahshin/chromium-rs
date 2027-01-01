// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_output_ipc.h` and `.cc`.
//!
//! The C++ `base::SyncSocket::ScopedHandle` is an `OwnedFd` here, and the
//! C++ delegate pointer is a `Weak` reference to the delegate.

use std::os::fd::OwnedFd;
use std::rc::Weak;

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::token::UnguessableToken;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s12::output_device_info::OutputDeviceStatus;

/// Contains IPC notifications for the state of the server side
/// (AudioOutputController) audio state changes and when an AudioOutputController
/// has been created. Implemented by AudioOutputDevice.
pub trait AudioOutputIPCDelegate {
    /// Called when state of an audio stream has changed.
    fn on_error(&self);

    /// Called when an authorization request for an output device has been
    /// completed. The AudioOutputIPCDelegate will delete the AudioOutputIPC, if
    /// `device_status` is not OUTPUT_DEVICE_STATUS_OK.
    fn on_device_authorized(
        &self,
        device_status: OutputDeviceStatus,
        output_params: &AudioParameters,
        matched_device_id: &str,
    );

    /// Called when an audio stream has been created.
    /// See media/mojo/mojom/audio_data_pipe.mojom for documentation of
    /// `shared_memory_region` and `socket_handle`. `playing_automatically`
    /// indicates if the AudioOutputIPCDelegate is playing right away due to an
    /// earlier call to Play().
    fn on_stream_created(
        &self,
        shared_memory_region: UnsafeSharedMemoryRegion,
        socket_handle: OwnedFd,
        playing_automatically: bool,
    );

    /// Called when the AudioOutputIPC object is going away and/or when the IPC
    /// channel has been closed and no more ipc requests can be made.
    /// Implementations should delete their owned AudioOutputIPC instance
    /// immediately.
    fn on_ipc_closed(&self);
}

/// Provides the IPC functionality for an AudioOutputIPCDelegate (e.g., an
/// AudioOutputDevice). The implementation should asynchronously deliver the
/// messages to an AudioOutputController object (or create one in the case of
/// CreateStream()), that may live in a separate process.
pub trait AudioOutputIPC {
    /// Sends a request to authorize the use of a specific audio output device
    /// in the peer process.
    /// If `device_id` is nonempty, the browser selects the device indicated by
    /// `device_id`, regardless of the value of `session_id`.
    /// If `device_id` is empty and `session_id` is nonzero, the browser selects
    /// the output device associated with an opened input device indicated by
    /// `session_id`. If no such device is found, the default device will be
    /// selected.
    /// If `device_id` is empty and `session_id` is zero, the browser selects
    /// the default device.
    /// Once the authorization process is complete, the implementation will
    /// notify `delegate` by calling on_device_authorized().
    fn request_device_authorization(
        &mut self,
        delegate: Weak<dyn AudioOutputIPCDelegate>,
        session_id: UnguessableToken,
        device_id: &str,
    );

    /// Sends a request to create an AudioOutputController object in the peer
    /// process and configures it to use the specified audio `params` including
    /// number of synchronized input channels.
    /// If no authorization for an output device has been previously requested,
    /// the default device will be used.
    /// Once the stream has been created, the implementation will notify
    /// `delegate` by calling on_stream_created().
    fn create_stream(
        &mut self,
        delegate: Weak<dyn AudioOutputIPCDelegate>,
        params: &AudioParameters,
    );

    /// Starts playing the stream. This should generate a call to
    /// AudioOutputController::Play().
    fn play_stream(&mut self);

    /// Pauses an audio stream. This should generate a call to
    /// AudioOutputController::Pause().
    fn pause_stream(&mut self);

    /// Flushes an audio stream. This should only be called when the stream is
    /// paused.
    fn flush_stream(&mut self);

    /// Closes the audio stream which should shut down the corresponding
    /// AudioOutputController in the peer process. Usage of an AudioOutputIPC
    /// must always end with a call to close_stream(), and the `delegate`
    /// passed to other method must remain valid until then. An exception is if
    /// on_ipc_closed is called first.
    fn close_stream(&mut self);

    /// Sets the volume of the audio stream.
    fn set_volume(&mut self, volume: f64);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoOpIpc;

    impl AudioOutputIPC for NoOpIpc {
        fn request_device_authorization(
            &mut self,
            _delegate: Weak<dyn AudioOutputIPCDelegate>,
            _session_id: UnguessableToken,
            _device_id: &str,
        ) {
        }
        fn create_stream(
            &mut self,
            _delegate: Weak<dyn AudioOutputIPCDelegate>,
            _params: &AudioParameters,
        ) {
        }
        fn play_stream(&mut self) {}
        fn pause_stream(&mut self) {}
        fn flush_stream(&mut self) {}
        fn close_stream(&mut self) {}
        fn set_volume(&mut self, _volume: f64) {}
    }

    #[test]
    fn trait_objects_can_be_made() {
        let mut ipc: Box<dyn AudioOutputIPC> = Box::new(NoOpIpc);
        ipc.play_stream();
        ipc.close_stream();
    }
}
