// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_audio_module.{h,cc}`.
//!
//! `webrtc::AudioDeviceModule` and `webrtc::AudioTransport` are not in the
//! source tree, so [`AudioDeviceModule`] and [`AudioTransport`] are local
//! traits with the methods that this class overrides. They were written from
//! the C++ class, and were not compared with the WebRTC headers.
//!
//! The C++ object is shared by reference count, so every method takes `&self`,
//! and the state is in a `Mutex` or a `RefCell`. The audio task runner posts
//! tasks that keep the module alive, as `scoped_refptr` does. The poll timer
//! keeps only a weak pointer, as `base::Unretained` does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::{Mutex, MutexGuard, PoisonError};

use chromium_base::time::{TimeDelta, TimeTicks};
use components_lens_s1::thread_wrapper::SingleThreadTaskRunner;

use crate::time_ticks_now;

/// The sampling rate of the audio, in hertz.
const K_SAMPLING_RATE: i32 = 48_000;

/// The length of one frame of audio, in milliseconds.
const K_FRAME_LENGTH_MS: i64 = 10;

/// The number of samples in one channel of one frame.
const K_SAMPLES_PER_FRAME: usize = (K_SAMPLING_RATE as usize) * (K_FRAME_LENGTH_MS as usize) / 1000;

/// How often the audio is polled from the source.
const K_POLL_INTERVAL: TimeDelta = TimeDelta::from_millis(3 * K_FRAME_LENGTH_MS);

const K_CHANNELS: usize = 2;
const K_BYTES_PER_SAMPLE: usize = 2;

/// The most frames that are pulled in one poll. Longer delays are cut, which
/// avoids a burst after a heavy thread delay or a wake from sleep.
const K_MAX_FRAMES_PER_POLL: i64 = 10;

/// `webrtc::AudioDeviceModule::AudioLayer`. The values are not used here.
pub type AudioLayer = i32;

/// `webrtc::AudioDeviceModule::WindowsDeviceType`. The values are not used here.
pub type WindowsDeviceType = i32;

/// `webrtc::AudioTransport`: receives the audio that is played.
pub trait AudioTransport {
    /// `PullRenderData()`: fills `audio_data` with `number_of_frames` frames of
    /// `number_of_channels` channels, in the given format.
    #[allow(clippy::too_many_arguments)]
    fn pull_render_data(
        &mut self,
        bits_per_sample: i32,
        sample_rate: i32,
        number_of_channels: usize,
        number_of_frames: usize,
        audio_data: &mut [u8],
        elapsed_time_ms: &mut i64,
        ntp_time_ms: &mut i64,
    );
}

/// `webrtc::AudioDeviceModule`: the audio devices that WebRTC uses.
///
/// Methods that return an `int32_t` return 0 on success, as in C++. The
/// overloads of `SetPlayoutDevice` and `SetRecordingDevice` that take a
/// `WindowsDeviceType` are `set_playout_device_windows` and
/// `set_recording_device_windows`.
pub trait AudioDeviceModule {
    fn active_audio_layer(&self, audio_layer: &mut AudioLayer) -> i32;
    fn register_audio_callback(
        &self,
        audio_callback: Option<Weak<RefCell<dyn AudioTransport>>>,
    ) -> i32;
    fn init(&self) -> i32;
    fn terminate(&self) -> i32;
    fn initialized(&self) -> bool;
    fn playout_devices(&self) -> i16;
    fn recording_devices(&self) -> i16;
    fn playout_device_name(&self, index: u16, name: &mut [u8], guid: &mut [u8]) -> i32;
    fn recording_device_name(&self, index: u16, name: &mut [u8], guid: &mut [u8]) -> i32;
    fn set_playout_device(&self, index: u16) -> i32;
    fn set_playout_device_windows(&self, device: WindowsDeviceType) -> i32;
    fn set_recording_device(&self, index: u16) -> i32;
    fn set_recording_device_windows(&self, device: WindowsDeviceType) -> i32;
    fn playout_is_available(&self, available: &mut bool) -> i32;
    fn init_playout(&self) -> i32;
    fn playout_is_initialized(&self) -> bool;
    fn recording_is_available(&self, available: &mut bool) -> i32;
    fn init_recording(&self) -> i32;
    fn recording_is_initialized(&self) -> bool;
    fn start_playout(&self) -> i32;
    fn stop_playout(&self) -> i32;
    fn playing(&self) -> bool;
    fn start_recording(&self) -> i32;
    fn stop_recording(&self) -> i32;
    fn recording(&self) -> bool;
    fn init_speaker(&self) -> i32;
    fn speaker_is_initialized(&self) -> bool;
    fn init_microphone(&self) -> i32;
    fn microphone_is_initialized(&self) -> bool;
    fn speaker_volume_is_available(&self, available: &mut bool) -> i32;
    fn set_speaker_volume(&self, volume: u32) -> i32;
    fn speaker_volume(&self, volume: &mut u32) -> i32;
    fn max_speaker_volume(&self, max_volume: &mut u32) -> i32;
    fn min_speaker_volume(&self, min_volume: &mut u32) -> i32;
    fn microphone_volume_is_available(&self, available: &mut bool) -> i32;
    fn set_microphone_volume(&self, volume: u32) -> i32;
    fn microphone_volume(&self, volume: &mut u32) -> i32;
    fn max_microphone_volume(&self, max_volume: &mut u32) -> i32;
    fn min_microphone_volume(&self, min_volume: &mut u32) -> i32;
    fn speaker_mute_is_available(&self, available: &mut bool) -> i32;
    fn set_speaker_mute(&self, enable: bool) -> i32;
    fn speaker_mute(&self, enabled: &mut bool) -> i32;
    fn microphone_mute_is_available(&self, available: &mut bool) -> i32;
    fn set_microphone_mute(&self, enable: bool) -> i32;
    fn microphone_mute(&self, enabled: &mut bool) -> i32;
    fn stereo_playout_is_available(&self, available: &mut bool) -> i32;
    fn set_stereo_playout(&self, enable: bool) -> i32;
    fn stereo_playout(&self, enabled: &mut bool) -> i32;
    fn stereo_recording_is_available(&self, available: &mut bool) -> i32;
    fn set_stereo_recording(&self, enable: bool) -> i32;
    fn stereo_recording(&self, enabled: &mut bool) -> i32;
    fn playout_delay(&self, delay_ms: &mut u16) -> i32;
    fn built_in_aec_is_available(&self) -> bool;
    fn built_in_agc_is_available(&self) -> bool;
    fn built_in_ns_is_available(&self) -> bool;
    fn enable_built_in_aec(&self, enable: bool) -> i32;
    fn enable_built_in_agc(&self, enable: bool) -> i32;
    fn enable_built_in_ns(&self, enable: bool) -> i32;
}

/// `NOTREACHED()` in a method that returns an error code. The C++ function has
/// no return after `NOTREACHED()`, so calling it is undefined there. Here the
/// call is a debug assertion, and the result is -1.
fn not_reached(function: &str) -> i32 {
    debug_assert!(false, "NOTREACHED in {function}");
    -1
}

/// The state that `lock_` guards in C++.
#[derive(Default)]
struct AudioState {
    initialized: bool,
    playing: bool,
    /// The transport is `None` when it was never registered.
    audio_transport: Option<Weak<RefCell<dyn AudioTransport>>>,
}

/// Stops the poll timer when it is dropped. The scheduled polls see the flag and
/// do nothing.
struct PollTimer {
    stopped: Rc<Cell<bool>>,
}

impl Drop for PollTimer {
    fn drop(&mut self) {
        self.stopped.set(true);
    }
}

/// Schedules the next poll on `runner`, one interval from now. The poll keeps
/// running until the timer's flag is set, or the module is gone.
fn schedule_poll(
    runner: Rc<dyn SingleThreadTaskRunner>,
    module: Weak<WebrtcAudioModule>,
    stopped: Rc<Cell<bool>>,
) {
    let next_runner = Rc::clone(&runner);
    runner.post_delayed_task(
        K_POLL_INTERVAL,
        Box::new(move || {
            if stopped.get() {
                return;
            }
            let Some(module) = module.upgrade() else {
                return;
            };
            module.poll_from_source();
            schedule_poll(next_runner, Rc::downgrade(&module), stopped);
        }),
    );
}

/// `WebrtcAudioModule`: an audio device that plays the audio of the host, and
/// asks the transport for it at the rate of the frames.
pub struct WebrtcAudioModule {
    /// The module itself, which posted tasks use to keep it alive.
    self_ref: Weak<WebrtcAudioModule>,
    audio_task_runner: RefCell<Option<Rc<dyn SingleThreadTaskRunner>>>,
    /// `lock_`. The transport is used while it is held, as in C++.
    lock: Mutex<AudioState>,
    /// The poll timer. It is used only on the audio task runner.
    poll_timer: RefCell<Option<PollTimer>>,
    /// `last_poll_time_`: `start_time + frames_pulled * 10ms`. It decides how
    /// many frames to pull next. It is not under `lock_`: only the audio task
    /// runner reads and writes it, as in C++. This keeps the start task from
    /// taking `lock_`, which `start_playout()` holds while it posts that task.
    last_poll_time: Cell<TimeTicks>,
}

impl WebrtcAudioModule {
    /// `WebrtcAudioModule()`. The module is shared, so it is returned in an `Rc`.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|self_ref| Self {
            self_ref: self_ref.clone(),
            audio_task_runner: RefCell::new(None),
            lock: Mutex::new(AudioState::default()),
            poll_timer: RefCell::new(None),
            last_poll_time: Cell::new(TimeTicks::default()),
        })
    }

    fn state(&self) -> MutexGuard<'_, AudioState> {
        // The C++ lock does not poison, so a panic elsewhere does not stop it.
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `SetAudioTaskRunner()`: sets the runner that does the audio. It is set
    /// once.
    pub fn set_audio_task_runner(&self, audio_task_runner: Rc<dyn SingleThreadTaskRunner>) {
        debug_assert!(self.audio_task_runner.borrow().is_none());
        *self.audio_task_runner.borrow_mut() = Some(audio_task_runner);
    }

    /// `StartPlayoutOnAudioThread()`: starts the poll timer on the audio runner.
    fn start_playout_on_audio_thread(&self) {
        let runner = self.audio_task_runner.borrow().clone();
        debug_assert!(runner
            .as_ref()
            .is_some_and(|runner| runner.belongs_to_current_thread()));
        self.last_poll_time.set(time_ticks_now());

        if let Some(runner) = runner {
            let stopped = Rc::new(Cell::new(false));
            // Replacing the timer stops the old one.
            *self.poll_timer.borrow_mut() = Some(PollTimer {
                stopped: Rc::clone(&stopped),
            });
            schedule_poll(runner, self.self_ref.clone(), stopped);
        }
    }

    /// `StopPlayoutOnAudioThread()`: stops the poll timer.
    fn stop_playout_on_audio_thread(&self) {
        debug_assert!(self
            .audio_task_runner
            .borrow()
            .as_ref()
            .is_some_and(|runner| runner.belongs_to_current_thread()));
        // Dropping the timer stops the polls. Dropping it does not run any code
        // that uses the module, so the borrow can be held here.
        *self.poll_timer.borrow_mut() = None;
    }

    /// `PollFromSource()`: pulls the frames that are due from the transport.
    fn poll_from_source(&self) {
        debug_assert!(self
            .audio_task_runner
            .borrow()
            .as_ref()
            .is_some_and(|runner| runner.belongs_to_current_thread()));

        let state = self.state();
        let now = time_ticks_now();
        let Some(transport) = state.audio_transport.as_ref().and_then(Weak::upgrade) else {
            self.last_poll_time.set(now);
            return;
        };

        let elapsed = now - self.last_poll_time.get();
        // The whole number of frames that have passed, as base::TimeDelta::IntDiv.
        let mut frames_to_pull = elapsed.in_micros() / (K_FRAME_LENGTH_MS * 1000);
        if frames_to_pull <= 0 {
            return;
        }

        // Cap the frames, and then start again from now, dropping the backlog.
        let mut capped = false;
        if frames_to_pull > K_MAX_FRAMES_PER_POLL {
            frames_to_pull = K_MAX_FRAMES_PER_POLL;
            capped = true;
        }

        for _ in 0..frames_to_pull {
            let mut elapsed_time_ms: i64 = -1;
            let mut ntp_time_ms: i64 = -1;
            let mut data = [0u8; K_BYTES_PER_SAMPLE * K_CHANNELS * K_SAMPLES_PER_FRAME];
            let bits_per_sample = i32::try_from(K_BYTES_PER_SAMPLE * 8).unwrap_or(16);
            transport.borrow_mut().pull_render_data(
                bits_per_sample,
                K_SAMPLING_RATE,
                K_CHANNELS,
                K_SAMPLES_PER_FRAME,
                &mut data,
                &mut elapsed_time_ms,
                &mut ntp_time_ms,
            );
        }

        if capped {
            self.last_poll_time.set(now);
        } else {
            // Advance by the time of the pulled frames, not to `now`. The
            // remainder rolls over to the next poll, so the audio is not drifting.
            let pulled = TimeDelta::from_millis(frames_to_pull * K_FRAME_LENGTH_MS);
            self.last_poll_time.set(self.last_poll_time.get() + pulled);
        }
    }
}

impl AudioDeviceModule for WebrtcAudioModule {
    fn active_audio_layer(&self, _audio_layer: &mut AudioLayer) -> i32 {
        not_reached("ActiveAudioLayer")
    }

    fn register_audio_callback(
        &self,
        audio_transport: Option<Weak<RefCell<dyn AudioTransport>>>,
    ) -> i32 {
        self.state().audio_transport = audio_transport;
        0
    }

    fn init(&self) -> i32 {
        self.state().initialized = true;
        0
    }

    fn terminate(&self) -> i32 {
        self.state().initialized = false;
        0
    }

    fn initialized(&self) -> bool {
        self.state().initialized
    }

    fn playout_devices(&self) -> i16 {
        0
    }

    fn recording_devices(&self) -> i16 {
        0
    }

    fn playout_device_name(&self, _index: u16, _name: &mut [u8], _guid: &mut [u8]) -> i32 {
        0
    }

    fn recording_device_name(&self, _index: u16, _name: &mut [u8], _guid: &mut [u8]) -> i32 {
        0
    }

    fn set_playout_device(&self, _index: u16) -> i32 {
        0
    }

    fn set_playout_device_windows(&self, _device: WindowsDeviceType) -> i32 {
        0
    }

    fn set_recording_device(&self, _index: u16) -> i32 {
        0
    }

    fn set_recording_device_windows(&self, _device: WindowsDeviceType) -> i32 {
        0
    }

    fn playout_is_available(&self, _available: &mut bool) -> i32 {
        not_reached("PlayoutIsAvailable")
    }

    fn init_playout(&self) -> i32 {
        0
    }

    fn playout_is_initialized(&self) -> bool {
        self.state().initialized
    }

    fn recording_is_available(&self, _available: &mut bool) -> i32 {
        not_reached("RecordingIsAvailable")
    }

    fn init_recording(&self) -> i32 {
        0
    }

    fn recording_is_initialized(&self) -> bool {
        false
    }

    fn start_playout(&self) -> i32 {
        let mut state = self.state();
        if !state.playing {
            let runner = self.audio_task_runner.borrow().clone();
            let module = self.self_ref.upgrade();
            if let (Some(runner), Some(module)) = (runner, module) {
                // The task keeps the module alive until it has run.
                runner.post_task(Box::new(move || module.start_playout_on_audio_thread()));
                state.playing = true;
            }
        }
        0
    }

    fn stop_playout(&self) -> i32 {
        let mut state = self.state();
        if state.playing {
            let runner = self.audio_task_runner.borrow().clone();
            let module = self.self_ref.upgrade();
            if let (Some(runner), Some(module)) = (runner, module) {
                runner.post_task(Box::new(move || module.stop_playout_on_audio_thread()));
            }
            state.playing = false;
        }
        0
    }

    fn playing(&self) -> bool {
        self.state().playing
    }

    fn start_recording(&self) -> i32 {
        0
    }

    fn stop_recording(&self) -> i32 {
        0
    }

    fn recording(&self) -> bool {
        false
    }

    fn init_speaker(&self) -> i32 {
        0
    }

    fn speaker_is_initialized(&self) -> bool {
        false
    }

    fn init_microphone(&self) -> i32 {
        0
    }

    fn microphone_is_initialized(&self) -> bool {
        false
    }

    fn speaker_volume_is_available(&self, _available: &mut bool) -> i32 {
        not_reached("SpeakerVolumeIsAvailable")
    }

    fn set_speaker_volume(&self, _volume: u32) -> i32 {
        not_reached("SetSpeakerVolume")
    }

    fn speaker_volume(&self, _volume: &mut u32) -> i32 {
        not_reached("SpeakerVolume")
    }

    fn max_speaker_volume(&self, _max_volume: &mut u32) -> i32 {
        not_reached("MaxSpeakerVolume")
    }

    fn min_speaker_volume(&self, _min_volume: &mut u32) -> i32 {
        not_reached("MinSpeakerVolume")
    }

    fn microphone_volume_is_available(&self, _available: &mut bool) -> i32 {
        not_reached("MicrophoneVolumeIsAvailable")
    }

    fn set_microphone_volume(&self, _volume: u32) -> i32 {
        not_reached("SetMicrophoneVolume")
    }

    fn microphone_volume(&self, _volume: &mut u32) -> i32 {
        not_reached("MicrophoneVolume")
    }

    fn max_microphone_volume(&self, _max_volume: &mut u32) -> i32 {
        not_reached("MaxMicrophoneVolume")
    }

    fn min_microphone_volume(&self, _min_volume: &mut u32) -> i32 {
        not_reached("MinMicrophoneVolume")
    }

    fn speaker_mute_is_available(&self, _available: &mut bool) -> i32 {
        not_reached("SpeakerMuteIsAvailable")
    }

    fn set_speaker_mute(&self, _enable: bool) -> i32 {
        not_reached("SetSpeakerMute")
    }

    fn speaker_mute(&self, _enabled: &mut bool) -> i32 {
        not_reached("SpeakerMute")
    }

    fn microphone_mute_is_available(&self, _available: &mut bool) -> i32 {
        not_reached("MicrophoneMuteIsAvailable")
    }

    fn set_microphone_mute(&self, _enable: bool) -> i32 {
        not_reached("SetMicrophoneMute")
    }

    fn microphone_mute(&self, _enabled: &mut bool) -> i32 {
        not_reached("MicrophoneMute")
    }

    fn stereo_playout_is_available(&self, available: &mut bool) -> i32 {
        *available = true;
        0
    }

    fn set_stereo_playout(&self, enable: bool) -> i32 {
        debug_assert!(enable);
        0
    }

    fn stereo_playout(&self, _enabled: &mut bool) -> i32 {
        not_reached("StereoPlayout")
    }

    fn stereo_recording_is_available(&self, available: &mut bool) -> i32 {
        *available = false;
        0
    }

    fn set_stereo_recording(&self, _enable: bool) -> i32 {
        0
    }

    fn stereo_recording(&self, _enabled: &mut bool) -> i32 {
        not_reached("StereoRecording")
    }

    fn playout_delay(&self, delay_ms: &mut u16) -> i32 {
        *delay_ms = 0;
        0
    }

    fn built_in_aec_is_available(&self) -> bool {
        false
    }

    fn built_in_agc_is_available(&self) -> bool {
        false
    }

    fn built_in_ns_is_available(&self) -> bool {
        false
    }

    fn enable_built_in_aec(&self, _enable: bool) -> i32 {
        not_reached("EnableBuiltInAEC")
    }

    fn enable_built_in_agc(&self, _enable: bool) -> i32 {
        not_reached("EnableBuiltInAGC")
    }

    fn enable_built_in_ns(&self, _enable: bool) -> i32 {
        not_reached("EnableBuiltInNS")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A task runner that runs each task as soon as it is posted, on the test
    /// thread. The delayed tasks are kept, and never run.
    #[derive(Default)]
    struct ImmediateTaskRunner {
        delayed_tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SingleThreadTaskRunner for ImmediateTaskRunner {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            task();
        }

        fn post_delayed_task(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) {
            self.delayed_tasks.borrow_mut().push(task);
        }

        fn post_delayed_task_at(&self, _target_time: TimeTicks, task: Box<dyn FnOnce()>) {
            self.delayed_tasks.borrow_mut().push(task);
        }

        fn belongs_to_current_thread(&self) -> bool {
            true
        }
    }

    #[test]
    fn start_and_stop_playout_with_immediate_runner_does_not_deadlock() {
        let module = WebrtcAudioModule::new();
        let runner = Rc::new(ImmediateTaskRunner::default());
        module.set_audio_task_runner(runner.clone());

        assert_eq!(module.start_playout(), 0);
        assert!(module.playing());
        assert_eq!(runner.delayed_tasks.borrow().len(), 1);

        assert_eq!(module.stop_playout(), 0);
        assert!(!module.playing());
    }

    #[test]
    fn start_playout_without_runner_does_nothing() {
        let module = WebrtcAudioModule::new();

        assert_eq!(module.start_playout(), 0);
        assert!(!module.playing());
    }

    #[test]
    fn init_and_terminate_set_initialized() {
        let module = WebrtcAudioModule::new();

        assert!(!module.initialized());
        assert_eq!(module.init(), 0);
        assert!(module.initialized());
        assert!(module.playout_is_initialized());
        assert_eq!(module.terminate(), 0);
        assert!(!module.initialized());
    }

    #[test]
    fn stereo_playout_is_available_and_recording_is_not() {
        let module = WebrtcAudioModule::new();
        let mut playout = false;
        let mut recording = true;

        assert_eq!(module.stereo_playout_is_available(&mut playout), 0);
        assert_eq!(module.stereo_recording_is_available(&mut recording), 0);

        assert!(playout);
        assert!(!recording);
    }

    #[test]
    fn playout_delay_is_zero() {
        let module = WebrtcAudioModule::new();
        let mut delay_ms = 7;

        assert_eq!(module.playout_delay(&mut delay_ms), 0);
        assert_eq!(delay_ms, 0);
    }
}
