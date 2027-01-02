// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/eval_audio_controller.h` and
//! `eval_audio_controller.cc`.
//!
//! [`EvalAudioController`] is an in-memory [`AudioController`] for tests and
//! evaluation harnesses. It injects canned audio into its observers, and it
//! records the playback audio in memory.
//!
//! Differences from the C++:
//!
//! - The C++ methods change the members without a `const` check, so the state
//!   is in `Cell` and `RefCell`. A `RefCell` borrow is ended before an observer
//!   runs, so an observer may call back into the controller.
//! - `GetWeakPtr()` is [`EvalAudioController::get_weak_ptr`], which takes the
//!   `Rc` that owns the controller.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

use chrome_browser_s8::ttc::app::public::audio_envelope::AudioEnvelopeExtractor;
use chromium_base::observers::ObserverList;
use media_base_s1::audio_parameters::{AudioParameters, Format};
use media_base_s1::channel_layout::ChannelLayoutConfig;

use crate::ttc_app_audio_controller::{
    frames_to_ceiling_time_delta, AudioController, AudioControllerObserver,
};

/// The playback sample rate of `PlayAudio(pcm_data)`, in hertz.
const DEFAULT_PLAYBACK_SAMPLE_RATE: i32 = 24000;

/// The sample rate of the injected captured audio, in hertz.
const CAPTURED_AUDIO_SAMPLE_RATE: i32 = 16000;

/// `ttc::EvalAudioController`: an in-memory audio controller for evaluation.
pub struct EvalAudioController {
    /// `is_capturing_`.
    is_capturing: Cell<bool>,
    /// `recorded_audio_`: the playback audio, as it was played.
    recorded_audio: RefCell<Vec<i16>>,
    /// `audio_envelope_extractor_`.
    audio_envelope_extractor: RefCell<AudioEnvelopeExtractor>,
    /// `observers_`.
    observers: ObserverList<dyn AudioControllerObserver>,
}

impl EvalAudioController {
    /// `EvalAudioController()`.
    pub fn new() -> Self {
        Self {
            is_capturing: Cell::new(false),
            recorded_audio: RefCell::new(Vec::new()),
            audio_envelope_extractor: RefCell::new(AudioEnvelopeExtractor::new()),
            observers: ObserverList::default(),
        }
    }

    /// `InjectCapturedAudio(base::span<const int16_t>)`: injects PCM16 mono
    /// 16 kHz samples into the observers, with their RMS energy, from 0.0 to
    /// 1.0.
    pub fn inject_captured_audio(&self, pcm_data: &[i16]) {
        if pcm_data.is_empty() {
            return;
        }
        let mut sum_squares: f32 = 0.0;
        for &sample in pcm_data {
            let normalized = f32::from(sample) / 32768.0;
            sum_squares += normalized * normalized;
        }
        let rms = (sum_squares / pcm_data.len() as f32).sqrt();
        // `std::min(1.0f, rms * 3.0f)`.
        let scaled = rms * 3.0;
        let energy = if scaled < 1.0 { scaled } else { 1.0 };
        let params = AudioParameters::new(
            Format::PcmLowLatency,
            ChannelLayoutConfig::mono(),
            CAPTURED_AUDIO_SAMPLE_RATE,
            pcm_data.len() as i32,
        );
        self.observers
            .notify(|observer| observer.on_captured_audio(pcm_data, &params, energy));
    }

    /// `recorded_audio()`: the playback audio recorded so far.
    pub fn recorded_audio(&self) -> Ref<'_, Vec<i16>> {
        self.recorded_audio.borrow()
    }

    /// `TakeRecordedAudio()`: returns the recorded audio and empties the record.
    pub fn take_recorded_audio(&self) -> Vec<i16> {
        std::mem::take(&mut *self.recorded_audio.borrow_mut())
    }

    /// `GetWeakPtr()`: a weak pointer to this controller. The controller must
    /// be in an `Rc`, which owns it.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

impl Default for EvalAudioController {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioController for EvalAudioController {
    fn add_observer(&self, observer: Rc<dyn AudioControllerObserver>) {
        self.observers.add(&observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn AudioControllerObserver>) {
        self.observers.remove(observer);
    }

    fn start_capture(&self, _device_id: &str) {
        if self.is_capturing.get() {
            return;
        }
        self.is_capturing.set(true);
        self.observers
            .notify(|observer| observer.on_capture_started());
    }

    fn stop_capture(&self) {
        if !self.is_capturing.get() {
            return;
        }
        self.is_capturing.set(false);
        self.observers
            .notify(|observer| observer.on_capture_stopped());
    }

    fn is_capturing(&self) -> bool {
        self.is_capturing.get()
    }

    fn play_audio_with_params(&self, pcm_data: &[i16], params: &AudioParameters) {
        self.recorded_audio.borrow_mut().extend_from_slice(pcm_data);
        if pcm_data.is_empty() {
            return;
        }
        let envelope = self.audio_envelope_extractor.borrow_mut().extract(pcm_data);
        self.observers
            .notify(|observer| observer.on_model_audio_envelope_ready(&envelope));
        // CHECK_GT(params.sample_rate(), 0).
        assert!(
            params.sample_rate() > 0,
            "EvalAudioController::PlayAudio: no sample rate"
        );
        let played_duration =
            frames_to_ceiling_time_delta(pcm_data.len() as i64, params.sample_rate());
        // PlayAudio() plays the chunk at once, so the queue is drained.
        self.observers.notify(|observer| {
            observer.on_playback_progress(played_duration, /*did_fully_drain_queue=*/ true)
        });
    }

    fn play_audio(&self, pcm_data: &[i16]) {
        // `std::max<int>(1, static_cast<int>(pcm_data.size()))`.
        let frames_per_buffer = (pcm_data.len() as i32).max(1);
        let params = AudioParameters::new(
            Format::PcmLowLatency,
            ChannelLayoutConfig::mono(),
            DEFAULT_PLAYBACK_SAMPLE_RATE,
            frames_per_buffer,
        );
        self.play_audio_with_params(pcm_data, &params);
    }

    fn clear_playback_queue(&self) {
        self.recorded_audio.borrow_mut().clear();
        self.audio_envelope_extractor.borrow_mut().reset();
    }

    fn stop_playback(&self) {
        self.audio_envelope_extractor.borrow_mut().reset();
    }

    /// Always false: `play_audio` plays each chunk at once, and reports the
    /// progress synchronously, so nothing is ever queued.
    fn is_playing(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use std::cell::RefCell;

    /// Records what the observer gets.
    #[derive(Default)]
    struct Recorder {
        capture_started: Cell<u32>,
        capture_stopped: Cell<u32>,
        envelopes: Cell<u32>,
        progress: RefCell<Vec<(TimeDelta, bool)>>,
        captured_energy: RefCell<Vec<f32>>,
        captured_rate: Cell<i32>,
        captured_samples: RefCell<Vec<i16>>,
    }

    impl AudioControllerObserver for Recorder {
        fn on_captured_audio(&self, pcm_data: &[i16], params: &AudioParameters, energy: f32) {
            self.captured_energy.borrow_mut().push(energy);
            self.captured_rate.set(params.sample_rate());
            self.captured_samples
                .borrow_mut()
                .extend_from_slice(pcm_data);
        }

        fn on_capture_started(&self) {
            self.capture_started.set(self.capture_started.get() + 1);
        }

        fn on_capture_stopped(&self) {
            self.capture_stopped.set(self.capture_stopped.get() + 1);
        }

        fn on_model_audio_envelope_ready(
            &self,
            _envelope: &chrome_browser_s8::ttc::app::public::audio_envelope::AudioEnvelope,
        ) {
            self.envelopes.set(self.envelopes.get() + 1);
        }

        fn on_playback_progress(&self, played_duration: TimeDelta, did_fully_drain_queue: bool) {
            self.progress
                .borrow_mut()
                .push((played_duration, did_fully_drain_queue));
        }
    }

    fn observed() -> (Rc<EvalAudioController>, Rc<Recorder>) {
        let controller = Rc::new(EvalAudioController::new());
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn AudioControllerObserver> = recorder.clone();
        controller.add_observer(observer);
        (controller, recorder)
    }

    #[test]
    fn capture_notifies_only_on_change() {
        let (controller, recorder) = observed();
        assert!(!controller.is_capturing());
        controller.start_capture("");
        controller.start_capture("");
        assert!(controller.is_capturing());
        assert_eq!(recorder.capture_started.get(), 1);
        controller.stop_capture();
        controller.stop_capture();
        assert!(!controller.is_capturing());
        assert_eq!(recorder.capture_stopped.get(), 1);
    }

    #[test]
    fn play_audio_records_and_reports_progress() {
        let (controller, recorder) = observed();
        // 24000 frames at 24 kHz is one second.
        let samples = vec![100_i16; 24000];
        controller.play_audio(&samples);
        assert_eq!(controller.recorded_audio().len(), 24000);
        assert_eq!(recorder.envelopes.get(), 1);
        assert_eq!(
            *recorder.progress.borrow(),
            vec![(TimeDelta::from_secs(1), true)]
        );
        assert!(!controller.is_playing());
    }

    #[test]
    fn empty_playback_records_nothing_and_notifies_nothing() {
        let (controller, recorder) = observed();
        controller.play_audio(&[]);
        assert!(controller.recorded_audio().is_empty());
        assert_eq!(recorder.envelopes.get(), 0);
        assert!(recorder.progress.borrow().is_empty());
    }

    #[test]
    fn clear_and_take_empty_the_record() {
        let (controller, _recorder) = observed();
        controller.play_audio(&[1, 2, 3]);
        controller.clear_playback_queue();
        assert!(controller.recorded_audio().is_empty());

        controller.play_audio(&[4, 5]);
        assert_eq!(controller.take_recorded_audio(), vec![4, 5]);
        assert!(controller.recorded_audio().is_empty());
    }

    #[test]
    fn injected_silence_has_no_energy_and_full_scale_is_capped() {
        let (controller, recorder) = observed();
        controller.inject_captured_audio(&[0; 160]);
        // RMS 0.5 gives 1.5 after scaling, which is capped at 1.0.
        controller.inject_captured_audio(&[16384; 160]);
        assert_eq!(*recorder.captured_energy.borrow(), vec![0.0, 1.0]);
        assert_eq!(recorder.captured_rate.get(), 16000);
        assert_eq!(recorder.captured_samples.borrow().len(), 320);
    }

    #[test]
    fn injected_empty_audio_notifies_nothing() {
        let (controller, recorder) = observed();
        controller.inject_captured_audio(&[]);
        assert!(recorder.captured_energy.borrow().is_empty());
    }

    #[test]
    fn stop_playback_and_weak_pointer() {
        let (controller, _recorder) = observed();
        controller.stop_playback();
        let weak = controller.get_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(controller);
        assert!(weak.upgrade().is_none());
    }
}
