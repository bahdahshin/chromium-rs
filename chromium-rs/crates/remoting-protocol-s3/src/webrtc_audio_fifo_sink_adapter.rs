// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_audio_fifo_sink_adapter.h` and
//! `remoting/protocol/webrtc_audio_fifo_sink_adapter.cc`.
//!
//! The C++ class is a `webrtc::AudioTrackSinkInterface`. WebRTC is not in this
//! workspace, so the parts of it that the adapter uses are traits here:
//! [`AudioTrackSink`] is the sink, which the adapter implements, and
//! [`AudioTrack`] is the track, which gets the sink added and removed.
//!
//! The C++ `base::SequencedTaskRunner` is not in this crate. The format change
//! notification that the C++ code posts to the construction sequence is queued
//! instead, and [`WebrtcAudioFifoSinkAdapter::run_pending_notifications`] runs
//! it. The caller must call that on the construction sequence, where the C++
//! posted task would run.
//!
//! The C++ `OnData` runs on WebRTC's audio thread, while the other methods run on
//! the construction sequence. This port is single-threaded: `OnData` runs in the
//! caller's thread, and the state is kept in cells.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};

use remoting_base_s1::fifo_buffer::{FifoBufferWriteResult, FifoBufferWriter};
use remoting_base_s2::protocol::audio_sample_info::AudioSampleInfo;

/// `webrtc::AudioTrackSinkInterface`, as the adapter implements it.
pub trait AudioTrackSink {
    /// `OnData()`: receives `number_of_frames` frames of `number_of_channels`
    /// interleaved PCM samples of `bits_per_sample` bits each, at `sample_rate`.
    /// `audio_data` holds the frames; its length must be at least the size of the
    /// frames, which is `frames * channels * bits / 8`.
    fn on_data(
        &self,
        audio_data: &[u8],
        bits_per_sample: i32,
        sample_rate: i32,
        number_of_channels: usize,
        number_of_frames: usize,
    );
}

/// The part of `webrtc::AudioTrackInterface` that the adapter uses: adding and
/// removing a sink. A track holds the sink only weakly, so that it does not keep
/// the adapter alive. The C++ track holds a raw pointer to the sink.
pub trait AudioTrack {
    /// `AddSink()`.
    fn add_sink(&self, sink: Weak<dyn AudioTrackSink>);
    /// `RemoveSink()`. The sink is the one that `add_sink` was given, which is
    /// compared by identity.
    fn remove_sink(&self, sink: &Weak<dyn AudioTrackSink>);
}

/// The callback of `FormatChangedCallback`. It gets the new format and a callback
/// that the consumer runs with whether the format was acknowledged.
pub type FormatChangedCallback = Box<dyn Fn(&AudioSampleInfo, Box<dyn FnOnce(bool)>)>;

/// `WebrtcAudioFifoSinkAdapter`.
pub struct WebrtcAudioFifoSinkAdapter {
    /// The weak handle to this adapter, which the track gets as its sink, and
    /// which the acknowledgment callbacks use. Made with `Rc::new_cyclic`.
    self_weak: Weak<WebrtcAudioFifoSinkAdapter>,
    audio_writer: RefCell<Box<dyn FifoBufferWriter>>,
    format_changed_cb: FormatChangedCallback,
    /// The formats waiting for their notification, with the sequence number of
    /// each. The C++ code posts these to the construction sequence.
    pending_notifications: RefCell<VecDeque<(AudioSampleInfo, u32)>>,
    audio_track: RefCell<Option<Rc<dyn AudioTrack>>>,
    /// The cached current format.
    current_format: Cell<Option<AudioSampleInfo>>,
    /// The latest sequence number that was posted. Updated on the audio thread.
    latest_posted_sequence: AtomicU32,
    /// The latest sequence number that was acknowledged.
    latest_acknowledged_sequence: AtomicU32,
}

impl WebrtcAudioFifoSinkAdapter {
    /// Creates the adapter. The C++ constructor has `DCHECK`s that the writer and
    /// the callback are set, which hold here by the types.
    pub fn new(
        audio_writer: Box<dyn FifoBufferWriter>,
        format_changed_cb: FormatChangedCallback,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            audio_writer: RefCell::new(audio_writer),
            format_changed_cb,
            pending_notifications: RefCell::new(VecDeque::new()),
            audio_track: RefCell::new(None),
            current_format: Cell::new(None),
            latest_posted_sequence: AtomicU32::new(0),
            latest_acknowledged_sequence: AtomicU32::new(0),
        })
    }

    /// `SetTrack()`: binds `track` (or unbinds, for `None`) without interrupting the
    /// writer. The old track loses this adapter as a sink, and the new one gets it.
    pub fn set_track(self: &Rc<Self>, track: Option<Rc<dyn AudioTrack>>) {
        let same = match (&*self.audio_track.borrow(), &track) {
            (None, None) => true,
            (Some(current), Some(new)) => Rc::ptr_eq(current, new),
            _ => false,
        };
        if same {
            return;
        }
        let sink: Weak<dyn AudioTrackSink> = self.self_weak.clone();
        let old = self.audio_track.replace(track.clone());
        if let Some(old) = old {
            old.remove_sink(&sink);
        }
        if let Some(new) = track {
            new.add_sink(sink);
        }
    }

    /// Runs the format change notifications that are queued, in order. Each one
    /// calls the format callback with its format and an acknowledgment callback.
    /// The queue lock is released before each callback runs, so a callback may
    /// queue more notifications.
    pub fn run_pending_notifications(&self) {
        loop {
            let next = self.pending_notifications.borrow_mut().pop_front();
            let Some((info, sequence)) = next else {
                break;
            };
            self.notify_format_changed(&info, sequence);
        }
    }

    /// `FormatHandshakeCompleteForTesting()`.
    pub fn format_handshake_complete_for_testing(&self) -> bool {
        self.latest_acknowledged_sequence.load(Ordering::SeqCst)
            == self.latest_posted_sequence.load(Ordering::SeqCst)
    }

    /// `OnFormatAcknowledged()`.
    fn on_format_acknowledged(&self, sequence: u32, success: bool) {
        if !success {
            return;
        }
        // Prevent out-of-order acknowledgments from downgrading the latest sequence.
        // The difference is taken modulo 2^32, so the wrap-around is handled.
        let latest = self.latest_acknowledged_sequence.load(Ordering::SeqCst);
        if (sequence.wrapping_sub(latest) as i32) > 0 {
            self.latest_acknowledged_sequence
                .store(sequence, Ordering::SeqCst);
        }
    }

    /// `NotifyFormatChanged()`.
    fn notify_format_changed(&self, info: &AudioSampleInfo, sequence: u32) {
        let weak = self.self_weak.clone();
        let ack: Box<dyn FnOnce(bool)> = Box::new(move |success| {
            // The C++ callback is bound to a weak pointer, so it does nothing once the
            // adapter is gone.
            if let Some(adapter) = weak.upgrade() {
                adapter.on_format_acknowledged(sequence, success);
            }
        });
        (self.format_changed_cb)(info, ack);
    }
}

impl AudioTrackSink for WebrtcAudioFifoSinkAdapter {
    /// `OnData()`. Only 16-bit audio is handled; other formats are ignored.
    ///
    /// Frames are dropped while the format change is not yet acknowledged. The
    /// C++ `OnData()` takes a raw pointer and trusts WebRTC for its size. Here the
    /// slice must hold the frames, or they are dropped.
    fn on_data(
        &self,
        audio_data: &[u8],
        bits_per_sample: i32,
        sample_rate: i32,
        number_of_channels: usize,
        number_of_frames: usize,
    ) {
        if bits_per_sample != 16 {
            return;
        }
        let new_format = AudioSampleInfo {
            // base::saturated_cast<uint32_t>(int) and saturated_cast<uint8_t>(size_t).
            sampling_rate: u32::try_from(sample_rate).unwrap_or(0),
            channels: u8::try_from(number_of_channels).unwrap_or(u8::MAX),
        };
        if self.current_format.get() != Some(new_format) {
            self.current_format.set(Some(new_format));
            let sequence = self
                .latest_posted_sequence
                .fetch_add(1, Ordering::SeqCst)
                .wrapping_add(1);
            self.pending_notifications
                .borrow_mut()
                .push_back((new_format, sequence));
        }
        if self.latest_posted_sequence.load(Ordering::SeqCst)
            != self.latest_acknowledged_sequence.load(Ordering::SeqCst)
        {
            // Drop incoming audio frames until the format change is acknowledged.
            return;
        }
        let bytes_per_frame =
            number_of_channels.saturating_mul(usize::try_from(bits_per_sample / 8).unwrap_or(0));
        let data_size = number_of_frames.saturating_mul(bytes_per_frame);
        let Some(data) = audio_data.get(..data_size) else {
            return;
        };
        // The result is ignored, as in the C++ code.
        let _: FifoBufferWriteResult = self.audio_writer.borrow_mut().write(data);
    }
}

impl Drop for WebrtcAudioFifoSinkAdapter {
    /// The C++ destructor calls `SetTrack(nullptr)`, which removes the adapter from the
    /// track.
    fn drop(&mut self) {
        if let Some(track) = self.audio_track.get_mut().take() {
            let sink: Weak<dyn AudioTrackSink> = self.self_weak.clone();
            track.remove_sink(&sink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A writer that appends to a shared vector, in place of the IPC FIFO.
    #[derive(Clone, Default)]
    struct MemoryFifo(Rc<RefCell<Vec<u8>>>);

    impl FifoBufferWriter for MemoryFifo {
        fn write(&mut self, data: &[u8]) -> FifoBufferWriteResult {
            self.0.borrow_mut().extend_from_slice(data);
            FifoBufferWriteResult::Success
        }
    }

    /// A track that holds its sinks as the C++ fake does, and gives access to them.
    #[derive(Default)]
    struct FakeAudioTrack {
        sinks: RefCell<Vec<Weak<dyn AudioTrackSink>>>,
    }

    impl AudioTrack for FakeAudioTrack {
        fn add_sink(&self, sink: Weak<dyn AudioTrackSink>) {
            self.sinks.borrow_mut().push(sink);
        }
        fn remove_sink(&self, sink: &Weak<dyn AudioTrackSink>) {
            self.sinks.borrow_mut().retain(|s| !Weak::ptr_eq(s, sink));
        }
    }

    /// The acknowledgment callbacks that the format callback has been given.
    type PendingAcks = Rc<RefCell<VecDeque<Box<dyn FnOnce(bool)>>>>;

    struct Fixture {
        fifo: MemoryFifo,
        adapter: Rc<WebrtcAudioFifoSinkAdapter>,
        track: Rc<FakeAudioTrack>,
        format_changed_calls: Rc<RefCell<Vec<AudioSampleInfo>>>,
        pending_acks: PendingAcks,
    }

    fn fixture() -> Fixture {
        let fifo = MemoryFifo::default();
        let format_changed_calls = Rc::new(RefCell::new(Vec::new()));
        let pending_acks: PendingAcks = Rc::new(RefCell::new(VecDeque::new()));
        let calls = Rc::clone(&format_changed_calls);
        let acks = Rc::clone(&pending_acks);
        let adapter = WebrtcAudioFifoSinkAdapter::new(
            Box::new(fifo.clone()),
            Box::new(move |info, ack| {
                calls.borrow_mut().push(*info);
                acks.borrow_mut().push_back(ack);
            }),
        );
        let track = Rc::new(FakeAudioTrack::default());
        adapter.set_track(Some(track.clone()));
        Fixture {
            fifo,
            adapter,
            track,
            format_changed_calls,
            pending_acks,
        }
    }

    impl Fixture {
        /// Runs the queued format notifications, as the posted task would.
        fn pump(&self) {
            self.adapter.run_pending_notifications();
        }

        /// Acknowledges the format change at `index`, which the callback queued.
        fn acknowledge_format(&self, index: usize, success: bool) {
            let ack = {
                let mut acks = self.pending_acks.borrow_mut();
                acks.remove(index).expect("pending acknowledgment")
            };
            ack(success);
        }

        fn buffered(&self) -> usize {
            self.fifo.0.borrow().len()
        }
    }

    const DATA: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

    #[test]
    fn playout_and_format_handshake() {
        let f = fixture();
        // 1. Inject the first frame. This triggers the format handshake.
        f.adapter.on_data(&DATA, 16, 48000, 2, 2);
        f.pump();
        // The handshake is pending: data is dropped, and the format callback is run.
        assert_eq!(f.format_changed_calls.borrow().len(), 1);
        assert_eq!(f.format_changed_calls.borrow()[0].sampling_rate, 48000);
        assert_eq!(f.format_changed_calls.borrow()[0].channels, 2);
        assert_eq!(f.buffered(), 0);

        // 2. Inject data during the handshake. It is dropped.
        f.adapter.on_data(&DATA, 16, 48000, 2, 2);
        assert_eq!(f.buffered(), 0);

        // 3. Acknowledge the format.
        f.acknowledge_format(0, true);
        assert_eq!(f.buffered(), 0);

        // 4. Inject data after the handshake. The write succeeds.
        f.adapter.on_data(&DATA, 16, 48000, 2, 2);
        assert_eq!(f.buffered(), 8);
        assert_eq!(*f.fifo.0.borrow(), DATA.to_vec());
    }

    #[test]
    fn playout_format_oscillation_handshake() {
        let f = fixture();
        // 1. The first format change: stereo 48 kHz.
        f.adapter.on_data(&DATA, 16, 48000, 2, 2);
        f.pump();
        // 2. A second format change, mono 44.1 kHz, before the first is acknowledged.
        f.adapter.on_data(&DATA, 16, 44100, 1, 4);
        f.pump();
        // Two handshakes are pending.
        assert_eq!(f.format_changed_calls.borrow().len(), 2);
        assert_eq!(f.format_changed_calls.borrow()[0].sampling_rate, 48000);
        assert_eq!(f.format_changed_calls.borrow()[1].sampling_rate, 44100);
        assert_eq!(f.buffered(), 0);

        // 3. Acknowledge the first handshake (sequence 1). The latest is 2, so data is
        // still dropped.
        f.acknowledge_format(0, true);
        assert_eq!(f.buffered(), 0);
        f.adapter.on_data(&DATA, 16, 44100, 1, 4);
        assert_eq!(f.buffered(), 0);

        // 4. Acknowledge the second handshake (sequence 2). Both match, so playout
        // continues.
        f.acknowledge_format(0, true);
        assert_eq!(f.buffered(), 0);
        f.adapter.on_data(&DATA, 16, 44100, 1, 4);
        assert_eq!(f.buffered(), 8);
    }

    #[test]
    fn format_handshake_fails_remains_paused() {
        let f = fixture();
        f.adapter.on_data(&DATA, 16, 48000, 2, 2);
        f.pump();
        // Acknowledge with failure: the adapter stays paused.
        f.acknowledge_format(0, false);
        assert_eq!(f.buffered(), 0);
        // Data after the failed handshake is still dropped.
        f.adapter.on_data(&DATA, 16, 48000, 2, 2);
        assert_eq!(f.buffered(), 0);
    }

    #[test]
    fn non_16_bit_audio_is_ignored() {
        let f = fixture();
        f.adapter.on_data(&DATA, 8, 48000, 2, 2);
        f.pump();
        assert!(f.format_changed_calls.borrow().is_empty());
    }

    #[test]
    fn set_track_hot_swaps_track_on_the_fly() {
        let f = fixture();
        // 1. The first track has the adapter as a sink.
        assert_eq!(f.track.sinks.borrow().len(), 1);
        // 2. A second track.
        let track2 = Rc::new(FakeAudioTrack::default());
        // 3. Hot-swap the track.
        f.adapter.set_track(Some(track2.clone()));
        // 4. The first track no longer has the sink.
        assert!(f.track.sinks.borrow().is_empty());
        // 5. The second track has it.
        assert_eq!(track2.sinks.borrow().len(), 1);
        // 6. Unbinding removes it.
        f.adapter.set_track(None);
        assert!(track2.sinks.borrow().is_empty());
    }

    #[test]
    fn dropping_the_adapter_removes_it_from_the_track() {
        let f = fixture();
        let track = Rc::clone(&f.track);
        drop(f);
        assert!(track.sinks.borrow().is_empty());
    }
}
