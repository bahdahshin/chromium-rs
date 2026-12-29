// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/symphonia_demuxer_stream.h` and
//! `symphonia_demuxer_stream.cc`.
//!
//! `SymphoniaDemuxerStream` is the audio stream of a demuxer that uses the
//! Symphonia library. Packets are queued by `enqueue_buffer`, and reads are
//! answered from the queue. Config changes at chained stream boundaries are
//! held back in `pending_segments` until the earlier packets are read.
//!
//! The C++ posts each read callback to the calling sequence with
//! `BindPostTaskToCurrentDefault`. The stream has no task runner of its own,
//! so this port runs the callback at once, in the call that completes the
//! read. The C++ `request_data_cb` is a `RepeatingClosure` that the demuxer
//! supplies, and it is run in the same place as in C++.

use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s10::decoder_buffer_queue::DecoderBufferQueue;
use media_base_s3::demuxer_stream::{
    DemuxerStream, DemuxerStreamStatus, DemuxerStreamType, ReadCb, StreamLiveness,
};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::media_track::MediaTrackId;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use std::collections::VecDeque;
use std::rc::Rc;

/// The most demuxed packets queued per stream before the stream stops asking
/// for more data. This is a small bound, so memory stays limited.
const MAX_QUEUED_PACKETS: usize = 50;

/// `SymphoniaDemuxerStream::PendingConfigSegment`: a config, and the packets
/// that follow it.
struct PendingConfigSegment {
    config: AudioDecoderConfig,
    buffers: DecoderBufferQueue,
}

impl PendingConfigSegment {
    /// `PendingConfigSegment(AudioDecoderConfig config)`.
    fn new(config: AudioDecoderConfig) -> Self {
        Self {
            config,
            buffers: DecoderBufferQueue::new(),
        }
    }
}

/// `media::SymphoniaDemuxerStream`.
pub struct SymphoniaDemuxerStream {
    track_id: u32,
    media_track_id: MediaTrackId,
    audio_config: AudioDecoderConfig,
    duration: chromium_base::time::TimeDelta,
    request_data_cb: Rc<dyn Fn()>,

    read_cb: Option<ReadCb<Rc<DecoderBuffer>>>,
    requested_count: u32,
    buffer_queue: DecoderBufferQueue,
    pending_segments: VecDeque<PendingConfigSegment>,
    end_of_stream: bool,
    is_enabled: bool,
    stopped: bool,
    aborted: bool,
    liveness: StreamLiveness,
    estimated_duration: chromium_base::time::TimeDelta,
    supports_config_changes: bool,
}

impl SymphoniaDemuxerStream {
    /// `SymphoniaDemuxerStream(...)`.
    ///
    /// # Panics
    ///
    /// Panics if `request_data_cb` is `None` (the C++ `CHECK`).
    pub fn new(
        track_id: u32,
        media_track_id: MediaTrackId,
        audio_config: AudioDecoderConfig,
        duration: chromium_base::time::TimeDelta,
        request_data_cb: Option<Rc<dyn Fn()>>,
    ) -> Self {
        let Some(request_data_cb) = request_data_cb else {
            panic!("CHECK(request_data_cb_) failed");
        };
        Self {
            track_id,
            media_track_id,
            audio_config,
            duration,
            request_data_cb,
            read_cb: None,
            requested_count: 0,
            buffer_queue: DecoderBufferQueue::new(),
            pending_segments: VecDeque::new(),
            end_of_stream: false,
            is_enabled: true,
            stopped: false,
            aborted: false,
            // The C++ default is `kRecorded`, not `kUnknown`.
            liveness: StreamLiveness::Recorded,
            estimated_duration: NO_TIMESTAMP,
            supports_config_changes: false,
        }
    }

    /// `track_id()`.
    pub fn track_id(&self) -> u32 {
        self.track_id
    }

    /// `media_track_id()`.
    pub fn media_track_id(&self) -> &MediaTrackId {
        &self.media_track_id
    }

    /// `duration()`.
    pub fn duration(&self) -> chromium_base::time::TimeDelta {
        self.duration
    }

    /// `is_enabled()`.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// `estimated_duration()`.
    pub fn estimated_duration(&self) -> chromium_base::time::TimeDelta {
        self.estimated_duration
    }

    /// `set_liveness()`.
    pub fn set_liveness(&mut self, liveness: StreamLiveness) {
        self.liveness = liveness;
    }

    /// `set_supports_config_changes()`.
    pub fn set_supports_config_changes(&mut self, supports_config_changes: bool) {
        self.supports_config_changes = supports_config_changes;
    }

    /// `has_pending_read()`.
    pub fn has_pending_read(&self) -> bool {
        self.read_cb.is_some()
    }

    /// `ChangeConfig()`. Adds a config change at a chained stream boundary.
    ///
    /// # Panics
    ///
    /// Panics if config changes are not supported (the C++ `CHECK`).
    pub fn change_config(&mut self, audio_config: AudioDecoderConfig) {
        assert!(
            self.supports_config_changes,
            "CHECK(supports_config_changes_)"
        );
        // Always emit a config change at a chained stream boundary, even when
        // the config is the same, so that the decoder resets its state. A
        // trailing segment that has no packets yet is replaced instead, so
        // that two empty resets do not follow each other.
        let replace_trailing = self
            .pending_segments
            .back()
            .is_some_and(|segment| segment.buffers.is_empty());
        if replace_trailing {
            if let Some(segment) = self.pending_segments.back_mut() {
                segment.config = audio_config;
            }
        } else {
            self.pending_segments
                .push_back(PendingConfigSegment::new(audio_config));
        }
        self.satisfy_pending_read();
    }

    /// `SetEnabled()`.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.is_enabled == enabled {
            return;
        }
        self.is_enabled = enabled;
        if self.is_enabled {
            return;
        }

        // Only the queued packets are dropped. Unlike `flush_buffers()`, the
        // end-of-stream and aborted states are kept: the demuxer does not read
        // past the end of the stream, and an aborted stream must keep
        // aborting reads until the next seek.
        self.drop_queued_packets();
        if self.read_cb.is_some() {
            self.satisfy_pending_read_with_end_of_stream();
        }
    }

    /// `EnqueueBuffer()`. Packets for disabled tracks are dropped, since
    /// Symphonia demuxes the packets of every track in the container.
    pub fn enqueue_buffer(&mut self, buffer: Rc<DecoderBuffer>) {
        if self.stopped || self.aborted || !self.is_enabled {
            return;
        }

        self.update_estimated_duration(&buffer);

        // Packets for a pending segment wait until the earlier segments drain.
        match self.pending_segments.back_mut() {
            Some(segment) => segment.buffers.push(buffer),
            None => self.buffer_queue.push(buffer),
        }
        self.satisfy_pending_read();
    }

    /// `SetEndOfStream()`.
    pub fn set_end_of_stream(&mut self) {
        self.end_of_stream = true;
        self.satisfy_pending_read();
    }

    /// `FlushBuffers()`.
    pub fn flush_buffers(&mut self) {
        self.drop_queued_packets();
        self.end_of_stream = false;
        self.aborted = false;
    }

    /// `Stop()`. The stream stays stopped, and it aborts.
    pub fn stop(&mut self) {
        self.stopped = true;
        self.abort();
    }

    /// `Abort()`.
    pub fn abort(&mut self) {
        self.aborted = true;
        self.drop_queued_packets();
        if let Some(read_cb) = self.read_cb.take() {
            read_cb(DemuxerStreamStatus::Aborted, Vec::new());
        }
    }

    /// `HasAvailableCapacity()`. The C++ does not ask for packets that would be
    /// dropped by `enqueue_buffer`.
    pub fn has_available_capacity(&self) -> bool {
        if self.stopped || self.aborted || !self.is_enabled {
            return false;
        }
        (self.total_queued_packets() < MAX_QUEUED_PACKETS && !self.end_of_stream)
            || self.has_pending_read()
    }

    /// `GetMemoryUsage()`: the bytes of the queued packets.
    pub fn get_memory_usage(&self) -> i64 {
        let mut total = self.buffer_queue.memory_usage_in_bytes();
        for segment in &self.pending_segments {
            total += segment.buffers.memory_usage_in_bytes();
        }
        i64::try_from(total).unwrap_or(i64::MAX)
    }

    /// `SatisfyPendingRead()`.
    fn satisfy_pending_read(&mut self) {
        if self.read_cb.is_none() {
            return;
        }

        // Every packet of the current segment has been read, so switch to the
        // next queued segment before any of its packets are returned.
        if self.buffer_queue.is_empty() && !self.pending_segments.is_empty() {
            if let Some(next) = self.pending_segments.pop_front() {
                self.audio_config = next.config;
                self.buffer_queue = next.buffers;
            }
            if let Some(read_cb) = self.read_cb.take() {
                read_cb(DemuxerStreamStatus::ConfigChanged, Vec::new());
            }
            return;
        }

        if !self.buffer_queue.is_empty() {
            let mut buffers = Vec::new();
            while !self.buffer_queue.is_empty()
                && (buffers.len() as u64) < u64::from(self.requested_count)
            {
                buffers.push(self.buffer_queue.pop());
            }
            if let Some(read_cb) = self.read_cb.take() {
                read_cb(DemuxerStreamStatus::Ok, buffers);
            }
        } else if self.end_of_stream {
            // Nothing more can be read after the end of the stream.
            self.satisfy_pending_read_with_end_of_stream();
            return;
        }

        if self.has_available_capacity() {
            let request_data_cb = Rc::clone(&self.request_data_cb);
            request_data_cb();
        }
    }

    /// `SatisfyPendingReadWithEndOfStream()`.
    ///
    /// # Panics
    ///
    /// Panics if no read is pending (the C++ `CHECK`).
    fn satisfy_pending_read_with_end_of_stream(&mut self) {
        let Some(read_cb) = self.read_cb.take() else {
            panic!("CHECK(read_cb_) failed");
        };
        let buffers = vec![Rc::new(DecoderBuffer::create_eos_buffer(None))];
        read_cb(DemuxerStreamStatus::Ok, buffers);
    }

    /// `UpdateEstimatedDuration()`.
    ///
    /// Symphonia's packet timestamps start at `-delay` for leading trim, and
    /// `duration()` excludes the trimmed parts. A padding-only packet has zero
    /// duration, and it does not count.
    fn update_estimated_duration(&mut self, buffer: &DecoderBuffer) {
        let (start_padding, end_padding) = buffer.discard_padding().unwrap_or_default();
        let has_padding = start_padding > chromium_base::time::TimeDelta::ZERO
            || end_padding > chromium_base::time::TimeDelta::ZERO;
        let is_padding = has_padding && buffer.duration() == chromium_base::time::TimeDelta::ZERO;
        if !is_padding && buffer.timestamp() > self.estimated_duration {
            self.estimated_duration = buffer.timestamp();
        }
    }

    /// `DropQueuedPackets()`. Keeps only the latest pending segment, which has
    /// no packets.
    fn drop_queued_packets(&mut self) {
        self.buffer_queue.clear();
        if let Some(mut latest) = self.pending_segments.pop_back() {
            latest.buffers.clear();
            self.pending_segments.clear();
            self.pending_segments.push_back(latest);
        }
    }

    /// `TotalQueuedPackets()`.
    fn total_queued_packets(&self) -> usize {
        let mut total = self.buffer_queue.queue_size();
        for segment in &self.pending_segments {
            total += segment.buffers.queue_size();
        }
        total
    }
}

impl DemuxerStream for SymphoniaDemuxerStream {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    /// `Read()`.
    ///
    /// # Panics
    ///
    /// Panics if a read is already pending (the C++ `CHECK`).
    fn read(&mut self, count: u32, read_cb: ReadCb<Rc<DecoderBuffer>>) {
        assert!(self.read_cb.is_none(), "Overlapping reads not supported");
        self.read_cb = Some(read_cb);
        self.requested_count = count;

        if self.stopped || self.aborted {
            if let Some(read_cb) = self.read_cb.take() {
                read_cb(DemuxerStreamStatus::Aborted, Vec::new());
            }
            return;
        }

        if !self.is_enabled {
            self.satisfy_pending_read_with_end_of_stream();
            return;
        }

        self.satisfy_pending_read();
    }

    /// `type()`: always audio.
    fn stream_type(&self) -> DemuxerStreamType {
        DemuxerStreamType::Audio
    }

    fn liveness(&self) -> StreamLiveness {
        self.liveness
    }

    /// `EnableBitstreamConverter()`. The C++ prints "not implemented", and does
    /// nothing else.
    fn enable_bitstream_converter(&mut self) {}

    fn supports_config_changes(&mut self) -> bool {
        self.supports_config_changes
    }

    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        self.audio_config.clone()
    }

    /// `video_decoder_config()`: always an error, since `type()` is always
    /// audio.
    ///
    /// # Panics
    ///
    /// Always panics (the C++ `NOTREACHED`).
    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        unreachable!("video_decoder_config() is not valid for an audio stream");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use media_base_s1::channel_layout::ChannelLayoutConfig;
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use std::cell::{Cell, RefCell};

    const TRACK_ID: u32 = 7;
    // Differs from `TRACK_ID`, since the demuxer numbers the `MediaTrack`s.
    const MEDIA_TRACK_ID: &str = "1";

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    /// `TestAudioConfig::Normal()`: a Vorbis stereo config at 44100 Hz.
    fn normal_config() -> AudioDecoderConfig {
        AudioDecoderConfig::new(
            AudioCodec::Vorbis,
            SampleFormat::PlanarF32,
            ChannelLayoutConfig::guess(2),
            44100,
            &[],
            EncryptionScheme::Unencrypted,
        )
    }

    /// A config like `normal` with twice the sample rate, which does not match
    /// `normal`.
    fn doubled_config(normal: &AudioDecoderConfig) -> AudioDecoderConfig {
        AudioDecoderConfig::new(
            normal.codec(),
            normal.sample_format(),
            ChannelLayoutConfig::guess(2),
            normal.samples_per_second() * 2,
            &[],
            EncryptionScheme::Unencrypted,
        )
    }

    fn create_buffer(timestamp: TimeDelta) -> Rc<DecoderBuffer> {
        let mut buffer = DecoderBuffer::copy_from(&[0u8; 16]);
        buffer.set_timestamp(timestamp);
        Rc::new(buffer)
    }

    type ReadResult = (DemuxerStreamStatus, Vec<Rc<DecoderBuffer>>);
    type ReadSlot = Rc<RefCell<Option<ReadResult>>>;

    struct Fixture {
        request_count: Rc<Cell<u32>>,
        stream: SymphoniaDemuxerStream,
    }

    impl Fixture {
        fn new() -> Self {
            let request_count = Rc::new(Cell::new(0));
            let counter = Rc::clone(&request_count);
            let request_data_cb: Rc<dyn Fn()> = Rc::new(move || counter.set(counter.get() + 1));
            let stream = SymphoniaDemuxerStream::new(
                TRACK_ID,
                MediaTrackId::new(MEDIA_TRACK_ID),
                normal_config(),
                TimeDelta::from_secs(10),
                Some(request_data_cb),
            );
            Self {
                request_count,
                stream,
            }
        }

        /// Starts a read. The slot is filled when the callback runs.
        fn start_read(&mut self, count: u32) -> ReadSlot {
            let slot: ReadSlot = Rc::new(RefCell::new(None));
            let slot_in_cb = Rc::clone(&slot);
            self.stream.read(
                count,
                Box::new(move |status, buffers| {
                    *slot_in_cb.borrow_mut() = Some((status, buffers));
                }),
            );
            slot
        }

        /// Reads `count` buffers. `None` means the read is still pending.
        fn read(&mut self, count: u32) -> Option<ReadResult> {
            let slot = self.start_read(count);
            let result = slot.borrow_mut().take();
            result
        }

        /// Reads one call and checks that it returned OK with the timestamps
        /// given, in order.
        fn expect_ok_timestamps(&mut self, count: u32, timestamps: &[i64]) {
            let Some((status, buffers)) = self.read(count) else {
                panic!("the read is pending");
            };
            assert_eq!(DemuxerStreamStatus::Ok, status);
            let got: Vec<TimeDelta> = buffers.iter().map(|b| b.timestamp()).collect();
            let want: Vec<TimeDelta> = timestamps.iter().map(|&t| ms(t)).collect();
            assert_eq!(want, got);
        }

        fn expect_config_changed(&mut self) {
            let Some((status, buffers)) = self.read(2) else {
                panic!("the read is pending");
            };
            assert_eq!(DemuxerStreamStatus::ConfigChanged, status);
            assert!(buffers.is_empty());
        }
    }

    #[test]
    fn properties() {
        let mut f = Fixture::new();
        assert_eq!(DemuxerStreamType::Audio, f.stream.stream_type());
        assert_eq!(StreamLiveness::Recorded, f.stream.liveness());
        assert_eq!(TRACK_ID, f.stream.track_id());
        assert_eq!(
            &MediaTrackId::new(MEDIA_TRACK_ID),
            f.stream.media_track_id()
        );
        assert_eq!(TimeDelta::from_secs(10), f.stream.duration());
        assert!(f.stream.audio_decoder_config().matches(&normal_config()));
        assert!(!f.stream.supports_config_changes());
        assert!(f.stream.is_enabled());
    }

    #[test]
    fn estimates_duration_from_symphonia_packets() {
        let mut f = Fixture::new();
        let packet_duration = ms(20);
        let leading_trim = ms(5);
        assert_eq!(NO_TIMESTAMP, f.stream.estimated_duration());

        // An initial all-padding packet leaves the estimate unset.
        let mut initial_padding = create_buffer(-packet_duration - leading_trim);
        Rc::get_mut(&mut initial_padding)
            .expect("unique")
            .set_duration(TimeDelta::ZERO);
        Rc::get_mut(&mut initial_padding)
            .expect("unique")
            .set_discard_padding((packet_duration, TimeDelta::ZERO));
        f.stream.enqueue_buffer(initial_padding);
        assert_eq!(NO_TIMESTAMP, f.stream.estimated_duration());

        // Symphonia shifts leading-trimmed packets to `-leading_trim`, and
        // reduces `duration()` to the valid part.
        let mut first = create_buffer(-leading_trim);
        {
            let b = Rc::get_mut(&mut first).expect("unique");
            b.set_duration(packet_duration - leading_trim);
            b.set_discard_padding((leading_trim, TimeDelta::ZERO));
        }
        f.stream.enqueue_buffer(first);
        assert_eq!(-leading_trim, f.stream.estimated_duration());

        // A zero-duration packet without discard padding is not padding, so it
        // updates the estimate.
        let mut zero_dur_unpadded = create_buffer(packet_duration - leading_trim);
        Rc::get_mut(&mut zero_dur_unpadded)
            .expect("unique")
            .set_duration(TimeDelta::ZERO);
        f.stream.enqueue_buffer(zero_dur_unpadded);
        assert_eq!(
            packet_duration - leading_trim,
            f.stream.estimated_duration()
        );

        // A timestamp that goes backwards does not lower the high-water mark.
        let mut earlier = create_buffer(TimeDelta::ZERO);
        Rc::get_mut(&mut earlier)
            .expect("unique")
            .set_duration(packet_duration);
        f.stream.enqueue_buffer(earlier);
        assert_eq!(
            packet_duration - leading_trim,
            f.stream.estimated_duration()
        );

        // A packet with more than half trimmed still carries valid frames, and
        // extends the estimate.
        let heavy_end_trim = ms(12);
        let mut heavily_trimmed = create_buffer(packet_duration.mul(2) - leading_trim);
        {
            let b = Rc::get_mut(&mut heavily_trimmed).expect("unique");
            b.set_duration(packet_duration - heavy_end_trim);
            b.set_discard_padding((TimeDelta::ZERO, heavy_end_trim));
        }
        f.stream.enqueue_buffer(heavily_trimmed);
        assert_eq!(
            packet_duration.mul(2) - leading_trim,
            f.stream.estimated_duration()
        );

        // A trailing all-padding packet does not extend the estimate.
        let mut all_padding = create_buffer(packet_duration.mul(3) - leading_trim);
        {
            let b = Rc::get_mut(&mut all_padding).expect("unique");
            b.set_duration(TimeDelta::ZERO);
            b.set_discard_padding((TimeDelta::ZERO, packet_duration));
        }
        f.stream.enqueue_buffer(all_padding);
        assert_eq!(
            packet_duration.mul(2) - leading_trim,
            f.stream.estimated_duration()
        );
    }

    #[test]
    fn set_liveness() {
        let mut f = Fixture::new();
        f.stream.set_liveness(StreamLiveness::Unknown);
        assert_eq!(StreamLiveness::Unknown, f.stream.liveness());
    }

    #[test]
    fn change_config_after_queued_buffers() {
        let mut f = Fixture::new();
        f.stream.set_supports_config_changes(true);
        assert!(f.stream.supports_config_changes());

        // One packet for the old config, then the config changes, then one
        // packet for the new config.
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        let new_config = doubled_config(&normal_config());
        assert!(!new_config.matches(&normal_config()));
        f.stream.change_config(new_config.clone());
        f.stream.enqueue_buffer(create_buffer(ms(10)));

        // The old packet is read first, even though more were requested.
        f.expect_ok_timestamps(2, &[0]);
        assert!(f.stream.audio_decoder_config().matches(&normal_config()));

        f.expect_config_changed();
        assert!(f.stream.audio_decoder_config().matches(&new_config));

        f.expect_ok_timestamps(2, &[10]);
    }

    #[test]
    fn change_config_to_same_config_emits_config_changed() {
        let mut f = Fixture::new();
        f.stream.set_supports_config_changes(true);
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.change_config(normal_config());
        f.stream.enqueue_buffer(create_buffer(ms(10)));

        // Even when the config matches, a chained stream boundary emits
        // `ConfigChanged`.
        f.expect_ok_timestamps(2, &[0]);
        f.expect_config_changed();
        f.expect_ok_timestamps(2, &[10]);
    }

    #[test]
    fn multiple_queued_config_changes_preserve_packets() {
        let mut f = Fixture::new();
        f.stream.set_supports_config_changes(true);
        let normal = normal_config();
        let second_config = doubled_config(&normal);
        let third_config = AudioDecoderConfig::new(
            normal.codec(),
            normal.sample_format(),
            ChannelLayoutConfig::guess(2),
            normal.samples_per_second() * 4,
            &[],
            EncryptionScheme::Unencrypted,
        );

        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.change_config(second_config.clone());
        f.stream.enqueue_buffer(create_buffer(ms(10)));
        f.stream.change_config(third_config.clone());
        f.stream.enqueue_buffer(create_buffer(ms(20)));

        f.expect_ok_timestamps(2, &[0]);
        f.expect_config_changed();
        assert!(f.stream.audio_decoder_config().matches(&second_config));
        f.expect_ok_timestamps(2, &[10]);
        f.expect_config_changed();
        assert!(f.stream.audio_decoder_config().matches(&third_config));
        f.expect_ok_timestamps(2, &[20]);
    }

    #[test]
    fn flush_buffers_preserves_pending_config_change() {
        let mut f = Fixture::new();
        f.stream.set_supports_config_changes(true);
        let new_config = doubled_config(&normal_config());
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.change_config(new_config.clone());
        f.stream.enqueue_buffer(create_buffer(ms(10)));

        // A flush drops the packets of both segments, but keeps the pending
        // config, so the next read still reports `ConfigChanged` first.
        f.stream.flush_buffers();
        f.stream.enqueue_buffer(create_buffer(ms(20)));

        f.expect_config_changed();
        assert!(f.stream.audio_decoder_config().matches(&new_config));
        f.expect_ok_timestamps(2, &[20]);
    }

    #[test]
    fn read_returns_queued_buffers() {
        let mut f = Fixture::new();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.enqueue_buffer(create_buffer(ms(10)));
        f.stream.enqueue_buffer(create_buffer(ms(20)));
        f.expect_ok_timestamps(2, &[0, 10]);
    }

    #[test]
    fn pending_read_is_satisfied_by_enqueue() {
        let mut f = Fixture::new();
        let slot = f.start_read(1);
        assert!(slot.borrow().is_none());
        assert!(f.stream.has_pending_read());
        assert!(f.request_count.get() >= 1);

        f.stream.enqueue_buffer(create_buffer(ms(5)));
        let Some((status, buffers)) = slot.borrow_mut().take() else {
            panic!("the enqueue answers the pending read");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert_eq!(1, buffers.len());
        assert_eq!(ms(5), buffers[0].timestamp());
        assert!(!f.stream.has_pending_read());
    }

    #[test]
    fn returns_end_of_stream_once_drained() {
        let mut f = Fixture::new();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.set_end_of_stream();

        let Some((status, buffers)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert!(!buffers[0].end_of_stream());

        let Some((status, buffers)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert_eq!(1, buffers.len());
        assert!(buffers[0].end_of_stream());
    }

    #[test]
    fn end_of_stream_read_does_not_request_data() {
        let mut f = Fixture::new();
        f.stream.set_end_of_stream();
        let Some((status, buffers)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert_eq!(1, buffers.len());
        assert!(buffers[0].end_of_stream());
        assert_eq!(0, f.request_count.get());
    }

    #[test]
    fn disabled_stream_returns_end_of_stream() {
        let mut f = Fixture::new();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.set_enabled(false);
        assert!(!f.stream.is_enabled());
        assert_eq!(0, f.stream.get_memory_usage());

        // Buffers enqueued while disabled are dropped.
        f.stream.enqueue_buffer(create_buffer(ms(10)));
        assert_eq!(0, f.stream.get_memory_usage());

        let Some((status, buffers)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert_eq!(1, buffers.len());
        assert!(buffers[0].end_of_stream());
    }

    #[test]
    fn disabling_satisfies_pending_read_with_end_of_stream() {
        let mut f = Fixture::new();
        let slot = f.start_read(1);
        assert!(f.stream.has_pending_read());
        f.stream.set_enabled(false);
        let Some((status, buffers)) = slot.borrow_mut().take() else {
            panic!("the disable answers the pending read");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert_eq!(1, buffers.len());
        assert!(buffers[0].end_of_stream());
    }

    #[test]
    fn reenabled_stream_keeps_end_of_stream() {
        let mut f = Fixture::new();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.set_end_of_stream();
        f.stream.set_enabled(false);
        f.stream.set_enabled(true);

        // The demuxer does not read past the end of the stream, so the stream
        // must not wait for more packets.
        let Some((status, buffers)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert_eq!(1, buffers.len());
        assert!(buffers[0].end_of_stream());
    }

    #[test]
    fn disabling_keeps_aborted_state() {
        let mut f = Fixture::new();
        f.stream.abort();
        f.stream.set_enabled(false);
        f.stream.set_enabled(true);

        // Reads stay aborted until `flush_buffers()`, which runs on seek.
        let Some((status, _)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Aborted, status);
    }

    #[test]
    fn abort_aborts_reads_until_flushed() {
        let mut f = Fixture::new();
        let pending = f.start_read(1);
        f.stream.abort();
        let Some((status, _)) = pending.borrow_mut().take() else {
            panic!("the abort answers the pending read");
        };
        assert_eq!(DemuxerStreamStatus::Aborted, status);

        let Some((status, _)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Aborted, status);

        f.stream.flush_buffers();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        let Some((status, _)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
    }

    #[test]
    fn stop_aborts_reads_permanently() {
        let mut f = Fixture::new();
        f.stream.stop();
        f.stream.flush_buffers();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        let Some((status, _)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Aborted, status);
    }

    #[test]
    fn flush_buffers_clears_queue_and_end_of_stream() {
        let mut f = Fixture::new();
        f.stream.enqueue_buffer(create_buffer(ms(0)));
        f.stream.set_end_of_stream();
        assert!(f.stream.get_memory_usage() > 0);
        assert!(!f.stream.has_available_capacity());

        f.stream.flush_buffers();
        assert_eq!(0, f.stream.get_memory_usage());
        assert!(f.stream.has_available_capacity());
    }

    #[test]
    fn has_available_capacity_until_queue_is_full() {
        let mut f = Fixture::new();
        let mut enqueued: i64 = 0;
        while f.stream.has_available_capacity() {
            f.stream.enqueue_buffer(create_buffer(ms(enqueued)));
            enqueued += 1;
            assert!(enqueued < 1000);
        }
        assert!(enqueued > 0);

        // A read from the full queue frees up capacity.
        let Some((status, _)) = f.read(1) else {
            panic!("the read is pending");
        };
        assert_eq!(DemuxerStreamStatus::Ok, status);
        assert!(f.stream.has_available_capacity());
    }

    #[test]
    fn requests_data_when_read_cannot_be_satisfied() {
        let mut f = Fixture::new();
        assert!(f.read(1).is_none());
        assert!(f.request_count.get() >= 1);
    }

    #[test]
    fn no_capacity_when_disabled() {
        let mut f = Fixture::new();
        assert!(f.stream.has_available_capacity());
        f.stream.set_enabled(false);
        assert!(!f.stream.has_available_capacity());
        f.stream.set_enabled(true);
        assert!(f.stream.has_available_capacity());
    }

    #[test]
    fn no_capacity_when_aborted_until_flushed() {
        let mut f = Fixture::new();
        f.stream.abort();
        assert!(!f.stream.has_available_capacity());
        f.stream.flush_buffers();
        assert!(f.stream.has_available_capacity());
    }

    #[test]
    fn no_capacity_when_stopped() {
        let mut f = Fixture::new();
        f.stream.stop();
        assert!(!f.stream.has_available_capacity());
        f.stream.flush_buffers();
        assert!(!f.stream.has_available_capacity());
    }
}
