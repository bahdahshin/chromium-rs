// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Decides when MP4 fragments are flushed, after `media/muxers/mp4_muxer.cc`.
//!
//! The C++ class builds the boxes through `Mp4MuxerDelegateInterface`, which
//! is not in this slice. Here the delegate is a trait, and the audio and video
//! parameter types are supplied by the caller.

use chromium_base::time::{TimeDelta, TimeTicks};

/// The shortest time between forced fragment flushes. The C++ value is
/// `Muxer::kMinimumForcedOutputDuration`: output at most 10 times a second.
pub const MINIMUM_FORCED_OUTPUT_DURATION: TimeDelta = TimeDelta::from_millis(100);

/// Audio codecs that the muxer can be created with. Only the two that MP4
/// audio tracks use are named. The other codecs are `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCodec {
    Aac,
    Opus,
    Other,
}

/// Errors from `Mp4Muxer`. The C++ code `CHECK`s these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mp4MuxerError {
    /// Neither video nor audio is enabled.
    NoTrack,
    /// Audio is enabled with a codec that MP4 does not carry.
    UnsupportedAudioCodec,
    /// A frame arrived for a track that is not enabled.
    TrackNotEnabled,
}

/// The encoded bytes of one frame, with the key frame flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedData {
    pub is_key_frame: bool,
    pub data: Vec<u8>,
}

/// Parameters of a frame, which say which track it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameParams<A, V> {
    Audio(A),
    Video(V),
}

/// A frame as the muxer receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedFrame<A, V> {
    pub params: FrameParams<A, V>,
    /// The codec description, which the first frame of a track must carry.
    pub codec_description: Option<Vec<u8>>,
    pub data: EncodedData,
}

/// The box building part of the muxer. The C++ `Mp4MuxerDelegateInterface`.
pub trait Mp4MuxerDelegateInterface {
    type AudioParams;
    type VideoParams;

    fn add_video_frame(
        &mut self,
        params: &Self::VideoParams,
        data: EncodedData,
        codec_description: Option<Vec<u8>>,
        timestamp: TimeTicks,
    );

    fn add_audio_frame(
        &mut self,
        params: &Self::AudioParams,
        data: EncodedData,
        codec_description: Option<Vec<u8>>,
        timestamp: TimeTicks,
    );

    /// Writes out everything buffered. Returns false on failure.
    fn flush(&mut self) -> bool;

    /// Ends the current fragment. Returns false on failure.
    fn flush_fragment(&mut self) -> bool;
}

/// Muxes encoded frames into MP4 by forwarding them to a delegate. It decides
/// when fragments are flushed, so that data is output at least every
/// `max_data_output_interval`.
pub struct Mp4Muxer<D: Mp4MuxerDelegateInterface> {
    delegate: D,
    max_data_output_interval: TimeDelta,
    /// Start time of the current fragment. Set on the first frame and after
    /// each forced flush.
    flush_origin: Option<TimeDelta>,
    video_ended: bool,
    has_video: bool,
    has_audio: bool,
}

impl<D: Mp4MuxerDelegateInterface> Mp4Muxer<D> {
    /// `audio_codec` should match the codec of the audio frames. If set,
    /// `max_data_output_interval` is the longest time that may pass without
    /// output. Values below `MINIMUM_FORCED_OUTPUT_DURATION` are raised to it.
    pub fn new(
        audio_codec: AudioCodec,
        has_video: bool,
        has_audio: bool,
        delegate: D,
        max_data_output_interval: Option<TimeDelta>,
    ) -> Result<Self, Mp4MuxerError> {
        if !has_video && !has_audio {
            return Err(Mp4MuxerError::NoTrack);
        }
        if has_audio && !matches!(audio_codec, AudioCodec::Aac | AudioCodec::Opus) {
            return Err(Mp4MuxerError::UnsupportedAudioCodec);
        }
        Ok(Self {
            delegate,
            max_data_output_interval: max_data_output_interval
                .unwrap_or(TimeDelta::ZERO)
                .max(MINIMUM_FORCED_OUTPUT_DURATION),
            flush_origin: None,
            video_ended: false,
            has_video,
            has_audio,
        })
    }

    /// Adds one frame. `relative_timestamp` is measured from the start of the
    /// media.
    pub fn put_frame(
        &mut self,
        frame: EncodedFrame<D::AudioParams, D::VideoParams>,
        relative_timestamp: TimeDelta,
    ) -> Result<(), Mp4MuxerError> {
        let timestamp = TimeTicks::default() + relative_timestamp;
        match frame.params {
            FrameParams::Audio(params) => {
                if !self.has_audio {
                    return Err(Mp4MuxerError::TrackNotEnabled);
                }
                self.delegate.add_audio_frame(
                    &params,
                    frame.data,
                    frame.codec_description,
                    timestamp,
                );
                // Without video, or once video has ended, there is no key frame
                // to wait for, so the fragment may be flushed on audio.
                if !self.has_video || self.video_ended {
                    self.maybe_force_fragment_flush(relative_timestamp);
                }
            }
            FrameParams::Video(params) => {
                if !self.has_video {
                    return Err(Mp4MuxerError::TrackNotEnabled);
                }
                // A `trun` box cannot be split, because its count must match
                // the sample entries. Fragments start on key frames, so the
                // flush check happens only at a key frame.
                let is_key_frame = frame.data.is_key_frame;
                if is_key_frame {
                    self.maybe_force_fragment_flush(relative_timestamp);
                }
                self.delegate.add_video_frame(
                    &params,
                    frame.data,
                    frame.codec_description,
                    timestamp,
                );
            }
        }
        Ok(())
    }

    /// Writes out everything buffered. Returns false if the delegate fails.
    pub fn flush(&mut self) -> bool {
        self.delegate.flush()
    }

    /// Records that the video track has ended.
    pub fn on_video_ended(&mut self) {
        self.video_ended = true;
    }

    /// Ends the fragment when `max_data_output_interval` has passed since the
    /// fragment started. The first call only records the start time.
    fn maybe_force_fragment_flush(&mut self, media_relative_timestamp: TimeDelta) {
        match self.flush_origin {
            Some(origin) => {
                if media_relative_timestamp - origin >= self.max_data_output_interval {
                    // The result is ignored, as in the C++ code.
                    let _ = self.delegate.flush_fragment();
                    self.flush_origin = Some(media_relative_timestamp);
                }
            }
            None => {
                self.flush_origin = Some(media_relative_timestamp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestAudio {
        format: &'static str,
        sample_rate: u32,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestVideo {
        frame_rate: u32,
        codec: &'static str,
    }

    /// One call to `add_*_frame`: params, bytes, codec description, time.
    type Call<P> = (P, Vec<u8>, Option<Vec<u8>>, TimeTicks);

    /// Records the calls that the muxer makes, and returns scripted results.
    #[derive(Default)]
    struct FakeDelegate {
        audio_calls: Vec<Call<TestAudio>>,
        video_calls: Vec<Call<TestVideo>>,
        flush_results: VecDeque<bool>,
        flush_calls: usize,
        flush_fragment_calls: usize,
    }

    impl Mp4MuxerDelegateInterface for FakeDelegate {
        type AudioParams = TestAudio;
        type VideoParams = TestVideo;

        fn add_video_frame(
            &mut self,
            params: &TestVideo,
            data: EncodedData,
            codec_description: Option<Vec<u8>>,
            timestamp: TimeTicks,
        ) {
            self.video_calls
                .push((params.clone(), data.data, codec_description, timestamp));
        }

        fn add_audio_frame(
            &mut self,
            params: &TestAudio,
            data: EncodedData,
            codec_description: Option<Vec<u8>>,
            timestamp: TimeTicks,
        ) {
            self.audio_calls
                .push((params.clone(), data.data, codec_description, timestamp));
        }

        fn flush(&mut self) -> bool {
            self.flush_calls += 1;
            self.flush_results.pop_front().unwrap_or(true)
        }

        fn flush_fragment(&mut self) -> bool {
            self.flush_fragment_calls += 1;
            true
        }
    }

    /// The (has_video, has_audio) combinations of the C++ test.
    const TEST_CASES: [(bool, bool); 3] = [(true, false), (false, true), (true, true)];

    const AUDIO_SAMPLE_RATE: u32 = 44100;

    fn audio_params() -> TestAudio {
        TestAudio {
            format: "AUDIO_PCM_LOW_LATENCY",
            sample_rate: AUDIO_SAMPLE_RATE,
        }
    }

    fn video_params() -> TestVideo {
        TestVideo {
            frame_rate: 30,
            codec: "h264",
        }
    }

    fn data(bytes: &str, is_key_frame: bool) -> EncodedData {
        EncodedData {
            is_key_frame,
            data: bytes.as_bytes().to_vec(),
        }
    }

    fn audio_frame(
        bytes: &str,
        is_key_frame: bool,
        codec: Option<Vec<u8>>,
    ) -> EncodedFrame<TestAudio, TestVideo> {
        EncodedFrame {
            params: FrameParams::Audio(audio_params()),
            codec_description: codec,
            data: data(bytes, is_key_frame),
        }
    }

    fn video_frame(
        bytes: &str,
        is_key_frame: bool,
        codec: Option<Vec<u8>>,
    ) -> EncodedFrame<TestAudio, TestVideo> {
        EncodedFrame {
            params: FrameParams::Video(video_params()),
            codec_description: codec,
            data: data(bytes, is_key_frame),
        }
    }

    fn new_muxer(
        has_video: bool,
        has_audio: bool,
        max_data_output_interval: Option<TimeDelta>,
    ) -> Mp4Muxer<FakeDelegate> {
        Mp4Muxer::new(
            AudioCodec::Aac,
            has_video,
            has_audio,
            FakeDelegate::default(),
            max_data_output_interval,
        )
        .expect("valid muxer")
    }

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn forwards_flush() {
        for (has_video, has_audio) in TEST_CASES {
            let mut muxer = new_muxer(has_video, has_audio, None);
            muxer.delegate.flush_results = VecDeque::from([false, true]);
            assert!(!muxer.flush());
            assert!(muxer.flush());
            assert_eq!(muxer.delegate.flush_calls, 2);
        }
    }

    #[test]
    fn forwards_frames() {
        for (has_video, has_audio) in TEST_CASES {
            let mut muxer = new_muxer(has_video, has_audio, None);
            if has_audio {
                assert!(muxer
                    .put_frame(audio_frame("a1", true, Some(vec![99])), ms(10))
                    .is_ok());
                assert!(muxer
                    .put_frame(audio_frame("a2", true, None), ms(20))
                    .is_ok());
                assert_eq!(
                    muxer.delegate.audio_calls,
                    vec![
                        (
                            audio_params(),
                            b"a1".to_vec(),
                            Some(vec![99]),
                            TimeTicks::default() + ms(10)
                        ),
                        (
                            audio_params(),
                            b"a2".to_vec(),
                            None,
                            TimeTicks::default() + ms(20)
                        ),
                    ]
                );
            }
            if has_video {
                assert!(muxer
                    .put_frame(video_frame("v1", true, Some(vec![66])), ms(30))
                    .is_ok());
                assert!(muxer
                    .put_frame(video_frame("v2", false, None), ms(40))
                    .is_ok());
                assert_eq!(
                    muxer.delegate.video_calls,
                    vec![
                        (
                            video_params(),
                            b"v1".to_vec(),
                            Some(vec![66]),
                            TimeTicks::default() + ms(30)
                        ),
                        (
                            video_params(),
                            b"v2".to_vec(),
                            None,
                            TimeTicks::default() + ms(40)
                        ),
                    ]
                );
            }
        }
    }

    #[test]
    fn does_not_flush_on_insufficiently_spaced_frames() {
        // This test needs video.
        for (has_video, has_audio) in TEST_CASES.into_iter().filter(|c| c.0) {
            let mut muxer = new_muxer(has_video, has_audio, Some(TimeDelta::from_secs(2)));
            assert!(muxer
                .put_frame(video_frame("v1", true, Some(vec![1])), ms(0))
                .is_ok());
            assert!(muxer
                .put_frame(video_frame("v2", false, None), ms(33))
                .is_ok());
            // Insert a key frame just before the duration limit. No flush is
            // expected.
            assert!(muxer
                .put_frame(
                    video_frame("v2", true, Some(vec![1])),
                    TimeDelta::from_secs(2) - ms(1)
                )
                .is_ok());
            assert_eq!(muxer.delegate.flush_fragment_calls, 0);
        }
    }

    #[test]
    fn flushes_on_sufficiently_spaced_frames_for_video() {
        // This test needs video.
        for (has_video, has_audio) in TEST_CASES.into_iter().filter(|c| c.0) {
            let mut muxer = new_muxer(has_video, has_audio, Some(TimeDelta::from_secs(2)));
            assert!(muxer
                .put_frame(video_frame("v1", true, Some(vec![1])), ms(0))
                .is_ok());
            assert!(muxer
                .put_frame(video_frame("v2", false, None), TimeDelta::ZERO)
                .is_ok());
            // The media time reaches the next flush, so the next key frame
            // flushes the fragment.
            assert!(muxer
                .put_frame(
                    video_frame("v2", true, Some(vec![1])),
                    TimeDelta::from_secs(2)
                )
                .is_ok());
            assert_eq!(muxer.delegate.flush_fragment_calls, 1);
        }
    }

    #[test]
    fn flushes_on_sufficiently_spaced_frames_for_audio_only() {
        // This test is for audio without video.
        for (has_video, has_audio) in TEST_CASES.into_iter().filter(|c| !c.0) {
            let mut muxer = new_muxer(has_video, has_audio, Some(TimeDelta::from_secs(2)));
            assert!(muxer
                .put_frame(audio_frame("a1", true, Some(vec![1])), ms(0))
                .is_ok());
            assert!(muxer
                .put_frame(audio_frame("a2", false, None), TimeDelta::ZERO)
                .is_ok());
            assert!(muxer
                .put_frame(
                    audio_frame("a2", true, Some(vec![1])),
                    TimeDelta::from_secs(2)
                )
                .is_ok());
            assert_eq!(muxer.delegate.flush_fragment_calls, 1);
        }
    }

    #[test]
    fn constructor_and_frame_errors() {
        let no_track = Mp4Muxer::new(AudioCodec::Aac, false, false, FakeDelegate::default(), None);
        assert!(matches!(no_track, Err(Mp4MuxerError::NoTrack)));
        let bad_codec = Mp4Muxer::new(
            AudioCodec::Other,
            false,
            true,
            FakeDelegate::default(),
            None,
        );
        assert!(matches!(
            bad_codec,
            Err(Mp4MuxerError::UnsupportedAudioCodec)
        ));

        let mut video_only = new_muxer(true, false, None);
        assert_eq!(
            video_only.put_frame(audio_frame("a", true, None), ms(0)),
            Err(Mp4MuxerError::TrackNotEnabled)
        );
        let mut audio_only = new_muxer(false, true, None);
        assert_eq!(
            audio_only.put_frame(video_frame("v", true, None), ms(0)),
            Err(Mp4MuxerError::TrackNotEnabled)
        );
    }

    #[test]
    fn interval_is_raised_to_the_minimum() {
        let muxer = new_muxer(true, false, Some(ms(1)));
        assert_eq!(
            muxer.max_data_output_interval,
            MINIMUM_FORCED_OUTPUT_DURATION
        );
    }
}
