// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_audio_source_adapter.h` and `.cc`.
//!
//! The adapter turns the audio packets of an [`AudioSource`] into 10 ms frames
//! for the WebRTC sinks. WebRTC is a third-party library, so the parts of
//! `webrtc::AudioSourceInterface` that the adapter implements are the trait
//! [`AudioSourceInterface`] here, and the sinks are the trait
//! [`AudioTrackSink`] of `remoting-protocol-s3`.
//!
//! The C++ core runs on the audio task runner, and the calls to the adapter
//! post to it. Here the core is shared with `Rc<RefCell<..>>` and the posts go to
//! the [`TaskQueue`] that is given to the adapter, as the C++ does with its task
//! runner.
//!
//! Differences from the C++:
//!
//! - `webrtc::AudioTrackSinkInterface*` is held as a `Weak` reference, which
//!   does not keep the sink alive. A sink that is dropped is no longer called.
//! - The C++ locks `audio_sinks_lock_` while sinks are notified. Here the sinks
//!   are listed before the notification, and a sink that is removed before its
//!   turn is not called. A sink can add or remove sinks during a notification.
//! - A packet whose frame size is zero, for example one with a sampling rate
//!   below 100 Hz or an invalid one, has no frames. The port drops such a packet
//!   and sends nothing to the sinks, and it keeps no partial frame from it.
//! - `AudioPacket::data(0)` of a packet with no data is an empty slice here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::audio::AudioPacket;
use remoting_base_s2::protocol::audio_source::{AudioSource, PacketCapturedCallback};
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::AudioTrackSink;

/// `kChannels`: stereo.
const CHANNELS: usize = 2;
/// `kBytesPerSample`: 16-bit samples.
const BYTES_PER_SAMPLE: usize = 2;
/// `kAudioFrameDuration`, in microseconds: 10 ms.
const AUDIO_FRAME_DURATION_MICROS: i64 = 10_000;

/// `webrtc::MediaSourceInterface::SourceState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceState {
    Initializing,
    Live,
    Ended,
    Muted,
}

/// `webrtc::AudioSourceInterface::AudioObserver`.
pub trait AudioObserver {
    /// `OnSetVolume`.
    fn on_set_volume(&self, volume: f64);
}

/// `webrtc::ObserverInterface`, the observer of `NotifierInterface`.
pub trait ObserverInterface {
    /// `OnChanged`.
    fn on_changed(&self);
}

/// The part of `webrtc::AudioSourceInterface` that the adapter implements. The
/// observers are held weakly, as the C++ holds raw pointers that its callers
/// own.
pub trait AudioSourceInterface {
    /// `state()`.
    fn state(&self) -> SourceState;

    /// `remote()`.
    fn remote(&self) -> bool;

    /// `RegisterAudioObserver`.
    fn register_audio_observer(&self, observer: Weak<dyn AudioObserver>);

    /// `UnregisterAudioObserver`.
    fn unregister_audio_observer(&self, observer: &Weak<dyn AudioObserver>);

    /// `AddSink`.
    fn add_sink(&self, sink: Weak<dyn AudioTrackSink>);

    /// `RemoveSink`.
    fn remove_sink(&self, sink: &Weak<dyn AudioTrackSink>);

    /// `RegisterObserver`, from `NotifierInterface`.
    fn register_observer(&self, observer: Weak<dyn ObserverInterface>);

    /// `UnregisterObserver`, from `NotifierInterface`.
    fn unregister_observer(&self, observer: &Weak<dyn ObserverInterface>);
}

/// The sinks of the adapter. Kept apart from the core, so a sink can add or
/// remove sinks while a packet is being delivered.
#[derive(Default)]
struct SinkList {
    sinks: RefCell<Vec<Weak<dyn AudioTrackSink>>>,
}

impl SinkList {
    /// `ObserverList::AddObserver`: an observer that is already in the list is
    /// not added again.
    fn add(&self, sink: Weak<dyn AudioTrackSink>) {
        let mut sinks = self.sinks.borrow_mut();
        if sinks.iter().any(|existing| Weak::ptr_eq(existing, &sink)) {
            return;
        }
        sinks.push(sink);
    }

    /// `ObserverList::RemoveObserver`. A sink that is not in the list is not an
    /// error.
    fn remove(&self, sink: &Weak<dyn AudioTrackSink>) {
        self.sinks
            .borrow_mut()
            .retain(|existing| !Weak::ptr_eq(existing, sink));
    }

    /// `NotifyAudioSinks`: calls `on_data` of each sink with the frame, in the
    /// order the sinks were added. A sink removed before its turn is not called.
    fn notify(&self, frame: &[u8], sampling_rate: i32, samples_per_frame: usize) {
        let snapshot: Vec<Weak<dyn AudioTrackSink>> = self.sinks.borrow().clone();
        for weak in &snapshot {
            let still_added = self
                .sinks
                .borrow()
                .iter()
                .any(|existing| Weak::ptr_eq(existing, weak));
            if !still_added {
                continue;
            }
            if let Some(sink) = weak.upgrade() {
                sink.on_data(
                    frame,
                    (BYTES_PER_SAMPLE * 8) as i32,
                    sampling_rate,
                    CHANNELS,
                    samples_per_frame,
                );
            }
        }
    }
}

/// `WebrtcAudioSourceAdapter::Core`: the state that runs on the audio task
/// runner.
struct Core {
    /// `audio_source_`.
    audio_source: Option<Box<dyn AudioSource>>,
    paused: bool,
    sampling_rate: i32,
    /// `partial_frame_`: the samples that do not yet make a whole frame.
    partial_frame: Vec<u8>,
    sinks: Rc<SinkList>,
}

/// The number of samples in one frame, `(kAudioFrameDuration * sampling_rate)`
/// in seconds, truncated as `InSeconds()` truncates.
fn samples_per_frame(sampling_rate: i32) -> usize {
    let samples = AUDIO_FRAME_DURATION_MICROS * i64::from(sampling_rate) / 1_000_000;
    usize::try_from(samples).unwrap_or(0)
}

impl Core {
    /// `Core::Start`. The source is kept in the core, and its packets come to
    /// the core while the core is shared.
    fn start(core: &Rc<RefCell<Core>>, mut audio_source: Box<dyn AudioSource>) {
        let weak = Rc::downgrade(core);
        let callback: PacketCapturedCallback = Rc::new(move |packet: Box<AudioPacket>| {
            if let Some(core) = weak.upgrade() {
                core.borrow_mut().on_audio_packet(&packet);
            }
        });
        // The source is started outside the borrow, because it may deliver a
        // packet during its start.
        audio_source.start(callback);
        core.borrow_mut().audio_source = Some(audio_source);
    }

    /// `Core::Pause`.
    fn pause(&mut self, pause: bool) {
        self.paused = pause;
    }

    /// `Core::OnAudioPacket`: splits the packet into 10 ms frames, and keeps the
    /// rest for the next packet.
    fn on_audio_packet(&mut self, packet: &AudioPacket) {
        if self.paused {
            return;
        }
        debug_assert_eq!(packet.channels().0, CHANNELS as i32);
        debug_assert_eq!(packet.bytes_per_sample().0, BYTES_PER_SAMPLE as i32);
        let sampling_rate = packet.sampling_rate().0;
        if self.sampling_rate != sampling_rate {
            self.sampling_rate = sampling_rate;
            self.partial_frame.clear();
        }
        let samples = samples_per_frame(self.sampling_rate);
        let bytes_per_frame = BYTES_PER_SAMPLE * CHANNELS * samples;
        if bytes_per_frame == 0 {
            return;
        }
        let mut input: &[u8] = packet.data.first().map_or(&[], Vec::as_slice);

        // Stage 1: fill and send `partial_frame`.
        if !self.partial_frame.is_empty() {
            let needed_bytes = bytes_per_frame.saturating_sub(self.partial_frame.len());
            let copy_bytes = needed_bytes.min(input.len());
            self.partial_frame.extend_from_slice(&input[..copy_bytes]);
            input = &input[copy_bytes..];
            if self.partial_frame.len() == bytes_per_frame {
                self.sinks
                    .notify(&self.partial_frame, self.sampling_rate, samples);
                self.partial_frame.clear();
            }
        }

        // Stage 2: process the full frames.
        let mut frames = input.chunks_exact(bytes_per_frame);
        for frame in frames.by_ref() {
            self.sinks.notify(frame, self.sampling_rate, samples);
        }

        // Stage 3: save the remaining data.
        self.partial_frame.extend_from_slice(frames.remainder());
    }
}

/// `WebrtcAudioSourceAdapter`: an `AudioSourceInterface` whose sinks get the
/// audio of an [`AudioSource`] in 10 ms frames.
pub struct WebrtcAudioSourceAdapter {
    audio_task_runner: Rc<TaskQueue>,
    /// `core_`. It is deleted on the audio task runner, when this adapter is
    /// dropped.
    core: Rc<RefCell<Core>>,
    sinks: Rc<SinkList>,
}

impl WebrtcAudioSourceAdapter {
    /// `WebrtcAudioSourceAdapter(audio_task_runner)`.
    pub fn new(audio_task_runner: Rc<TaskQueue>) -> Self {
        let sinks = Rc::new(SinkList::default());
        let core = Rc::new(RefCell::new(Core {
            audio_source: None,
            paused: false,
            sampling_rate: 0,
            partial_frame: Vec::new(),
            sinks: Rc::clone(&sinks),
        }));
        Self {
            audio_task_runner,
            core,
            sinks,
        }
    }

    /// `Start`: posts the start of the source to the audio task runner.
    pub fn start(&self, audio_source: Box<dyn AudioSource>) {
        let core = Rc::clone(&self.core);
        let _ = self
            .audio_task_runner
            .post(move || Core::start(&core, audio_source));
    }

    /// `Pause`: posts the pause state to the audio task runner.
    pub fn pause(&self, pause: bool) {
        let core = Rc::clone(&self.core);
        let _ = self
            .audio_task_runner
            .post(move || core.borrow_mut().pause(pause));
    }
}

impl Drop for WebrtcAudioSourceAdapter {
    /// `~WebrtcAudioSourceAdapter`: the core is deleted on the audio task runner,
    /// after the calls that were posted before.
    fn drop(&mut self) {
        let core = Rc::clone(&self.core);
        let _ = self.audio_task_runner.post(move || drop(core));
    }
}

impl AudioSourceInterface for WebrtcAudioSourceAdapter {
    /// `state()`: always live.
    fn state(&self) -> SourceState {
        SourceState::Live
    }

    /// `remote()`: never remote.
    fn remote(&self) -> bool {
        false
    }

    fn register_audio_observer(&self, _observer: Weak<dyn AudioObserver>) {}

    fn unregister_audio_observer(&self, _observer: &Weak<dyn AudioObserver>) {}

    fn add_sink(&self, sink: Weak<dyn AudioTrackSink>) {
        self.sinks.add(sink);
    }

    fn remove_sink(&self, sink: &Weak<dyn AudioTrackSink>) {
        self.sinks.remove(sink);
    }

    fn register_observer(&self, _observer: Weak<dyn ObserverInterface>) {}

    fn unregister_observer(&self, _observer: &Weak<dyn ObserverInterface>) {}
}

#[cfg(test)]
mod tests;
