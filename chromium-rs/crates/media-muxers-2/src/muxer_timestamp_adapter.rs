// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The adapter in front of a muxer, after `media/muxers/muxer_timestamp_adapter.h`
//! and `muxer_timestamp_adapter.cc`.
//!
//! The adapter emits frames to the muxer in timestamp order. It handles
//! pause and resume, and tracks that end or are muted.

use std::cmp::max;
use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};

use crate::muxer::{EncodedBuffer, EncodedFrame, FrameParams, Muxer};

/// Structure for keeping encoded frames in the internal queues.
struct QueuedFrame<M: Muxer> {
    frame: EncodedFrame<M>,
    /// Timestamp of the frame minus the total time in pause at the time.
    timestamp_minus_paused: TimeTicks,
}

/// Adapter for muxers that emits incoming samples in monotonically increasing
/// timestamp order. It covers MediaRecorder pause and resume, and tracks
/// ending and being enabled.
///
/// This type is thread-compatible, as in C++. It is not `Sync`.
pub struct MuxerTimestampAdapter<M: Muxer> {
    // The C++ source has an open item to support multiple tracks, see
    // http://crbug.com/528523. Until then, the flags below say which tracks
    // exist.
    has_video: bool,
    has_audio: bool,
    // The C++ class also writes `has_seen_video_`, but never reads it, so it
    // is not kept here.
    has_seen_audio: bool,
    muxer: M,
    last_video_timestamp: Option<TimeTicks>,
    last_audio_timestamp: Option<TimeTicks>,
    // The timestamp of the lowest timestamp audio or video sample, compensated
    // for the total time in pause at the time. Null until the first frame is
    // written.
    first_timestamp: TimeTicks,
    // The start of the current pause, if the adapter is paused.
    pause_start_time: Option<TimeTicks>,
    // The total time spent in pause so far.
    total_time_in_pause: TimeDelta,
    // Whether each track is live and enabled. Both start as true.
    video_track_live_and_enabled: bool,
    audio_track_live_and_enabled: bool,
    // Last timestamp written into the muxer.
    last_timestamp_written: TimeDelta,
    // The two queues keep frames until monotonically increasing timestamps can
    // be stored in the output without changing them.
    audio_frames: VecDeque<QueuedFrame<M>>,
    // If muxing audio and video, this queue holds frames until the first audio
    // frame appears.
    video_frames: VecDeque<QueuedFrame<M>>,
}

impl<M: Muxer> MuxerTimestampAdapter<M> {
    pub fn new(muxer: M, has_video: bool, has_audio: bool) -> Self {
        Self {
            has_video,
            has_audio,
            has_seen_audio: false,
            muxer,
            last_video_timestamp: None,
            last_audio_timestamp: None,
            first_timestamp: TimeTicks::default(),
            pause_start_time: None,
            total_time_in_pause: TimeDelta::ZERO,
            video_track_live_and_enabled: true,
            audio_track_live_and_enabled: true,
            last_timestamp_written: TimeDelta::ZERO,
            audio_frames: VecDeque::new(),
            video_frames: VecDeque::new(),
        }
    }

    /// Adds a video frame. `encoded_data` is the encoded output, and it
    /// includes any alpha data. An empty frame is skipped, and `true` is
    /// returned. Returns true if the data is accepted by the muxer, and false
    /// otherwise.
    pub fn on_encoded_video(
        &mut self,
        params: M::Video,
        codec_description: Option<M::CodecDescription>,
        encoded_data: M::Buffer,
        timestamp: TimeTicks,
    ) -> bool {
        if encoded_data.is_empty() {
            // Some encoders give sporadic zero-size data, see https://crbug.com/716451.
            return true;
        }

        // The C++ source has an open item to support multiple tracks, see
        // http://crbug.com/528523.
        if self.has_audio && !self.has_seen_audio {
            // Wait for the audio track. On a key frame, the queued frames before
            // it are no longer needed.
            if encoded_data.is_key_frame() {
                self.video_frames.clear();
            }
        }

        // Compensate for time in pause spent before the first frame.
        let timestamp_minus_paused = timestamp - self.total_time_in_pause;
        let timestamp_minus_paused = update_last_timestamp_and_get_next(
            &mut self.last_video_timestamp,
            timestamp_minus_paused,
        );
        self.video_frames.push_back(QueuedFrame {
            frame: EncodedFrame {
                params: FrameParams::Video(params),
                codec_description,
                data: encoded_data,
            },
            timestamp_minus_paused,
        });
        self.partially_flush_queues()
    }

    /// Adds an audio frame. Returns true if the data is accepted by the muxer,
    /// and false otherwise.
    pub fn on_encoded_audio(
        &mut self,
        params: M::Audio,
        codec_description: Option<M::CodecDescription>,
        mut encoded_data: M::Buffer,
        timestamp: TimeTicks,
    ) -> bool {
        self.has_seen_audio = true;

        // Compensate for time in pause spent before the first frame.
        let timestamp_minus_paused = timestamp - self.total_time_in_pause;
        // Every audio frame is a key frame, so that the video side may use it.
        encoded_data.set_is_key_frame(true);
        let timestamp_minus_paused = update_last_timestamp_and_get_next(
            &mut self.last_audio_timestamp,
            timestamp_minus_paused,
        );
        self.audio_frames.push_back(QueuedFrame {
            frame: EncodedFrame {
                params: FrameParams::Audio(params),
                codec_description,
                data: encoded_data,
            },
            timestamp_minus_paused,
        });
        self.partially_flush_queues()
    }

    /// Handles mute and tracks getting disabled. If a track is not live and
    /// enabled, the input for that track is ignored. Black frames or silence
    /// are output instead.
    pub fn set_live_and_enabled(&mut self, track_live_and_enabled: bool, is_video: bool) {
        if is_video {
            self.video_track_live_and_enabled = track_live_and_enabled;
        } else {
            self.audio_track_live_and_enabled = track_live_and_enabled;
        }
    }

    /// Handles video ending. This lets the muxer emit data without waiting for
    /// more video.
    pub fn on_video_ended(&mut self) {
        self.muxer.on_video_ended();
    }

    /// Makes the muxer change the timestamps of inputs, setting them to the
    /// last value before the pause. This removes the input from the
    /// presentation, while still keeping it. After [`Self::resume`], new
    /// inputs get muxer timestamps that start from the time of this call.
    ///
    /// `now` must be in the same time base as the timestamps passed to the
    /// `on_encoded_*` methods. Callers that coarsen the input timestamps must
    /// coarsen `now` the same way, since the time in pause is subtracted from
    /// the input timestamps.
    pub fn pause(&mut self, now: TimeTicks) {
        if self.pause_start_time.is_none() {
            self.pause_start_time = Some(now);
        }
    }

    /// Ends a pause started with [`Self::pause`]. `now` has the same meaning as
    /// in `pause`.
    pub fn resume(&mut self, now: TimeTicks) {
        if let Some(start) = self.pause_start_time {
            self.total_time_in_pause += max(now - start, TimeDelta::ZERO);
            self.pause_start_time = None;
        }
    }

    /// Drains and writes out all buffered frames and finalizes the output.
    /// Returns true on success, false otherwise.
    pub fn flush(&mut self) -> bool {
        self.flush_queues();
        self.muxer.flush()
    }

    /// The muxer that this adapter owns, for tests.
    pub fn muxer_for_testing(&self) -> &M {
        &self.muxer
    }

    /// Adds all currently buffered frames to the muxer in timestamp order,
    /// until the queues are empty.
    fn flush_queues(&mut self) {
        while (!self.video_frames.is_empty() || !self.audio_frames.is_empty())
            && self.flush_next_frame()
        {}
    }

    /// Flushes out frames to the muxer while keeping timestamps monotonic.
    /// Frames can stay in the queues after this call. Flushing stops when
    /// monotonic timestamps can no longer be guaranteed.
    fn partially_flush_queues(&mut self) -> bool {
        let mut result = true;
        // Timestamps are strictly sorted, unless a track is not live and
        // enabled. Then the sorting is relaxed, so that the live track can
        // drain.
        while (!self.has_video
            || !self.video_frames.is_empty()
            || !self.video_track_live_and_enabled)
            && (!self.has_audio
                || !self.audio_frames.is_empty()
                || !self.audio_track_live_and_enabled)
            && result
        {
            if self.video_frames.is_empty() && self.audio_frames.is_empty() {
                return true;
            }
            result = self.flush_next_frame();
        }
        result
    }

    /// Flushes out the next frame in timestamp order from the queues. Returns
    /// true on success, and false on muxer failure.
    ///
    /// The C++ code requires that at least one queue is not empty, and checks
    /// it with a `DCHECK`. Here an empty pair of queues returns true without
    /// doing anything. Both callers check this first.
    fn flush_next_frame(&mut self) -> bool {
        // Take video if it is queued, and either there is no queued audio, or
        // its timestamp is not after the audio timestamp.
        let take_video = match (self.video_frames.front(), self.audio_frames.front()) {
            (Some(video), Some(audio)) => {
                video.timestamp_minus_paused <= audio.timestamp_minus_paused
            }
            (Some(_), None) => true,
            (None, _) => false,
        };

        let queued = if take_video {
            self.video_frames.pop_front()
        } else {
            self.audio_frames.pop_front()
        };
        let Some(queued) = queued else {
            return true;
        };
        let QueuedFrame {
            frame,
            timestamp_minus_paused,
        } = queued;

        // Set the first timestamp if needed, so that relative timestamps can be
        // written into the muxer.
        if self.first_timestamp.is_null() {
            self.first_timestamp = timestamp_minus_paused;
        }

        // The live-and-enabled logic relaxes the strict timestamp sorting. So a
        // track's queue can drain completely while the other track is muted.
        // When the muted track is live and enabled again, the sorting starts
        // again. A track can get data before it becomes live and enabled, so
        // the muxer can see timestamps that go backwards, and it returns an
        // error. Rewriting timestamps keeps them monotonic.
        // Open item in the C++ source, crbug.com/40155764: consider marking a
        // track live and enabled when media appears, and removing this catch-all.
        let relative_timestamp = max(
            timestamp_minus_paused - self.first_timestamp,
            self.last_timestamp_written,
        );
        self.last_timestamp_written = relative_timestamp;

        self.muxer.put_frame(frame, relative_timestamp)
    }
}

impl<M: Muxer> Drop for MuxerTimestampAdapter<M> {
    fn drop(&mut self) {
        // The holder must flush before the muxer goes away. The result is not
        // reported, as in C++.
        let _ = self.flush();
    }
}

/// Keeps timestamps monotonic, despite timestamps that go backwards. The
/// function stores the larger of the last and the incoming timestamp, and
/// returns it.
fn update_last_timestamp_and_get_next(
    last_timestamp: &mut Option<TimeTicks>,
    timestamp: TimeTicks,
) -> TimeTicks {
    match last_timestamp {
        None => {
            *last_timestamp = Some(timestamp);
            timestamp
        }
        Some(last) => {
            // In theory, time increases monotonically. In practice it does not.
            // See http://crbug/618407.
            // Open item in the C++ source, crbug.com/40286147: consider not re-using
            // the last timestamp for MP4.
            *last = max(*last, timestamp);
            *last
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::time::{TimeDelta, TimeTicks};

    use super::MuxerTimestampAdapter;
    use crate::muxer::{EncodedBuffer, EncodedFrame, FrameParams, MediaTypes, Muxer};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        Audio,
        Video,
    }

    /// Stand-in for `DecoderBuffer`. The data and the alpha data are copied.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestBuffer {
        data: Vec<u8>,
        alpha_data: Vec<u8>,
        is_key_frame: bool,
    }

    impl TestBuffer {
        fn new(data: &str, alpha_data: &str) -> Self {
            Self {
                data: data.as_bytes().to_vec(),
                alpha_data: alpha_data.as_bytes().to_vec(),
                is_key_frame: false,
            }
        }
    }

    impl EncodedBuffer for TestBuffer {
        fn size(&self) -> usize {
            self.data.len()
        }
        fn is_key_frame(&self) -> bool {
            self.is_key_frame
        }
        fn set_is_key_frame(&mut self, is_key_frame: bool) {
            self.is_key_frame = is_key_frame;
        }
    }

    /// One call to `put_frame`, as the mock records it.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Put {
        kind: Kind,
        relative_timestamp: TimeDelta,
        data: Vec<u8>,
        alpha_data: Vec<u8>,
        is_key_frame: bool,
    }

    #[derive(Default)]
    struct Recorder {
        puts: Vec<Put>,
        // Results for the next `put_frame` calls. When empty, `put_result`
        // is used.
        put_results: VecDeque<bool>,
        put_result: bool,
        flush_result: bool,
        flush_calls: u32,
    }

    /// Stand-in for a muxer. The recorder is shared, so that a test can read it
    /// after the adapter has been dropped.
    struct MockMuxer {
        recorder: Rc<RefCell<Recorder>>,
    }

    impl MediaTypes for MockMuxer {
        type Audio = ();
        type Video = ();
        type CodecDescription = ();
        type Buffer = TestBuffer;
    }

    impl Muxer for MockMuxer {
        fn flush(&mut self) -> bool {
            let mut rec = self.recorder.borrow_mut();
            rec.flush_calls += 1;
            rec.flush_result
        }

        fn put_frame(&mut self, frame: EncodedFrame<Self>, relative_timestamp: TimeDelta) -> bool {
            let kind = match frame.params {
                FrameParams::Audio(()) => Kind::Audio,
                FrameParams::Video(()) => Kind::Video,
            };
            let mut rec = self.recorder.borrow_mut();
            rec.puts.push(Put {
                kind,
                relative_timestamp,
                data: frame.data.data.clone(),
                alpha_data: frame.data.alpha_data.clone(),
                is_key_frame: frame.data.is_key_frame,
            });
            match rec.put_results.pop_front() {
                Some(result) => result,
                None => rec.put_result,
            }
        }
    }

    fn ms(n: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_millis(n))
    }

    fn new_adapter(
        has_video: bool,
        has_audio: bool,
        put_result: bool,
        flush_result: bool,
    ) -> (MuxerTimestampAdapter<MockMuxer>, Rc<RefCell<Recorder>>) {
        let recorder = Rc::new(RefCell::new(Recorder {
            put_result,
            flush_result,
            ..Default::default()
        }));
        let adapter = MuxerTimestampAdapter::new(
            MockMuxer {
                recorder: recorder.clone(),
            },
            has_video,
            has_audio,
        );
        (adapter, recorder)
    }

    /// The adapter in the tests with "successful" puts. Its puts and flushes
    /// return true, as `SuccessfulMuxer` does in the C++ test.
    fn successful_adapter(
        has_video: bool,
        has_audio: bool,
    ) -> (MuxerTimestampAdapter<MockMuxer>, Rc<RefCell<Recorder>>) {
        new_adapter(has_video, has_audio, true, true)
    }

    fn put_audio(adapter: &mut MuxerTimestampAdapter<MockMuxer>, data: &str, ts_ms: i64) -> bool {
        adapter.on_encoded_audio((), None, TestBuffer::new(data, ""), ms(ts_ms))
    }

    fn put_video(
        adapter: &mut MuxerTimestampAdapter<MockMuxer>,
        data: &str,
        alpha: &str,
        ts_ms: i64,
        key_frame: bool,
    ) -> bool {
        let mut buffer = TestBuffer::new(data, alpha);
        buffer.is_key_frame = key_frame;
        adapter.on_encoded_video((), None, buffer, ms(ts_ms))
    }

    /// The expected put. Audio is always a key frame, as the adapter sets it.
    /// The tests that check key frames do so on their own.
    fn put(kind: Kind, relative_ms: i64, data: &str, alpha: &str) -> Put {
        Put {
            kind,
            relative_timestamp: TimeDelta::from_millis(relative_ms),
            data: data.as_bytes().to_vec(),
            alpha_data: alpha.as_bytes().to_vec(),
            is_key_frame: kind == Kind::Audio,
        }
    }

    /// The (kind, relative timestamp in ms) pairs of the puts.
    fn kinds_and_ms(rec: &Recorder) -> Vec<(Kind, i64)> {
        rec.puts
            .iter()
            .map(|p| (p.kind, p.relative_timestamp.in_millis()))
            .collect()
    }

    #[test]
    fn forwards_audio_samples() {
        let (mut adapter, rec) = successful_adapter(false, true);
        assert!(put_audio(&mut adapter, "f1", 1));
        assert!(put_audio(&mut adapter, "f2", 2));
        drop(adapter);
        assert_eq!(
            rec.borrow().puts,
            vec![put(Kind::Audio, 0, "f1", ""), put(Kind::Audio, 1, "f2", "")]
        );
    }

    #[test]
    fn forwards_video_samples() {
        let (mut adapter, rec) = successful_adapter(true, false);
        assert!(put_video(&mut adapter, "f1", "a1", 2, false));
        assert!(put_video(&mut adapter, "f2", "a2", 3, false));
        drop(adapter);
        assert_eq!(
            rec.borrow().puts,
            vec![
                put(Kind::Video, 0, "f1", "a1"),
                put(Kind::Video, 1, "f2", "a2"),
            ]
        );
    }

    #[test]
    fn forwards_audio_video_samples() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_video(&mut adapter, "f1", "a1", 3, false));
        assert!(put_audio(&mut adapter, "f1", 4));
        drop(adapter);
        assert_eq!(
            rec.borrow().puts,
            vec![
                put(Kind::Video, 0, "f1", "a1"),
                put(Kind::Audio, 1, "f1", ""),
            ]
        );
    }

    #[test]
    fn handles_muxer_error_in_audio_then_video() {
        let (mut adapter, rec) = new_adapter(true, true, true, true);
        rec.borrow_mut().put_results = VecDeque::from([false, true]);
        let audio_success = put_audio(&mut adapter, "data", 1);
        let video_success = put_video(&mut adapter, "data", "", 2, false);
        assert!(!(audio_success && video_success));
    }

    #[test]
    fn handles_muxer_error_in_video_then_audio() {
        let (mut adapter, rec) = new_adapter(true, true, true, true);
        rec.borrow_mut().put_results = VecDeque::from([false, true]);
        let video_success = put_video(&mut adapter, "data", "", 1, false);
        let audio_success = put_audio(&mut adapter, "data", 2);
        assert!(!(audio_success && video_success));
    }

    #[test]
    fn ignores_empty_video_frame() {
        let (mut adapter, rec) = successful_adapter(true, false);
        assert!(put_video(&mut adapter, "", "", 0, false));
        drop(adapter);
        assert!(rec.borrow().puts.is_empty());
    }

    #[test]
    fn video_kept_while_waiting_for_audio() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_video(&mut adapter, "data", "", 1, true));
        assert!(put_video(&mut adapter, "data", "", 2, false));
        assert!(put_video(&mut adapter, "data", "", 3, false));
        assert!(put_audio(&mut adapter, "data", 4));
        drop(adapter);
        assert_eq!(
            kinds_and_ms(&rec.borrow()),
            vec![
                (Kind::Video, 0),
                (Kind::Video, 1),
                (Kind::Video, 2),
                (Kind::Audio, 3),
            ]
        );
    }

    #[test]
    fn compensates_for_paused_time_with_video() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_video(&mut adapter, "data", "", 123, true));
        adapter.pause(ms(1000));
        adapter.resume(ms(1200));
        assert!(put_video(&mut adapter, "data", "", 123 + 266, false));
        drop(adapter);
        assert_eq!(
            kinds_and_ms(&rec.borrow()),
            vec![(Kind::Video, 0), (Kind::Video, 66)]
        );
    }

    #[test]
    fn compensates_for_paused_time_with_audio() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_audio(&mut adapter, "data", 234));
        adapter.pause(ms(1000));
        adapter.resume(ms(1000 + 666));
        assert!(put_audio(&mut adapter, "data", 234 + 686));
        drop(adapter);
        assert_eq!(
            kinds_and_ms(&rec.borrow()),
            vec![(Kind::Audio, 0), (Kind::Audio, 20)]
        );
    }

    #[test]
    fn compensates_for_paused_time_with_audio_and_video() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_audio(&mut adapter, "data", 234));
        assert!(put_video(&mut adapter, "data", "", 234 + 1, true));
        adapter.pause(ms(1000));
        adapter.resume(ms(1000 + 300));
        assert!(put_audio(&mut adapter, "data", 234 + 321));
        assert!(put_video(&mut adapter, "data", "", 234 + 315, false));
        drop(adapter);
        assert_eq!(
            kinds_and_ms(&rec.borrow()),
            vec![
                (Kind::Audio, 0),
                (Kind::Video, 1),
                (Kind::Video, 15),
                (Kind::Audio, 21),
            ]
        );
    }

    #[test]
    fn uses_supplied_time_for_paused_time() {
        let (mut adapter, rec) = successful_adapter(true, false);
        assert!(put_video(&mut adapter, "data", "", 100, true));
        // The supplied times are used, not the system clock. Callers can then
        // coarsen them the same way as the frame timestamps.
        adapter.pause(ms(110));
        adapter.resume(ms(150));
        assert!(put_video(&mut adapter, "data", "", 160, false));
        drop(adapter);
        assert_eq!(
            kinds_and_ms(&rec.borrow()),
            vec![(Kind::Video, 0), (Kind::Video, 20)]
        );
    }

    #[test]
    fn releases_audio_data_while_video_muted() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_video(&mut adapter, "data", "", 1, true));
        assert!(put_audio(&mut adapter, "data", 1));
        // Mute video. The muxer releases audio, on the basis that no video
        // will come while muted.
        adapter.set_live_and_enabled(false, true);
        let before = rec.borrow().puts.len();
        assert!(put_audio(&mut adapter, "data", 2));
        assert!(put_audio(&mut adapter, "data", 3));
        assert!(put_audio(&mut adapter, "data", 4));
        assert!(put_audio(&mut adapter, "data", 5));
        // The last audio frame goes too. Four calls and one extra put.
        assert_eq!(rec.borrow().puts.len() - before, 4 + 1);
    }

    #[test]
    fn releases_video_data_while_audio_muted() {
        let (mut adapter, rec) = successful_adapter(true, true);
        assert!(put_audio(&mut adapter, "data", 1));
        assert!(put_video(&mut adapter, "data", "", 1, true));
        adapter.set_live_and_enabled(false, false);
        let before = rec.borrow().puts.len();
        assert!(put_video(&mut adapter, "data", "", 2, false));
        assert!(put_video(&mut adapter, "data", "", 3, false));
        assert!(put_video(&mut adapter, "data", "", 4, false));
        assert!(put_video(&mut adapter, "data", "", 5, false));
        assert_eq!(rec.borrow().puts.len() - before, 4 + 1);
    }

    #[test]
    fn flush_on_destruction() {
        for (has_video, has_audio) in [(true, false), (false, false), (true, false)] {
            let (adapter, rec) = successful_adapter(has_video, has_audio);
            drop(adapter);
            assert_eq!(rec.borrow().flush_calls, 1);
        }
    }

    #[test]
    fn forwards_flush() {
        for (has_video, has_audio) in [(true, false), (false, false), (true, false)] {
            let (mut adapter, rec) = successful_adapter(has_video, has_audio);
            assert!(adapter.flush());
            assert_eq!(rec.borrow().flush_calls, 1);
            drop(adapter);
            // The destructor flushes again.
            assert_eq!(rec.borrow().flush_calls, 2);
        }
    }

    #[test]
    fn audio_frames_are_marked_as_key_frames() {
        let (mut adapter, rec) = successful_adapter(false, true);
        assert!(put_audio(&mut adapter, "data", 0));
        drop(adapter);
        let rec = rec.borrow();
        assert_eq!(rec.puts.len(), 1);
        assert!(rec.puts[0].is_key_frame);
    }

    #[test]
    fn video_key_frame_flag_is_kept() {
        let (mut adapter, rec) = successful_adapter(true, false);
        assert!(put_video(&mut adapter, "data", "", 0, true));
        assert!(put_video(&mut adapter, "data", "", 1, false));
        drop(adapter);
        let rec = rec.borrow();
        assert!(rec.puts[0].is_key_frame);
        assert!(!rec.puts[1].is_key_frame);
    }
}
