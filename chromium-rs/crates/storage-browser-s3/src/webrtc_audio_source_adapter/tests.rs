// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `webrtc_audio_source_adapter_unittest.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::audio::{
    AudioPacket, AudioPacket_BytesPerSample, AudioPacket_Channels, AudioPacket_Encoding,
    AudioPacket_SamplingRate,
};
use remoting_base_s2::protocol::audio_source::{AudioSource, PacketCapturedCallback};
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::AudioTrackSink;

use super::{AudioSourceInterface, WebrtcAudioSourceAdapter};

const SAMPLE_RATE: i32 = 48000;
const BYTES_PER_SAMPLE: usize = 2;
const CHANNELS: usize = 2;
const FRAME_DURATION_MS: i32 = 10;

/// `FakeAudioSource`: keeps the callback that the adapter gave it.
struct FakeAudioSource {
    callback: Rc<RefCell<Option<PacketCapturedCallback>>>,
}

impl AudioSource for FakeAudioSource {
    fn start(&mut self, callback: PacketCapturedCallback) -> bool {
        *self.callback.borrow_mut() = Some(callback);
        true
    }
}

/// `FakeAudioSink`: keeps the samples it gets, and checks the format of each
/// frame as the C++ EXPECTs do.
#[derive(Default)]
struct FakeAudioSink {
    samples: RefCell<Vec<i16>>,
}

impl AudioTrackSink for FakeAudioSink {
    fn on_data(
        &self,
        audio_data: &[u8],
        bits_per_sample: i32,
        sample_rate: i32,
        number_of_channels: usize,
        number_of_samples: usize,
    ) {
        assert_eq!(sample_rate, SAMPLE_RATE);
        assert_eq!(bits_per_sample, (BYTES_PER_SAMPLE * 8) as i32);
        assert_eq!(number_of_channels, CHANNELS);
        assert_eq!(
            number_of_samples,
            (SAMPLE_RATE * FRAME_DURATION_MS / 1000) as usize
        );
        let sample_count = number_of_samples * CHANNELS;
        assert_eq!(audio_data.len(), sample_count * BYTES_PER_SAMPLE);
        let mut samples = self.samples.borrow_mut();
        samples.extend(
            audio_data
                .chunks_exact(BYTES_PER_SAMPLE)
                .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]])),
        );
    }
}

fn raw_packet(data: &[u8]) -> Box<AudioPacket> {
    Box::new(AudioPacket {
        data: vec![data.to_vec()],
        encoding: Some(AudioPacket_Encoding::ENCODING_RAW),
        sampling_rate: Some(AudioPacket_SamplingRate::SAMPLING_RATE_48000),
        bytes_per_sample: Some(AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_2),
        channels: Some(AudioPacket_Channels::CHANNELS_STEREO),
        ..AudioPacket::default()
    })
}

struct Fixture {
    queue: Rc<TaskQueue>,
    adapter: WebrtcAudioSourceAdapter,
    callback: Rc<RefCell<Option<PacketCapturedCallback>>>,
    sink: Rc<FakeAudioSink>,
}

impl Fixture {
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let adapter = WebrtcAudioSourceAdapter::new(Rc::clone(&queue));
        let callback = Rc::new(RefCell::new(None));
        adapter.start(Box::new(FakeAudioSource {
            callback: Rc::clone(&callback),
        }));
        let sink = Rc::new(FakeAudioSink::default());
        let weak: Weak<dyn AudioTrackSink> = Rc::downgrade(&sink) as Weak<dyn AudioTrackSink>;
        adapter.add_sink(weak);
        // Run the posted start, as the test's RunUntilIdle does.
        queue.run_until_idle();
        Self {
            queue,
            adapter,
            callback,
            sink,
        }
    }

    /// `audio_source_->callback().Run(packet)`.
    fn deliver(&self, packet: Box<AudioPacket>) {
        let callback = self
            .callback
            .borrow()
            .clone()
            .expect("the source was started");
        callback(packet);
    }
}

#[test]
fn partial_frames() {
    let fixture = Fixture::new();
    let mut sample_value: i16 = 1;
    let frame_sizes_ms: [i32; 9] = [10, 12, 18, 2, 5, 7, 55, 13, 8];
    for frame_size_ms in frame_sizes_ms {
        let num_samples = (frame_size_ms * SAMPLE_RATE / 1000) as usize;
        let mut data: Vec<u8> = Vec::with_capacity(num_samples * CHANNELS * BYTES_PER_SAMPLE);
        for _ in 0..num_samples {
            data.extend_from_slice(&sample_value.to_le_bytes());
            data.extend_from_slice(&(-sample_value).to_le_bytes());
            sample_value += 1;
        }
        fixture.deliver(raw_packet(&data));
    }
    let total_length_ms: i32 = frame_sizes_ms.iter().sum();
    let received = fixture.sink.samples.borrow();
    let total_samples = (total_length_ms * SAMPLE_RATE / 1000) as usize;
    assert_eq!(total_samples * CHANNELS, received.len());
    for (sample_value, i) in (1_i16..).zip(0..total_samples) {
        assert_eq!(received[i * CHANNELS], sample_value);
        assert_eq!(received[i * CHANNELS + 1], -sample_value);
    }
}

/// Not in the C++ test: a removed sink gets no more frames.
#[test]
fn removed_sink_gets_no_frames() {
    let fixture = Fixture::new();
    let weak: Weak<dyn AudioTrackSink> = Rc::downgrade(&fixture.sink) as Weak<dyn AudioTrackSink>;
    fixture.adapter.remove_sink(&weak);
    let data = vec![0u8; 480 * CHANNELS * BYTES_PER_SAMPLE];
    fixture.deliver(raw_packet(&data));
    assert!(fixture.sink.samples.borrow().is_empty());
    fixture.queue.run_until_idle();
}

/// Not in the C++ test: pausing stops the frames, and the packets that come while
/// paused are dropped.
#[test]
fn paused_adapter_drops_packets() {
    let fixture = Fixture::new();
    fixture.adapter.pause(true);
    fixture.queue.run_until_idle();
    let data = vec![0u8; 480 * CHANNELS * BYTES_PER_SAMPLE];
    fixture.deliver(raw_packet(&data));
    assert!(fixture.sink.samples.borrow().is_empty());
    fixture.adapter.pause(false);
    fixture.queue.run_until_idle();
    fixture.deliver(raw_packet(&data));
    assert_eq!(fixture.sink.samples.borrow().len(), 480 * CHANNELS);
}
