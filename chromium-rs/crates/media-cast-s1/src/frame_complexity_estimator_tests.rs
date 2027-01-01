// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cast/encoding/frame_complexity_estimator_unittest.cc`.

use std::rc::Rc;

use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::{Plane, VideoFrame};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use crate::frame_complexity_estimator::FrameComplexityEstimator;

/// Creates an I420 frame whose Y plane holds `y_plane_data`.
fn create_frame(y_plane_data: &[u8], size: Size) -> Rc<VideoFrame> {
    let mut result = VideoFrame::create_frame(
        VideoPixelFormat::I420,
        &size,
        &Rect::from_size(size),
        &size,
        chromium_base::time::TimeDelta::ZERO,
    )
    .expect("test frame");
    let stride = result.stride(Plane::Y);
    let width = size.width() as usize;
    let frame = Rc::get_mut(&mut result).expect("unique test frame");
    let dest = frame.get_writable_visible_plane_data(Plane::Y);
    for y in 0..size.height() as usize {
        let dest_row = &mut dest[y * stride..y * stride + width];
        dest_row.copy_from_slice(&y_plane_data[y * width..y * width + width]);
    }
    result
}

#[test]
fn estimates_for_trivial_frames() {
    let mut fce = FrameComplexityEstimator::new();
    let frame_size = Size::new(320, 180);
    let area = (frame_size.width() * frame_size.height()) as usize;

    let black_frame_data = vec![0u8; area];
    let black_frame = create_frame(&black_frame_data, frame_size);

    // A solid color frame should always generate a minimum complexity value
    // (0.0) as a key frame. If it is provided repeatedly as delta frames, the
    // minimum complexity value should be repeatedly generated since there is no
    // difference between frames.
    assert_eq!(Some(0.0), fce.estimate_for_key_frame(&black_frame));
    for _ in 0..3 {
        assert_eq!(Some(0.0), fce.estimate_for_delta_frame(&black_frame));
    }

    let checkerboard_frame_data: Vec<u8> = (0..area)
        .map(|i| if i % 2 == 0 { 0 } else { 255 })
        .collect();
    let checkerboard_frame = create_frame(&checkerboard_frame_data, frame_size);

    // Now, introduce a frame with a checkerboard pattern. Half of the pixels
    // will have a difference of 255, and half will have zero difference.
    // Therefore, the Shannon Entropy should be 1.0 and the resulting complexity
    // estimate should be ~0.133 (1.0 / 7.5).
    let checkerboard = fce
        .estimate_for_delta_frame(&checkerboard_frame)
        .expect("examinable");
    assert!((checkerboard - 0.133).abs() < 0.01, "{checkerboard}");

    // Now, introduce a series of frames with "random snow" in them. Expect this
    // results in high complexity estimates.
    for i in 0..3u32 {
        let mut rand_seed: u32 = 0xdead_beef_u32.wrapping_add(i);
        let random_frame_data: Vec<u8> = (0..area)
            .map(|_| {
                rand_seed =
                    rand_seed.wrapping_mul(1_103_515_245).wrapping_add(12345) % (1u32 << 31);
                (rand_seed & 0xff) as u8
            })
            .collect();
        let random_frame = create_frame(&random_frame_data, frame_size);
        // Random noise should push the entropy near ~6.64, giving a normalized
        // complexity of around 0.88.
        let estimate = fce
            .estimate_for_delta_frame(&random_frame)
            .expect("examinable");
        assert!(estimate > 0.85, "{estimate}");
    }
}
