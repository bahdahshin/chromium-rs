// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `es_adapter_video`.
//!
//! The buffers are a fake implementation of [`StreamParserBufferLike`], with
//! the behaviour of `StreamParserBuffer::CopyFrom` and of the setters that the
//! C++ tests use. The expected strings are those of the C++ tests.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::NO_TRANSFORMATION;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::video_decoder_config::AlphaMode;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// A buffer with the fields that the adapter reads and writes.
#[derive(Clone, Debug)]
struct FakeBuffer {
    timestamp: TimeDelta,
    duration: TimeDelta,
    is_key_frame: bool,
    decode_timestamp: Option<DecodeTimestamp>,
    type_: Type,
    track_id: TrackId,
    data: Vec<u8>,
}

impl StreamParserBufferLike for FakeBuffer {
    fn timestamp(&self) -> TimeDelta {
        self.timestamp
    }
    fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.timestamp = timestamp;
    }
    fn duration(&self) -> TimeDelta {
        self.duration
    }
    fn set_duration(&mut self, duration: TimeDelta) {
        self.duration = duration;
    }
    fn is_key_frame(&self) -> bool {
        self.is_key_frame
    }
    fn get_decode_timestamp(&self) -> DecodeTimestamp {
        // Without a decode timestamp, the presentation timestamp is used.
        self.decode_timestamp
            .unwrap_or_else(|| DecodeTimestamp::from_presentation_time(self.timestamp))
    }
    fn set_decode_timestamp(&mut self, timestamp: DecodeTimestamp) {
        self.decode_timestamp = Some(timestamp);
    }
    fn type_(&self) -> Type {
        self.type_
    }
    fn track_id(&self) -> TrackId {
        self.track_id
    }
    fn data(&self) -> &[u8] {
        &self.data
    }
    fn copy_from(data: &[u8], is_key_frame: bool, type_: Type, track_id: TrackId) -> Self {
        FakeBuffer {
            timestamp: NO_TIMESTAMP,
            duration: NO_TIMESTAMP,
            is_key_frame,
            decode_timestamp: None,
            type_,
            track_id,
            data: data.to_vec(),
        }
    }
}

fn create_fake_video_config() -> VideoDecoderConfig {
    let coded_size = Size::new(320, 240);
    let visible_rect = Rect::new(320, 240);
    let natural_size = Size::new(320, 240);
    VideoDecoderConfig::new(
        VideoCodec::H264,
        VideoCodecProfile::H264Main,
        AlphaMode::IsOpaque,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        coded_size,
        visible_rect,
        natural_size,
        &[],
        EncryptionScheme::Unencrypted,
    )
}

/// `GenerateFakeBuffers`: a buffer per entry, with the PTS in milliseconds, or
/// no timestamp for a negative PTS.
fn generate_fake_buffers(frame_pts_ms: &[i64], is_key_frame: &[bool]) -> Vec<FakeBuffer> {
    let dummy_buffer = [0u8; 4];
    frame_pts_ms
        .iter()
        .zip(is_key_frame)
        .map(|(&pts, &key)| {
            let mut buffer = FakeBuffer::copy_from(&dummy_buffer, key, Type::Video, 0);
            if pts < 0 {
                buffer.set_timestamp(NO_TIMESTAMP);
            } else {
                buffer.set_timestamp(TimeDelta::from_millis(pts));
            }
            buffer
        })
        .collect()
}

/// Feeds `buffers` to an adapter and returns the descriptors of the emitted
/// buffers: the duration in milliseconds and whether each is a key frame.
fn run_adapter_test(buffers: Vec<FakeBuffer>) -> String {
    let descriptors = Rc::new(RefCell::new(String::new()));
    let descriptors_for_emit = Rc::clone(&descriptors);
    let mut adapter = EsAdapterVideo::new(
        Box::new(|_config: &VideoDecoderConfig| {}),
        Box::new(move |buffer: FakeBuffer| {
            let mut out = descriptors_for_emit.borrow_mut();
            out.push_str(&format!(
                "({},{}) ",
                buffer.duration().in_millis(),
                if buffer.is_key_frame { "Y" } else { "N" }
            ));
        }),
    );

    adapter.on_config_changed(&create_fake_video_config());
    for buffer in buffers {
        adapter.on_new_buffer(buffer);
    }
    adapter.flush();

    let s = descriptors.borrow().clone();
    s.trim().to_string()
}

#[test]
fn frame_duration_simple_gop() {
    // PTS for a GOP without B frames: strictly increasing.
    let pts_ms = [30, 31, 33, 36, 40, 45, 51, 58];
    let is_key_frame = [true, false, false, false, false, false, false, false];
    let buffers = generate_fake_buffers(&pts_ms, &is_key_frame);
    assert_eq!(
        "(1,Y) (2,N) (3,N) (4,N) (5,N) (6,N) (7,N) (7,N)",
        run_adapter_test(buffers)
    );
}

#[test]
fn frame_duration_complex_gop() {
    // PTS for a GOP with B frames.
    let pts_ms = [30, 120, 60, 90, 210, 150, 180, 300, 240, 270];
    let is_key_frame = [
        true, false, false, false, false, false, false, false, false, false,
    ];
    let buffers = generate_fake_buffers(&pts_ms, &is_key_frame);
    assert_eq!(
        "(30,Y) (30,N) (30,N) (30,N) (30,N) (30,N) (30,N) (30,N) (30,N) (30,N)",
        run_adapter_test(buffers)
    );
}

#[test]
fn leading_non_key_frames() {
    let pts_ms = [30, 40, 50, 120, 150, 180];
    let is_key_frame = [false, false, false, true, false, false];
    let buffers = generate_fake_buffers(&pts_ms, &is_key_frame);
    assert_eq!(
        "(30,Y) (30,Y) (30,Y) (30,Y) (30,N) (30,N)",
        run_adapter_test(buffers)
    );
}

#[test]
fn leading_key_frame_with_no_timestamp() {
    let pts_ms = [-1, 40, 50, 120, 150, 180];
    let is_key_frame = [true, false, false, true, false, false];
    let buffers = generate_fake_buffers(&pts_ms, &is_key_frame);
    assert_eq!(
        "(40,Y) (40,Y) (30,Y) (30,N) (30,N)",
        run_adapter_test(buffers)
    );
}

#[test]
fn leading_frames_with_no_timestamp() {
    let pts_ms = [-1, -1, 50, 120, 150, 180];
    let is_key_frame = [false, false, false, true, false, false];
    let buffers = generate_fake_buffers(&pts_ms, &is_key_frame);
    assert_eq!("(70,Y) (30,Y) (30,N) (30,N)", run_adapter_test(buffers));
}
