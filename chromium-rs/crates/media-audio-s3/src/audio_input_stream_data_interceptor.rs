// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_input_stream_data_interceptor.h` and `.cc`.
//!
//! The interceptor sits between an audio input stream and its client. It
//! forwards every call to the stream, and copies the audio data that the
//! stream delivers into a debug recorder, as well as to the client.
//!
//! The C++ class holds raw pointers to the stream and to the client callback,
//! which it does not own. In Rust the stream is owned by the interceptor, and
//! the client callback is shared through `Rc<RefCell<..>>`, because the trait
//! method `AudioInputStream::start` cannot keep a borrowed callback. For the
//! same reason, `start` is an inherent method here and the interceptor does
//! not implement [`AudioInputStream`]. The C++ `delete this` of `Close()` is
//! the drop of the owner, in Rust.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use media_audio_s2::audio_debug_recording_helper::AudioDebugRecorder;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s10::audio_io::{
    AudioInputCallback, AudioInputCallbackError, AudioInputStream, OpenOutcome,
};

/// `CreateDebugRecorderCB`: creates a recorder for each start.
pub type CreateDebugRecorderCb = Box<dyn Fn() -> Box<dyn AudioDebugRecorder>>;

/// `AudioInputStreamDataInterceptor`.
pub struct AudioInputStreamDataInterceptor {
    create_debug_recorder_cb: CreateDebugRecorderCb,
    debug_recorder: Option<Box<dyn AudioDebugRecorder>>,
    /// `stream_`. `None` after `close`.
    stream: Option<Box<dyn AudioInputStream>>,
    /// `callback_`. `None` when not started.
    callback: Option<Rc<RefCell<dyn AudioInputCallback>>>,
}

impl AudioInputStreamDataInterceptor {
    /// Creates the interceptor for `stream`.
    pub fn new(
        create_debug_recorder_cb: CreateDebugRecorderCb,
        stream: Box<dyn AudioInputStream>,
    ) -> Self {
        Self {
            create_debug_recorder_cb,
            debug_recorder: None,
            stream: Some(stream),
            callback: None,
        }
    }

    /// The stream, which must not be closed (`CHECK`-like use of `stream_`).
    fn stream_mut(&mut self) -> &mut dyn AudioInputStream {
        match self.stream.as_mut() {
            Some(stream) => stream.as_mut(),
            None => panic!("The stream is closed"),
        }
    }

    /// `Open`.
    pub fn open(&mut self) -> OpenOutcome {
        self.stream_mut().open()
    }

    /// `Start`. Creates the debug recorder, and starts the stream with this
    /// interceptor as its callback. The audio goes to `callback` and to the
    /// recorder.
    pub fn start(&mut self, callback: Rc<RefCell<dyn AudioInputCallback>>) {
        self.callback = Some(callback);
        self.debug_recorder = Some((self.create_debug_recorder_cb)());
        // The stream is taken out while it runs, because it is given `self`
        // as its callback.
        let mut stream = match self.stream.take() {
            Some(stream) => stream,
            None => panic!("The stream is closed"),
        };
        stream.start(self);
        self.stream = Some(stream);
    }

    /// `Stop`. Stops the stream, then drops the recorder and the callback.
    pub fn stop(&mut self) {
        self.stream_mut().stop();
        self.debug_recorder = None;
        self.callback = None;
    }

    /// `Close`. Closes the stream, then releases the debug recorder and the
    /// callback, as the C++ `delete this` does when it destroys the members.
    /// The stream is not used afterwards.
    pub fn close(&mut self) {
        if let Some(mut stream) = self.stream.take() {
            stream.close();
        }
        self.debug_recorder = None;
        self.callback = None;
    }

    /// `GetMaxVolume`.
    pub fn get_max_volume(&mut self) -> f64 {
        self.stream_mut().get_max_volume()
    }

    /// `SetVolume`.
    pub fn set_volume(&mut self, volume: f64) {
        self.stream_mut().set_volume(volume);
    }

    /// `GetVolume`.
    pub fn get_volume(&mut self) -> f64 {
        self.stream_mut().get_volume()
    }

    /// `IsMuted`.
    pub fn is_muted(&mut self) -> bool {
        self.stream_mut().is_muted()
    }

    /// `SetAutomaticGainControl`.
    pub fn set_automatic_gain_control(&mut self, enabled: bool) -> bool {
        self.stream_mut().set_automatic_gain_control(enabled)
    }

    /// `GetAutomaticGainControl`.
    pub fn get_automatic_gain_control(&mut self) -> bool {
        self.stream_mut().get_automatic_gain_control()
    }

    /// `SetOutputDeviceForAec`.
    pub fn set_output_device_for_aec(&mut self, output_device_id: &str) {
        self.stream_mut()
            .set_output_device_for_aec(output_device_id);
    }

    /// `GetUnderlyingStreamForTesting`. `None` after `close`.
    pub fn get_underlying_stream_for_testing(&self) -> Option<&dyn AudioInputStream> {
        self.stream.as_deref()
    }
}

impl AudioInputCallback for AudioInputStreamDataInterceptor {
    /// `OnData`. Passes the data to the client, then to the recorder. The
    /// recorder takes a bus, so a call without one is not recorded.
    fn on_data(
        &mut self,
        source: Option<&AudioBus>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: &AudioGlitchInfo,
    ) {
        if let Some(callback) = &self.callback {
            callback
                .borrow_mut()
                .on_data(source, capture_time, volume, audio_glitch_info);
        }
        if let (Some(recorder), Some(source)) = (&self.debug_recorder, source) {
            recorder.on_data(source);
        }
    }

    /// `OnError`.
    fn on_error(&mut self, error_code: AudioInputCallbackError) {
        if let Some(callback) = &self.callback {
            callback.borrow_mut().on_error(error_code);
        }
    }
}

#[cfg(test)]
mod tests;
