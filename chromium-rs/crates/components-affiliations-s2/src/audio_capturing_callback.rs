// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/mirroring/service/audio_capturing_callback.h` and `.cc`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use components_mirroring_s1::mirroring_logger::{MirroringLogger, SessionObserver};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s14::audio_capturer_source::{CaptureCallback, ErrorCode};

/// The callback that receives each captured block of audio: the copy of the
/// audio bus and the time it was recorded (`AudioDataCallback`).
pub type AudioDataCallback = Box<dyn Fn(Box<AudioBus<'static>>, TimeTicks) + Send + Sync>;

/// The callback that receives the first error: the error code and a message
/// that the caller owns (`ErrorCallback`).
pub type ErrorCallback = Box<dyn FnOnce(ErrorCode, String) + Send>;

/// `mirroring::AudioCapturingCallback`: copies the captured audio and passes it
/// on, and reports the first capture error.
pub struct AudioCapturingCallback {
    audio_data_callback: AudioDataCallback,
    /// Guards `error_callback_`, which may be consumed from multiple threads.
    error_callback: Mutex<Option<ErrorCallback>>,
    logger: MirroringLogger,
    has_captured: AtomicBool,
}

impl AudioCapturingCallback {
    /// `AudioCapturingCallback(audio_data_callback, error_callback, observer)`.
    /// The logger sends its messages to `observer`, and its tasks run on
    /// `queue`.
    ///
    /// # Panics
    ///
    /// Never, since `audio_data_callback` is a required argument: the C++
    /// `CHECK(!audio_data_callback_.is_null())` cannot fail.
    pub fn new(
        audio_data_callback: AudioDataCallback,
        error_callback: ErrorCallback,
        observer: Option<Arc<dyn SessionObserver>>,
        queue: &TaskQueue,
    ) -> Self {
        Self {
            audio_data_callback,
            error_callback: Mutex::new(Some(error_callback)),
            logger: MirroringLogger::new("AudioCapturingCallback", observer, queue),
            has_captured: AtomicBool::new(false),
        }
    }
}

impl CaptureCallback for AudioCapturingCallback {
    /// `OnCaptureStarted()`.
    fn on_capture_started(&self) {
        self.logger.log_info("OnCaptureStarted");
    }

    /// `Capture(audio_bus, audio_capture_time, glitch_info, volume)`.
    fn capture(
        &self,
        audio_source: &AudioBus<'_>,
        audio_capture_time: TimeTicks,
        _glitch_info: &AudioGlitchInfo,
        volume: f64,
    ) {
        if !self.has_captured.swap(true, Ordering::SeqCst) {
            self.logger
                .log_info(&format!("first Capture(): volume = {volume:.6}"));
        }
        // The audio bus of the source is transient, and the data goes to the
        // encoding thread, so it is copied here.
        let mut captured_audio = Box::new(AudioBus::create(
            audio_source.channels(),
            audio_source.frames(),
        ));
        audio_source.copy_to(&mut captured_audio);
        (self.audio_data_callback)(captured_audio, audio_capture_time);
    }

    /// `OnCaptureError(code, message)`. Only the first call runs the error
    /// callback.
    fn on_capture_error(&self, code: ErrorCode, message: &str) {
        // Take the callback under the lock, so that concurrent calls from
        // different threads run it at most once, then run it without the lock.
        let error_callback = match self.error_callback.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        if let Some(error_callback) = error_callback {
            error_callback(
                code,
                format!(
                    "AudioCaptureError occurred, code: {}, message: {message}",
                    code as i32
                ),
            );
        }
    }

    /// `OnCaptureMuted(is_muted)`.
    fn on_capture_muted(&self, is_muted: bool) {
        self.logger.log_info(&format!(
            "OnCaptureMuted, is_muted = {}",
            i32::from(is_muted)
        ));
    }
}
