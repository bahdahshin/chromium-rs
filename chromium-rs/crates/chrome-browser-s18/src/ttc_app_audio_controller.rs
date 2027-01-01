// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/app/public/audio_controller.h` and
//! `audio_controller.cc`.
//!
//! `AudioController` is an interface. Its implementations are in other files.

use std::rc::Rc;

use chrome_browser_s8::ttc::app::public::audio_envelope::AudioEnvelope;
use chromium_base::time::TimeDelta;
use components_critical_actions_s1::ttc_error_codes::ErrorCode;
use media_base_s1::audio_parameters::AudioParameters;

/// `ttc::AudioController::Observer`. Every method has an empty default, as in
/// the C++ class.
pub trait AudioControllerObserver {
    /// Called with each chunk of captured microphone audio, in the format of
    /// `AudioControllerImpl::GetBackendInputAudioParameters()` (16 kHz mono
    /// PCM16). `energy` is the RMS energy, from 0.0 to 1.0. Only called between
    /// `on_capture_started()` and `on_capture_stopped()`, including while the
    /// device is muted, when the audio is silence.
    fn on_captured_audio(&self, _pcm_data: &[i16], _params: &AudioParameters, _energy: f32) {}

    /// Called once `start_capture()` has requested the capture stream.
    fn on_capture_started(&self) {}

    /// Called when capture stops. No more captured audio is delivered after
    /// this.
    fn on_capture_stopped(&self) {}

    /// Called when the system mutes or unmutes the capture device. A muted
    /// device keeps delivering audio as silence. `at_stream_start` is true when
    /// the device was already muted as the stream opened.
    fn on_capture_muted(&self, _muted: bool, _at_stream_start: bool) {}

    /// Called when acoustic envelope and lookahead segments are extracted for a
    /// queued playback chunk.
    fn on_model_audio_envelope_ready(&self, _envelope: &AudioEnvelope) {}

    /// Called as queued playback audio is rendered, with the duration of the
    /// audio just played and whether the playback queue has been fully drained.
    fn on_playback_progress(&self, _played_duration: TimeDelta, _did_fully_drain_queue: bool) {}

    /// Called when an audio capture error occurs.
    fn on_audio_error(&self, _error: ErrorCode) {}

    /// Called when an audio playback or render error occurs.
    fn on_playback_error(&self) {}
}

/// `ttc::AudioController::FramesToCeilingTimeDelta`: the duration of `frames`
/// rendered at `sample_rate`, rounded up so that the played duration never
/// under-reports the rendered audio.
///
/// # Panics
///
/// Panics if `frames` is negative or `sample_rate` is not positive, as the C++
/// `CHECK`s do.
pub fn frames_to_ceiling_time_delta(frames: i64, sample_rate: i32) -> TimeDelta {
    assert!(frames >= 0, "FramesToCeilingTimeDelta: negative frames");
    assert!(sample_rate > 0, "FramesToCeilingTimeDelta: no sample rate");
    const MICROSECONDS_PER_SECOND: f64 = 1_000_000.0;
    let micros = (frames as f64 * MICROSECONDS_PER_SECOND / f64::from(sample_rate)).ceil();
    TimeDelta::from_micros(micros as i64)
}

/// `ttc::AudioController`.
pub trait AudioController {
    fn add_observer(&self, observer: Rc<dyn AudioControllerObserver>);
    fn remove_observer(&self, observer: &Rc<dyn AudioControllerObserver>);

    /// Starts capturing microphone audio from `device_id`, or the default
    /// device if it is empty. The capture stream opens only after the device
    /// parameters have been received.
    fn start_capture(&self, device_id: &str);

    /// Stops capturing. Audio that was captured but not yet delivered is
    /// dropped.
    fn stop_capture(&self);

    /// Whether capture has been started and not stopped since.
    fn is_capturing(&self) -> bool;

    /// Enqueues signed PCM16 audio to be rendered with `params`.
    fn play_audio_with_params(&self, pcm_data: &[i16], params: &AudioParameters);

    /// Enqueues audio using the default 24 kHz mono PCM16 parameters.
    fn play_audio(&self, pcm_data: &[i16]);

    /// Instantly flushes all queued playback audio, for barge-in.
    fn clear_playback_queue(&self);

    fn stop_playback(&self);

    fn is_playing(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_up_to_microseconds() {
        // 24 kHz: one frame is 41.67 microseconds, which rounds up to 42.
        assert_eq!(
            frames_to_ceiling_time_delta(1, 24_000),
            TimeDelta::from_micros(42)
        );
        assert_eq!(
            frames_to_ceiling_time_delta(24_000, 24_000),
            TimeDelta::from_secs(1)
        );
        assert_eq!(
            frames_to_ceiling_time_delta(0, 16_000),
            TimeDelta::from_micros(0)
        );
        assert_eq!(
            frames_to_ceiling_time_delta(3, 16_000),
            TimeDelta::from_micros(188)
        );
    }

    #[test]
    #[should_panic]
    fn negative_frames_panic() {
        let _ = frames_to_ceiling_time_delta(-1, 16_000);
    }

    #[test]
    #[should_panic]
    fn zero_sample_rate_panics() {
        let _ = frames_to_ceiling_time_delta(1, 0);
    }
}
