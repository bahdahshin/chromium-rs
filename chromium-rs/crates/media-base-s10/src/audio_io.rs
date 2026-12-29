// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_io.h` and `.cc`: the interfaces of audio output
//! and input streams.
//!
//! The C++ `AudioBus*` out parameters and the `double*` out parameter of
//! `GetVolume` become return values or `&mut` borrows where Rust needs them.

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;

use crate::time_util::{clamp, seconds};

/// `AudioOutputStream::AudioSourceCallback`: supplies audio to an output
/// stream.
pub trait AudioSourceCallback {
    /// `AudioSourceCallback::OnMoreData`: fills `dest` and returns the number
    /// of frames that were filled.
    fn on_more_data(
        &mut self,
        delay: TimeDelta,
        delay_timestamp: TimeTicks,
        glitch_info: &AudioGlitchInfo,
        dest: &mut AudioBus,
    ) -> i32;

    /// `AudioSourceCallback::OnMoreData` with `is_mixing`. The C++ default
    /// ignores `is_mixing` and calls the four argument version.
    fn on_more_data_mixing(
        &mut self,
        delay: TimeDelta,
        delay_timestamp: TimeTicks,
        glitch_info: &AudioGlitchInfo,
        dest: &mut AudioBus,
        is_mixing: bool,
    ) -> i32 {
        let _ = is_mixing;
        self.on_more_data(delay, delay_timestamp, glitch_info, dest)
    }

    /// `AudioSourceCallback::OnError`.
    fn on_error(&mut self, error_type: ErrorType);
}

/// `AudioOutputStream::AudioSourceCallback::ErrorType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorType {
    #[default]
    Unknown,
    DeviceChange,
}

/// `AudioOutputStream`.
pub trait AudioOutputStream {
    /// `AudioOutputStream::Open`.
    fn open(&mut self) -> bool;

    /// `AudioOutputStream::Start`.
    fn start(&mut self, callback: &mut dyn AudioSourceCallback);

    /// `AudioOutputStream::Stop`.
    fn stop(&mut self);

    /// `AudioOutputStream::SetVolume`.
    fn set_volume(&mut self, volume: f64);

    /// `AudioOutputStream::GetVolume`: returns the volume through the C++ out
    /// parameter.
    fn get_volume(&mut self) -> f64;

    /// `AudioOutputStream::Close`.
    fn close(&mut self);

    /// `AudioOutputStream::Flush`.
    fn flush(&mut self);
}

/// `AudioOutputStream::BoundedDelay`: clamps `delay` to between zero and ten
/// seconds.
pub fn bounded_delay(delay: TimeDelta) -> TimeDelta {
    clamp(delay, seconds(0), seconds(10))
}

/// `AudioInputStream::AudioInputCallback::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioInputCallbackError {
    StartupFailed,
    RuntimeError,
}

/// `AudioInputStream::AudioInputCallback`: receives captured audio.
pub trait AudioInputCallback {
    /// `AudioInputCallback::OnData`. `source` is `None` where the C++ passes a
    /// null bus.
    fn on_data(
        &mut self,
        source: Option<&AudioBus>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: &AudioGlitchInfo,
    );

    /// `AudioInputCallback::OnError`.
    fn on_error(&mut self, error_code: AudioInputCallbackError);
}

/// `AudioInputStream::OpenOutcome`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenOutcome {
    #[default]
    Success,
    AlreadyOpen,
    Failed,
    FailedSystemPermissions,
    FailedInUse,
    FailedDeviceRemoved,
}

/// `AudioInputStream`.
pub trait AudioInputStream {
    /// `AudioInputStream::Open`.
    fn open(&mut self) -> OpenOutcome;

    /// `AudioInputStream::Start`.
    fn start(&mut self, callback: &mut dyn AudioInputCallback);

    /// `AudioInputStream::Stop`.
    fn stop(&mut self);

    /// `AudioInputStream::Close`.
    fn close(&mut self);

    /// `AudioInputStream::GetMaxVolume`.
    fn get_max_volume(&mut self) -> f64;

    /// `AudioInputStream::SetVolume`.
    fn set_volume(&mut self, volume: f64);

    /// `AudioInputStream::GetVolume`.
    fn get_volume(&mut self) -> f64;

    /// `AudioInputStream::SetAutomaticGainControl`.
    fn set_automatic_gain_control(&mut self, enabled: bool) -> bool;

    /// `AudioInputStream::GetAutomaticGainControl`.
    fn get_automatic_gain_control(&mut self) -> bool;

    /// `AudioInputStream::IsMuted`.
    fn is_muted(&mut self) -> bool;

    /// `AudioInputStream::SetOutputDeviceForAec`.
    fn set_output_device_for_aec(&mut self, output_device_id: &str);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_delay_clamps_to_zero_and_ten_seconds() {
        assert_eq!(bounded_delay(seconds(-1)), TimeDelta::ZERO);
        assert_eq!(bounded_delay(seconds(3)), seconds(3));
        assert_eq!(bounded_delay(seconds(11)), seconds(10));
    }
}
