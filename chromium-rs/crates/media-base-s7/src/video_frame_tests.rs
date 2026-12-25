// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the tests in `media/base/video_frame_unittest.cc` that do not need
//! shared memory, shared images, DMA buffers, Skia, or a pixel hash.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::limits;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s3::color_plane_layout::ColorPlaneLayout;
use media_base_s3::video_frame_layout::VideoFrameLayout;
use media_base_s4::video_types::{self, VideoPixelFormat};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use crate::video_frame::{Plane, StorageType, VideoFrame};

/// `CreateTestY16Frame`: fills the visible area with a gradient, the upper byte
/// counting up and the lower byte counting down.
fn create_test_y16_frame(coded_size: &Size, visible_rect: &Rect, memory: &mut [u8]) {
    const BYTES_PER_PIXEL: usize = 2;
    let offset_x = visible_rect.x() as usize;
    let offset_y = visible_rect.y() as usize;
    let stride = coded_size.width() as usize;
    let mut position = offset_y * stride * BYTES_PER_PIXEL;
    let extra_size = stride - visible_rect.width() as usize - offset_x;
    for j in 0..visible_rect.height() {
        position += offset_x * BYTES_PER_PIXEL;
        for i in 0..visible_rect.width() {
            let value = i + j * visible_rect.width();
            let pixel = ((((value & 0xFF) << 8) | (!value & 0xFF)) as u16).to_ne_bytes();
            memory[position] = pixel[0];
            memory[position + 1] = pixel[1];
            position += BYTES_PER_PIXEL;
        }
        position += extra_size * BYTES_PER_PIXEL;
    }
}

fn flag_setter(flag: &Arc<AtomicBool>) -> Box<dyn FnOnce() + Send> {
    let flag = Arc::clone(flag);
    Box::new(move || flag.store(true, Ordering::SeqCst))
}

#[test]
fn create_frame() {
    let size = Size::new(64, 48);
    let timestamp = TimeDelta::from_micros(1337);
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::Yv12,
        &size,
        &Rect::from_size(size),
        &size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.format(), VideoPixelFormat::Yv12);

    // Test single planar frame.
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::Argb,
        &size,
        &Rect::from_size(size),
        &size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.format(), VideoPixelFormat::Argb);
    assert!(frame.stride(Plane::ARGB) >= frame.coded_size().width() as usize);

    // Test double planar frame.
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::Nv12,
        &size,
        &Rect::from_size(size),
        &size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.format(), VideoPixelFormat::Nv12);

    // Test an empty frame.
    let frame = VideoFrame::create_eos_frame().expect("frame");
    assert!(frame.metadata().end_of_stream);

    // Test an video hole frame.
    let token = chromium_base::token::UnguessableToken::create(&chromium_base::token::SystemRandom);
    assert!(VideoFrame::create_video_hole_frame(&token, &size, timestamp).is_some());
}

#[test]
fn create_zero_initialized_frame() {
    let size = Size::new(2, 2);
    let frame = VideoFrame::create_zero_initialized_frame(
        VideoPixelFormat::Yv12,
        &size,
        &Rect::from_size(size),
        &size,
        TimeDelta::from_micros(1337),
    )
    .expect("frame");
    assert!(frame.has_direct_cpu_access());
    for plane in 0..VideoFrame::num_planes(frame.format()) {
        assert_eq!(frame.data(plane).expect("data")[0], 0);
    }
}

#[test]
fn create_black_frame() {
    let frame = VideoFrame::create_black_frame(&Size::new(2, 2)).expect("frame");
    assert!(frame.has_direct_cpu_access());
    assert_eq!(frame.timestamp().in_micros(), 0);
    assert!(!frame.metadata().end_of_stream);
    assert_eq!(frame.format(), VideoPixelFormat::I420);
    assert_eq!(frame.coded_size().width(), 2);
    assert_eq!(frame.coded_size().height(), 2);

    let expected_y_row = [0u8, 0];
    let expected_uv_row = [128u8];
    let y_plane = frame.data_span(Plane::Y);
    let y_stride = frame.stride(Plane::Y);
    for y in 0..frame.coded_size().height() as usize {
        let row = &y_plane[y * y_stride..];
        assert_eq!(&row[..expected_y_row.len()], &expected_y_row);
    }
    let u_plane = frame.data_span(Plane::U);
    let v_plane = frame.data_span(Plane::V);
    for y in 0..(frame.coded_size().height() / 2) as usize {
        let u_row = &u_plane[y * frame.stride(Plane::U)..];
        let v_row = &v_plane[y * frame.stride(Plane::V)..];
        assert_eq!(&u_row[..expected_uv_row.len()], &expected_uv_row);
        assert_eq!(&v_row[..expected_uv_row.len()], &expected_uv_row);
    }
}

#[test]
fn destruct_chain_of_wrapped_video_frames() {
    const WIDTH: i32 = 4;
    const HEIGHT: i32 = 4;
    const FRAMES_IN_CHAIN: usize = 50000;
    let mut frame = VideoFrame::create_black_frame(&Size::new(WIDTH, HEIGHT)).expect("frame");
    let base_done = Arc::new(AtomicBool::new(false));
    frame.add_destruction_observer(flag_setter(&base_done));

    let wrapped_done: Vec<Arc<AtomicBool>> = (0..FRAMES_IN_CHAIN)
        .map(|_| Arc::new(AtomicBool::new(false)))
        .collect();
    let mut frames: Vec<Rc<VideoFrame>> = Vec::new();
    for done in wrapped_done.iter().take(FRAMES_IN_CHAIN) {
        let format = frame.format();
        let visible = *frame.visible_rect();
        let natural = *frame.natural_size();
        frames.push(Rc::clone(&frame));
        frame = VideoFrame::wrap_video_frame(frame, format, &visible, &natural).expect("wrap");
        frame.add_destruction_observer(flag_setter(done));
    }
    frames.clear();
    assert!(!base_done.load(Ordering::SeqCst));
    assert!(!wrapped_done.iter().all(|f| f.load(Ordering::SeqCst)));

    drop(frame);
    assert!(base_done.load(Ordering::SeqCst));
    assert!(wrapped_done.iter().all(|f| f.load(Ordering::SeqCst)));
}

#[test]
fn wrap_video_frame_visible_rect_and_natural_size() {
    const WIDTH: i32 = 4;
    const HEIGHT: i32 = 4;
    let frame_duration = TimeDelta::from_micros(42);
    let base_done = Arc::new(AtomicBool::new(false));
    let wrapped_done = Arc::new(AtomicBool::new(false));

    let frame: Rc<VideoFrame>;
    let frame2: Rc<VideoFrame>;
    {
        let mut base_frame =
            VideoFrame::create_black_frame(&Size::new(WIDTH, HEIGHT)).expect("frame");
        let visible_rect = Rect::from_xywh(0, 0, 2, 2);
        let natural_size = Size::new(visible_rect.width(), visible_rect.height());
        Rc::get_mut(&mut base_frame)
            .expect("unique")
            .metadata_mut()
            .frame_duration = Some(frame_duration);
        let wrapped = VideoFrame::wrap_video_frame(
            Rc::clone(&base_frame),
            base_frame.format(),
            &visible_rect,
            &natural_size,
        )
        .expect("wrap");
        base_frame.add_destruction_observer(flag_setter(&base_done));
        assert_eq!(base_frame.coded_size(), wrapped.coded_size());
        assert!(std::ptr::eq(
            base_frame.data(Plane::Y).expect("data").as_ptr(),
            wrapped.data(Plane::Y).expect("data").as_ptr()
        ));
        assert_ne!(base_frame.visible_rect(), wrapped.visible_rect());
        assert_eq!(&visible_rect, wrapped.visible_rect());
        assert_ne!(base_frame.natural_size(), wrapped.natural_size());
        assert_eq!(&natural_size, wrapped.natural_size());
        // The metadata was copied to the wrapping frame.
        assert_eq!(wrapped.metadata().frame_duration, Some(frame_duration));
        // NOTE: the C++ test also clears the base frame's metadata here to check
        // the copy is deep. That needs `&mut` access to a frame that is shared,
        // which this port does not give. See the crate documentation.
        wrapped.add_destruction_observer(flag_setter(&wrapped_done));

        let visible_rect2 = Rect::from_xywh(0, 0, 1, 1);
        let natural_size2 = Size::new(visible_rect2.width(), visible_rect2.height());
        let wrapped2 = VideoFrame::wrap_video_frame(
            Rc::clone(&wrapped),
            wrapped.format(),
            &visible_rect2,
            &natural_size2,
        )
        .expect("wrap");
        assert_eq!(base_frame.coded_size(), wrapped2.coded_size());
        assert_eq!(&visible_rect2, wrapped2.visible_rect());
        assert_eq!(&natural_size2, wrapped2.natural_size());
        frame = wrapped;
        frame2 = wrapped2;
    }

    {
        let base_frame = VideoFrame::create_black_frame(&Size::new(WIDTH, HEIGHT)).expect("frame");
        // A visible rect that is not inside the visible rect of the base frame,
        // but inside its coded size, is accepted.
        let larger_visible_rect = Rect::from_xywh(0, 0, 3, 3);
        let larger_size = Size::new(3, 3);
        let frame3 = VideoFrame::wrap_video_frame(
            Rc::clone(&base_frame),
            base_frame.format(),
            &larger_visible_rect,
            &larger_size,
        )
        .expect("frame3");
        assert_eq!(base_frame.coded_size(), frame3.coded_size());
        assert_ne!(base_frame.visible_rect(), frame3.visible_rect());
        assert_eq!(&larger_visible_rect, frame3.visible_rect());
        assert_eq!(&larger_size, frame3.natural_size());

        // A visible rect larger than the coded area is rejected.
        let too_large = Rect::from_xywh(0, 0, 5, 5);
        assert!(VideoFrame::wrap_video_frame(
            Rc::clone(&base_frame),
            base_frame.format(),
            &too_large,
            &Size::new(5, 5)
        )
        .is_none());
        // A visible rect that is not inside the coded area is rejected.
        let not_contained = Rect::from_xywh(3, 3, 2, 2);
        assert!(VideoFrame::wrap_video_frame(
            Rc::clone(&base_frame),
            base_frame.format(),
            &not_contained,
            &Size::new(2, 2)
        )
        .is_none());
    }

    // At this point the base frame is held by `frame` and `frame2`.
    assert!(!base_done.load(Ordering::SeqCst));
    assert!(!wrapped_done.load(Ordering::SeqCst));

    // `frame2` still holds `frame`, which holds the base frame.
    drop(frame);
    assert!(!base_done.load(Ordering::SeqCst));
    assert!(!wrapped_done.load(Ordering::SeqCst));

    // Now all references to the base frame are released.
    drop(frame2);
    assert!(base_done.load(Ordering::SeqCst));
    assert!(wrapped_done.load(Ordering::SeqCst));
}

#[test]
fn wrap_external_data() {
    let mut memory = vec![0u8; 2 * 256 * 256];
    let coded_size = Size::new(256, 256);
    let visible_rect = Rect::from_size(coded_size);
    create_test_y16_frame(&coded_size, &visible_rect, &mut memory);
    let timestamp = TimeDelta::from_millis(1);
    let frame = VideoFrame::wrap_external_data(
        VideoPixelFormat::Y16,
        &coded_size,
        &visible_rect,
        &Size::new(visible_rect.width(), visible_rect.height()),
        &memory,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.coded_size(), &coded_size);
    assert_eq!(frame.visible_rect(), &visible_rect);
    assert_eq!(frame.timestamp(), timestamp);
    assert_eq!(frame.data(Plane::Y).expect("data")[0], 0xff);
}

#[test]
fn is_valid_config_odd_coded_size() {
    // Odd sizes are valid for all formats.
    let odd_size = Size::new(677, 288);
    assert!(VideoFrame::is_valid_config(
        VideoPixelFormat::I420,
        StorageType::OwnedMemory,
        &odd_size,
        &Rect::from_size(odd_size),
        &odd_size
    ));
    assert!(VideoFrame::is_valid_config(
        VideoPixelFormat::I444,
        StorageType::OwnedMemory,
        &odd_size,
        &Rect::from_size(odd_size),
        &odd_size
    ));
}

#[test]
fn create_frame_odd_width() {
    let odd_size = Size::new(677, 288);
    let timestamp = TimeDelta::ZERO;
    // I420 aligns the UV plane to every 2 Y pixels, so 677 becomes 678.
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I420,
        &odd_size,
        &Rect::from_size(odd_size),
        &odd_size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.coded_size().width(), 678);

    // Without subsampling the odd width stays.
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I444,
        &odd_size,
        &Rect::from_size(odd_size),
        &odd_size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.coded_size().width(), 677);
}

#[test]
fn rows_columns_and_row_bytes() {
    let coded_size = Size::new(16, 14);
    let visible_rect = Rect::from_xywh(4, 4, 8, 8);
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I420A,
        &coded_size,
        &visible_rect,
        &Size::new(visible_rect.width(), visible_rect.height()),
        TimeDelta::ZERO,
    )
    .expect("frame");

    assert_eq!(frame.row_bytes(Plane::Y), coded_size.width());
    assert_eq!(frame.row_bytes(Plane::U), coded_size.width() / 2);
    assert_eq!(frame.row_bytes(Plane::V), coded_size.width() / 2);
    assert_eq!(frame.row_bytes(Plane::A), coded_size.width());
    assert_eq!(frame.rows(Plane::Y), coded_size.height());
    assert_eq!(frame.rows(Plane::U), coded_size.height() / 2);
    assert_eq!(frame.rows(Plane::V), coded_size.height() / 2);
    assert_eq!(frame.rows(Plane::A), coded_size.height());
    assert_eq!(frame.columns(Plane::Y), coded_size.width());
    assert_eq!(frame.columns(Plane::U), coded_size.width() / 2);
    assert_eq!(frame.columns(Plane::V), coded_size.width() / 2);
    assert_eq!(frame.columns(Plane::A), coded_size.width());

    assert_eq!(frame.get_visible_row_bytes(Plane::Y), visible_rect.width());
    assert_eq!(
        frame.get_visible_row_bytes(Plane::U),
        visible_rect.width() / 2
    );
    assert_eq!(
        frame.get_visible_row_bytes(Plane::V),
        visible_rect.width() / 2
    );
    assert_eq!(frame.get_visible_row_bytes(Plane::A), visible_rect.width());
    assert_eq!(frame.get_visible_rows(Plane::Y), visible_rect.height());
    assert_eq!(frame.get_visible_rows(Plane::U), visible_rect.height() / 2);
    assert_eq!(frame.get_visible_rows(Plane::V), visible_rect.height() / 2);
    assert_eq!(frame.get_visible_rows(Plane::A), visible_rect.height());
    assert_eq!(frame.get_visible_columns(Plane::Y), visible_rect.width());
    assert_eq!(
        frame.get_visible_columns(Plane::U),
        visible_rect.width() / 2
    );
    assert_eq!(
        frame.get_visible_columns(Plane::V),
        visible_rect.width() / 2
    );
    assert_eq!(frame.get_visible_columns(Plane::A), visible_rect.width());
}

#[test]
fn create_frame_odd_size() {
    let odd_size = Size::new(677, 287);
    let timestamp = TimeDelta::ZERO;
    // I420A frames align the Y and A planes upward to an even size.
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I420A,
        &odd_size,
        &Rect::from_size(odd_size),
        &odd_size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.coded_size(), &Size::new(678, 288));
    for plane in 0..4 {
        if plane == Plane::Y || plane == Plane::A {
            assert!(frame.get_visible_row_bytes(plane) < frame.row_bytes(plane));
            assert!(frame.get_visible_rows(plane) < frame.rows(plane));
            assert!(frame.get_visible_columns(plane) < frame.columns(plane));
        } else {
            assert_eq!(frame.get_visible_row_bytes(plane), frame.row_bytes(plane));
            assert_eq!(frame.get_visible_rows(plane), frame.rows(plane));
            assert_eq!(frame.get_visible_columns(plane), frame.columns(plane));
        }
    }

    // I444A frames have no subsampling, so no adjustment is needed.
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I444A,
        &odd_size,
        &Rect::from_size(odd_size),
        &odd_size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.coded_size(), &odd_size);
    for plane in 0..4 {
        assert_eq!(frame.get_visible_row_bytes(plane), frame.row_bytes(plane));
        assert_eq!(frame.get_visible_rows(plane), frame.rows(plane));
        assert_eq!(frame.get_visible_columns(plane), frame.columns(plane));
    }
}

/// The allocation sizes of `AllocationSize_OddSize`, for a 3x5 frame.
fn expected_odd_size_allocation(format: VideoPixelFormat) -> Option<usize> {
    use VideoPixelFormat as F;
    Some(match format {
        F::Yuv444P10 | F::Yuv444P12 | F::P410Le => 90,
        F::Yuv422AP10 => 100,
        F::Rgbaf16 | F::Yuv444AP10 => 120,
        F::Yuv420AP10 => 84,
        F::Yuv422P10 | F::Yuv422P12 | F::P210Le => 70,
        F::I444 | F::Nv24 | F::Rgb24 => 45,
        F::Yuv420P10 | F::Yuv420P12 | F::P010Le => 54,
        F::Y16 | F::Uyvy | F::Yuy2 => 30,
        F::Nv16 | F::I422 => 35,
        F::Yv12 | F::I420 | F::Nv12 | F::Nv21 => 27,
        F::I444A
        | F::Argb
        | F::Bgra
        | F::Xrgb
        | F::Abgr
        | F::Xbgr
        | F::Xr30
        | F::Xb30
        | F::Y410
        | F::Y210 => 60,
        F::Nv12A | F::I420A => 42,
        F::I422A => 50,
        F::Mjpeg | F::Unknown => return None,
    })
}

#[test]
fn allocation_size_odd_size() {
    let size = Size::new(3, 5);
    for i in 1..=video_types::VIDEO_PIXEL_FORMAT_MAX.as_i32() {
        // Values without a format (the deprecated ones) are skipped, as the C++
        // switch does.
        let Some(format) = VideoPixelFormat::from_i32(i) else {
            continue;
        };
        if let Some(expected) = expected_odd_size_allocation(format) {
            assert_eq!(VideoFrame::allocation_size(format, &size), expected);
        }
    }
}

#[test]
fn no_frame_size_exceeds_uint32() {
    // The square root of the largest canvas, as in the C++ test.
    let max_dimension = (limits::MAX_CANVAS as f64).sqrt() as i32;
    let max_size = Size::new(max_dimension, max_dimension);
    for i in 1..=video_types::VIDEO_PIXEL_FORMAT_MAX.as_i32() {
        // Deprecated pixel formats.
        if [13, 15, 16, 18, 20, 25].contains(&i) {
            continue;
        }
        let format = VideoPixelFormat::from_i32(i).expect("valid format");
        assert!(VideoFrame::is_valid_config(
            format,
            StorageType::UnownedMemory,
            &max_size,
            &Rect::from_size(max_size),
            &max_size
        ));
        let allocation_size = VideoFrame::allocation_size(format, &max_size);
        assert!(u32::try_from(allocation_size).is_ok());
    }
}

#[test]
fn wrap_external_data_with_invalid_layout() {
    let coded_size = Size::new(320, 180);
    let strides = [384usize, 192, 192];
    let offsets = [0usize, 200, 300];
    let sizes = [200usize, 100, 100];
    let mut planes: Vec<ColorPlaneLayout> = (0..strides.len())
        .map(|i| ColorPlaneLayout::new(strides[i], offsets[i], sizes[i]))
        .collect();
    let layout = VideoFrameLayout::from_parts(
        VideoPixelFormat::I420,
        coded_size,
        planes.clone(),
        false,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    );

    // A single plane is larger than the data.
    let small_data = vec![0u8; 1];
    assert!(VideoFrame::wrap_external_data_with_layout(
        &layout,
        &Rect::from_size(coded_size),
        &coded_size,
        &small_data,
        TimeDelta::ZERO
    )
    .is_none());

    // The sum of the planes is larger than the data.
    let medium_data = vec![0u8; sizes[0] + sizes[1]];
    assert!(VideoFrame::wrap_external_data_with_layout(
        &layout,
        &Rect::from_size(coded_size),
        &coded_size,
        &medium_data,
        TimeDelta::ZERO
    )
    .is_none());

    // The offset of a plane is past the size of the plane.
    planes[0] = ColorPlaneLayout::new(strides[0], 201, sizes[0]);
    let layout = VideoFrameLayout::from_parts(
        VideoPixelFormat::I420,
        coded_size,
        planes,
        false,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    );
    let other_data = vec![0u8; sizes[0]];
    assert!(VideoFrame::wrap_external_data_with_layout(
        &layout,
        &Rect::from_size(coded_size),
        &coded_size,
        &other_data,
        TimeDelta::ZERO
    )
    .is_none());
}

#[test]
fn access_plane_data_spans() {
    for format in [
        VideoPixelFormat::Xrgb,
        VideoPixelFormat::I420,
        VideoPixelFormat::Nv12,
        VideoPixelFormat::P010Le,
    ] {
        let coded_size = Size::new(100, 100);
        let visible_rect = Rect::from_xywh(10, 10, 60, 20);
        let visible_size = Size::new(visible_rect.width(), visible_rect.height());
        let pixels: Vec<u8> = (0..coded_size.get_area().unwrap_or(0) as usize * 4)
            .map(|i| (i % 251) as u8)
            .collect();
        let mut frame = VideoFrame::wrap_external_data(
            format,
            &coded_size,
            &visible_rect,
            &visible_size,
            &pixels,
            TimeDelta::ZERO,
        )
        .expect("frame");
        // The frame copies each plane from its offset in `pixels`, so the
        // visible data of each plane starts at the offset that the C++ test
        // computes in `pixels`.
        let mut plane_offset = 0usize;
        for plane in 0..VideoFrame::num_planes(format) {
            let sample_size = VideoFrame::sample_size(format, plane);
            let bytes_per_pixel = VideoFrame::bytes_per_element(format, plane) as usize;
            let start = plane_offset
                + visible_rect.y() as usize / sample_size.height() as usize * frame.stride(plane)
                + visible_rect.x() as usize / sample_size.width() as usize * bytes_per_pixel;
            let plane_span = frame.get_visible_plane_data(plane).to_vec();
            assert_eq!(plane_span, &pixels[start..start + plane_span.len()]);
            let plane_area = VideoFrame::plane_size(format, plane, &visible_size).area64() as usize;
            assert!(plane_span.len() >= plane_area);
            let writable = Rc::get_mut(&mut frame)
                .expect("unique")
                .get_writable_visible_plane_data(plane)
                .to_vec();
            assert_eq!(writable, plane_span);
            plane_offset += VideoFrame::plane_size(format, plane, &coded_size).area64() as usize;
        }
    }
}

#[test]
fn wrapped_plane_data_access() {
    let format = VideoPixelFormat::I420;
    let coded_size = Size::new(100, 100);
    let visible_rect = Rect::from_xywh(10, 10, 60, 20);
    let data_size = coded_size.get_area().unwrap_or(0) as usize;
    let y_pixels: Vec<u8> = (0..data_size).map(|i| (i % 251) as u8).collect();
    let u_pixels = vec![0u8; data_size];
    let v_pixels: Vec<u8> = Vec::new();
    let frame = VideoFrame::wrap_external_yuv_data(
        format,
        &coded_size,
        &visible_rect,
        &Size::new(visible_rect.width(), visible_rect.height()),
        100,
        100,
        100,
        &y_pixels,
        &u_pixels[..0],
        &v_pixels,
        TimeDelta::ZERO,
    )
    .expect("frame");
    assert_eq!(frame.data(Plane::Y).expect("data"), &y_pixels[..]);
    assert_eq!(frame.data_span(Plane::Y), &y_pixels[..]);
    assert!(frame.data(Plane::U).is_none());
    assert!(frame.data_span(Plane::U).is_empty());
    assert!(frame.data(Plane::V).is_none());
    assert!(frame.data_span(Plane::V).is_empty());
}

#[test]
fn wrap_tracking_token() {
    let coded_size = Size::new(320, 240);
    let visible_rect = Rect::from_xywh(10, 10, 300, 220);
    let natural_size = Size::new(640, 480);
    let timestamp = TimeDelta::from_micros(1_000_000);
    let tracking_token =
        chromium_base::token::UnguessableToken::create(&chromium_base::token::SystemRandom);
    let frame = VideoFrame::wrap_tracking_token(
        VideoPixelFormat::Nv12,
        &tracking_token,
        &coded_size,
        &visible_rect,
        &natural_size,
        timestamp,
    )
    .expect("frame");
    assert_eq!(frame.format(), VideoPixelFormat::Nv12);
    assert_eq!(frame.coded_size(), &coded_size);
    assert_eq!(frame.visible_rect(), &visible_rect);
    assert_eq!(frame.natural_size(), &natural_size);
    assert_eq!(frame.timestamp(), timestamp);
    assert_eq!(frame.metadata().tracking_token, Some(tracking_token));

    // A visible rect outside the coded size is rejected.
    let invalid_visible_rect = Rect::from_xywh(0, 0, 400, 400);
    assert!(VideoFrame::wrap_tracking_token(
        VideoPixelFormat::Nv12,
        &tracking_token,
        &coded_size,
        &invalid_visible_rect,
        &natural_size,
        timestamp
    )
    .is_none());
}

#[test]
fn create_eos_frame_has_no_timestamp() {
    // CreateEOSFrame passes kNoTimestamp, which is TimeDelta::Min(), not zero.
    let frame = VideoFrame::create_eos_frame().expect("frame");
    assert!(frame.metadata().end_of_stream);
    assert_eq!(frame.timestamp(), NO_TIMESTAMP);
    assert_ne!(frame.timestamp(), TimeDelta::default());
}

#[test]
fn wrap_video_frame_rejects_shmem_frames() {
    // Shared memory is not ported, so a STORAGE_SHMEM frame is not wrapped.
    let size = Size::new(16, 16);
    let base = VideoFrame::create_frame(
        VideoPixelFormat::I420,
        &size,
        &Rect::from_size(size),
        &size,
        TimeDelta::default(),
    )
    .expect("frame");
    let shmem = VideoFrame::new(
        base.layout().clone(),
        StorageType::Shmem,
        Rect::from_size(size),
        size,
        TimeDelta::default(),
    );
    let wrapped = VideoFrame::wrap_video_frame(
        Rc::new(shmem),
        VideoPixelFormat::I420,
        &Rect::from_size(size),
        &size,
    );
    assert!(wrapped.is_none());
}

#[test]
fn wrap_external_data_with_layout_mjpeg_single_plane() {
    // The ChromeOS branch: an MJPEG frame has one plane, which must end inside
    // the data.
    let coded_size = Size::new(16, 2);
    let visible_rect = Rect::from_size(coded_size);
    let layout = VideoFrameLayout::from_parts(
        VideoPixelFormat::Mjpeg,
        coded_size,
        vec![ColorPlaneLayout::new(0, 4, 10)],
        false,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    );
    let data = vec![7u8; 14];
    let frame = VideoFrame::wrap_external_data_with_layout(
        &layout,
        &visible_rect,
        &coded_size,
        &data,
        TimeDelta::default(),
    );
    assert!(frame.is_some());
    assert!(VideoFrame::wrap_external_data_with_layout(
        &layout,
        &visible_rect,
        &coded_size,
        &data[..13],
        TimeDelta::default(),
    )
    .is_none());
}
