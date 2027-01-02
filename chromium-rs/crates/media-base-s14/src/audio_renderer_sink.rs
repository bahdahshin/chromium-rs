// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_renderer_sink.h`.
//!
//! The interfaces of the audio output sinks and of the callback that fills
//! them. Implementations are in other crates. All methods take `&self` or
//! `&mut self` as the C++ methods are `const` or not; the callback takes
//! `&self`, so the implementor keeps its state in cells.

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s12::output_device_info::{OutputDeviceInfo, OutputDeviceStatusCb};

/// Receives the requests for audio data of an output sink.
pub trait RenderCallback {
    /// Fills `dest` with audio that plays after `delay`, which was sampled at
    /// `delay_timestamp`. Returns the number of frames that were rendered.
    fn render(
        &self,
        delay: TimeDelta,
        delay_timestamp: TimeTicks,
        glitch_info: &AudioGlitchInfo,
        dest: &mut AudioBus<'_>,
    ) -> i32;

    /// Called when the sink fails.
    fn on_render_error(&self);
}

/// Why an output sink is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    /// The playback was paused by the page.
    PlaybackPaused,
    /// The sink waits for data.
    WaitingForData,
}

/// An audio output sink. See the module documentation.
pub trait AudioRendererSink {
    /// Sets the parameters and the callback that provides the audio.
    fn initialize(&mut self, params: &AudioParameters, callback: std::rc::Rc<dyn RenderCallback>);

    /// Starts the sink.
    fn start(&mut self);

    /// Stops the sink.
    fn stop(&mut self);

    /// Pauses the sink for `reason`.
    fn pause(&mut self, reason: PauseReason);

    /// Plays again after a pause.
    fn play(&mut self);

    /// Drops the audio that is buffered.
    fn flush(&mut self);

    /// Sets the volume. Returns false if the sink cannot do it.
    fn set_volume(&mut self, volume: f64) -> bool;

    /// Returns the information of the output device.
    fn get_output_device_info(&mut self) -> OutputDeviceInfo;

    /// Passes the information of the output device to `info_cb`.
    fn get_output_device_info_async(&mut self, info_cb: Box<dyn FnOnce(OutputDeviceInfo)>);

    /// Returns true if the sink is optimized for the hardware parameters.
    fn is_optimized_for_hardware_parameters(&self) -> bool;

    /// Returns true if the sink prefers the channel layout of the stream.
    fn prefers_stream_channel_layout(&self) -> bool;

    /// Returns true if the current thread is the rendering thread.
    fn current_thread_is_rendering_thread(&self) -> bool;
}

/// A sink that can be restarted. Has no methods of its own.
pub trait RestartableAudioRendererSink: AudioRendererSink {}

/// A sink that can switch its output device.
pub trait SwitchableAudioRendererSink: RestartableAudioRendererSink {
    /// Switches to the device `device_id`, and calls `callback` with the result.
    fn switch_output_device(&mut self, device_id: &str, callback: OutputDeviceStatusCb);
}
