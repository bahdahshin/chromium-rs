// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_capturer_source.{h,cc}`.
//!
//! The interface of a source of captured audio, and its callback.

use std::rc::Rc;

use chromium_base::time::TimeTicks;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s1::audio_parameters::AudioParameters;

/// Error codes of `AudioCapturerSource::ErrorCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// An unknown error.
    Unknown = 0,
    /// The system denied access to the device.
    SystemPermissions = 1,
    /// The device is in use.
    DeviceInUse = 2,
    /// The socket failed.
    SocketError = 3,
    /// The device was removed.
    DeviceRemoved = 4,
}

/// The audio processing metadata of a capture, as `media::AudioProcessingMetadata`.
/// The methods that convert it to and from `AudioInputBufferParameters` are not
/// ported: that struct is not in any crate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioProcessingMetadata {
    /// The effort that the voice isolation uses, if it reports one.
    pub voice_isolation_effort: Option<f64>,
}

/// Statistics of the audio processing, as `media::AudioProcessingStats`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioProcessingStats {
    /// The echo return loss, in dB, if it is known.
    pub echo_return_loss: Option<f64>,
    /// The echo return loss enhancement, in dB, if it is known.
    pub echo_return_loss_enhancement: Option<f64>,
}

/// Controls of the audio processor that a capture creates, as
/// `media::AudioProcessorControls`.
pub trait AudioProcessorControls {
    /// Passes the statistics of the processor to `callback`.
    fn get_stats(&self, callback: Box<dyn FnOnce(&AudioProcessingStats)>);

    /// Sets the number of capture channels that the processor prefers.
    fn set_preferred_num_capture_channels(&self, num_preferred_channels: i32);

    /// Enables or disables voice isolation.
    fn set_voice_isolation(&self, enabled: bool);
}

/// Receives the captured audio. All methods take `&self`, so the implementor
/// keeps its state in cells.
pub trait CaptureCallback {
    /// Called when the capture has started.
    fn on_capture_started(&self) {}

    /// Receives `audio_source` captured at `audio_capture_time`.
    fn capture(
        &self,
        audio_source: &AudioBus<'_>,
        audio_capture_time: TimeTicks,
        glitch_info: &AudioGlitchInfo,
        volume: f64,
    );

    /// Receives the capture and its metadata. The default forwards to
    /// `capture` and drops the metadata.
    fn capture_with_metadata(
        &self,
        audio_source: &AudioBus<'_>,
        audio_capture_time: TimeTicks,
        glitch_info: &AudioGlitchInfo,
        metadata: &AudioProcessingMetadata,
        volume: f64,
    ) {
        let _ = metadata;
        self.capture(audio_source, audio_capture_time, glitch_info, volume);
    }

    /// Called when the capture fails.
    fn on_capture_error(&self, code: ErrorCode, message: &str);

    /// Called when the microphone is muted or unmuted.
    fn on_capture_muted(&self, is_muted: bool);

    /// Called when the audio processor of the capture has been created.
    fn on_capture_processor_created(&self, controls: &dyn AudioProcessorControls) {
        let _ = controls;
    }

    /// Called when the capture was stopped outside of `stop`.
    fn on_capture_stopped_externally(&self) {}
}

/// A source of captured audio. See the module documentation.
pub trait AudioCapturerSource {
    /// Sets the parameters and the callback that receives the audio.
    fn initialize(&mut self, params: &AudioParameters, callback: Rc<dyn CaptureCallback>);

    /// Starts the capture.
    fn start(&mut self);

    /// Stops the capture.
    fn stop(&mut self);

    /// Sets the volume of the capture.
    fn set_volume(&mut self, volume: f64);

    /// Enables or disables automatic gain control.
    fn set_automatic_gain_control(&mut self, enable: bool);

    /// Sets the output device that echo cancellation uses.
    fn set_output_device_for_aec(&mut self, output_device_id: &str);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chromium_base::time::TimeDelta;

    use super::*;

    /// Records the calls of `Capture`, as the gmock expectations do.
    #[derive(Default)]
    struct MockCaptureCallback {
        captures: RefCell<Vec<(usize, TimeTicks, AudioGlitchInfo, f64)>>,
        errors: Cell<u32>,
    }

    impl CaptureCallback for MockCaptureCallback {
        fn capture(
            &self,
            audio_source: &AudioBus<'_>,
            audio_capture_time: TimeTicks,
            glitch_info: &AudioGlitchInfo,
            volume: f64,
        ) {
            self.captures.borrow_mut().push((
                audio_source as *const AudioBus<'_> as usize,
                audio_capture_time,
                *glitch_info,
                volume,
            ));
        }

        fn on_capture_error(&self, _code: ErrorCode, _message: &str) {
            self.errors.set(self.errors.get() + 1);
        }

        fn on_capture_muted(&self, _is_muted: bool) {}
    }

    #[test]
    fn default_capture_with_metadata_forwards_to_capture() {
        let channels = 1;
        let frames = 480;
        let volume = 0.75;
        let voice_isolation_effort = 0.65;
        let glitch_duration = TimeDelta::from_millis(10);
        let glitch_count = 2u32;

        let audio_bus = AudioBus::create(channels, frames);
        let capture_time = TimeTicks::default();
        let glitch_info = AudioGlitchInfo {
            duration: glitch_duration,
            count: glitch_count,
        };
        let callback = MockCaptureCallback::default();
        let interface_callback: &dyn CaptureCallback = &callback;
        interface_callback.capture_with_metadata(
            &audio_bus,
            capture_time,
            &glitch_info,
            &AudioProcessingMetadata {
                voice_isolation_effort: Some(voice_isolation_effort),
            },
            volume,
        );
        interface_callback.capture_with_metadata(
            &audio_bus,
            capture_time,
            &glitch_info,
            &AudioProcessingMetadata::default(),
            volume,
        );

        let captures = callback.captures.borrow();
        assert_eq!(2, captures.len());
        let bus_address = &audio_bus as *const AudioBus<'_> as usize;
        for (address, time, info, got_volume) in captures.iter() {
            assert_eq!(bus_address, *address);
            assert_eq!(capture_time, *time);
            assert_eq!(glitch_info, *info);
            assert_eq!(volume, *got_volume);
        }
        assert_eq!(0, callback.errors.get());
    }
}
