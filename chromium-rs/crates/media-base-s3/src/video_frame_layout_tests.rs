// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_frame_layout_unittest.cc`.
//!
//! The C++ tests call `VideoFrame::NumPlanes`, `PlaneSizeInSamples`, `Rows` and
//! `RowBytes`. Here [`FrameGeometry`] gives those for I420 and NV12, the formats
//! the tests use. Its sample sizes and byte sizes are those of `video_frame.cc`.
//! The move test checks the moved-to layout only. The moved-from object of the
//! C++ test is consumed in Rust, so its state cannot be checked.

use super::*;

/// The `VideoFrame` helpers of `video_frame.cc` for I420 and NV12.
struct FrameGeometry;

impl FrameGeometry {
    /// `VideoFrame::SampleSize`.
    fn sample_size(format: VideoPixelFormat, plane: usize) -> (i32, i32) {
        match (format, plane) {
            (VideoPixelFormat::I420 | VideoPixelFormat::Nv12, 0) => (1, 1),
            (VideoPixelFormat::I420, _) | (VideoPixelFormat::Nv12, 1) => (2, 2),
            _ => panic!("FrameGeometry has no plane {plane} of {format}"),
        }
    }

    /// `VideoFrame::BytesPerElement`.
    fn bytes_per_element(format: VideoPixelFormat, plane: usize) -> i32 {
        match (format, plane) {
            (VideoPixelFormat::Nv12, 1) => 2,
            _ => 1,
        }
    }
}

/// `AlignUp(value, sample) / sample`, for positive values.
fn samples_in(value: i32, sample: i32) -> i32 {
    (value + sample - 1) / sample
}

impl VideoFrameGeometry for FrameGeometry {
    fn plane_size_in_samples(format: VideoPixelFormat, plane: usize, coded_size: &Size) -> Size {
        let (sample_w, sample_h) = Self::sample_size(format, plane);
        Size::new(
            samples_in(coded_size.width(), sample_w),
            samples_in(coded_size.height(), sample_h),
        )
    }

    fn rows(plane: usize, format: VideoPixelFormat, height: i32) -> usize {
        let (_, sample_h) = Self::sample_size(format, plane);
        samples_in(height, sample_h) as usize
    }

    fn row_bytes(plane: usize, format: VideoPixelFormat, width: i32) -> usize {
        let (sample_w, _) = Self::sample_size(format, plane);
        (Self::bytes_per_element(format, plane) * samples_in(width, sample_w)) as usize
    }
}

/// `CreatePlanes` of the C++ test.
fn create_planes(strides: &[usize], offsets: &[usize], sizes: &[usize]) -> Vec<ColorPlaneLayout> {
    assert_eq!(strides.len(), offsets.len());
    strides
        .iter()
        .zip(offsets)
        .zip(sizes)
        .map(|((&stride, &offset), &size)| ColorPlaneLayout::new(stride, offset, size))
        .collect()
}

/// `ModifierToHexString` of the C++ test.
fn modifier_to_hex_string(modifier: u64) -> String {
    format!("0x{modifier:x}")
}

fn layout_create(format: VideoPixelFormat, coded_size: &Size) -> VideoFrameLayout {
    VideoFrameLayout::create::<FrameGeometry>(format, coded_size).expect("layout")
}

fn layout_with_strides(
    format: VideoPixelFormat,
    coded_size: &Size,
    strides: Vec<usize>,
) -> VideoFrameLayout {
    VideoFrameLayout::create_with_strides::<FrameGeometry>(
        format,
        coded_size,
        strides,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    )
    .expect("layout")
}

fn layout_with_planes(
    format: VideoPixelFormat,
    coded_size: &Size,
    planes: Vec<ColorPlaneLayout>,
) -> VideoFrameLayout {
    VideoFrameLayout::create_with_planes(
        format,
        coded_size,
        planes,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    )
    .expect("layout")
}

fn layout_multi_planar(
    format: VideoPixelFormat,
    coded_size: &Size,
    planes: Vec<ColorPlaneLayout>,
) -> VideoFrameLayout {
    VideoFrameLayout::create_multi_planar(
        format,
        coded_size,
        planes,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    )
    .expect("layout")
}

#[test]
fn create_i420() {
    let coded_size = Size::new(320, 180);
    let layout = layout_create(VideoPixelFormat::I420, &coded_size);

    let num_of_planes = num_planes_for_format(VideoPixelFormat::I420);
    assert_eq!(layout.format(), VideoPixelFormat::I420);
    assert_eq!(*layout.coded_size(), coded_size);
    assert_eq!(layout.num_planes(), num_of_planes);
    assert!(!layout.is_multi_planar());
    for i in 0..num_of_planes {
        assert_eq!(layout.planes()[i].stride, 0);
        assert_eq!(layout.planes()[i].offset, 0);
        assert_eq!(layout.planes()[i].size, 0);
    }
}

#[test]
fn create_nv12() {
    let coded_size = Size::new(320, 180);
    let layout = layout_create(VideoPixelFormat::Nv12, &coded_size);

    let num_of_planes = num_planes_for_format(VideoPixelFormat::Nv12);
    assert_eq!(layout.format(), VideoPixelFormat::Nv12);
    assert_eq!(*layout.coded_size(), coded_size);
    assert_eq!(layout.num_planes(), num_of_planes);
    assert!(!layout.is_multi_planar());
    for i in 0..num_of_planes {
        assert_eq!(layout.planes()[i].stride, 0);
        assert_eq!(layout.planes()[i].offset, 0);
        assert_eq!(layout.planes()[i].size, 0);
    }
}

#[test]
fn create_with_strides() {
    let coded_size = Size::new(320, 180);
    let strides = vec![384, 192, 192];
    let layout = layout_with_strides(VideoPixelFormat::I420, &coded_size, strides.clone());

    assert_eq!(layout.format(), VideoPixelFormat::I420);
    assert_eq!(*layout.coded_size(), coded_size);
    assert_eq!(layout.num_planes(), 3);
    assert!(!layout.is_multi_planar());
    let mut expected_offset = 0;
    for (i, &stride) in strides.iter().enumerate() {
        assert_eq!(layout.planes()[i].stride, stride);
        assert_eq!(layout.planes()[i].offset, expected_offset);
        let size = stride
            * if i > 0 {
                (coded_size.height() / 2) as usize
            } else {
                coded_size.height() as usize
            };
        assert_eq!(layout.planes()[i].size, size);
        expected_offset += size;
    }
}

#[test]
fn create_with_planes_test() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192, 192];
    let offsets = [0, 0, 200];
    let sizes = [200, 100, 100];
    let layout = layout_with_planes(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
    );

    assert_eq!(layout.format(), VideoPixelFormat::I420);
    assert_eq!(*layout.coded_size(), coded_size);
    assert_eq!(layout.num_planes(), 3);
    assert!(!layout.is_multi_planar());
    for i in 0..3 {
        assert_eq!(layout.planes()[i].stride, strides[i]);
        assert_eq!(layout.planes()[i].offset, offsets[i]);
        assert_eq!(layout.planes()[i].size, sizes[i]);
    }
}

#[test]
fn create_multi_planar_test() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192, 192];
    let offsets = [0, 100, 200];
    let sizes = [90, 40, 40];
    let layout = layout_multi_planar(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
    );

    assert_eq!(layout.format(), VideoPixelFormat::I420);
    assert_eq!(*layout.coded_size(), coded_size);
    assert_eq!(layout.num_planes(), 3);
    assert!(layout.is_multi_planar());
    for i in 0..3 {
        assert_eq!(layout.planes()[i].stride, strides[i]);
        assert_eq!(layout.planes()[i].offset, offsets[i]);
        assert_eq!(layout.planes()[i].size, sizes[i]);
    }
}

#[test]
fn copy_constructor() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192, 192];
    let offsets = [0, 0, 200];
    let sizes = [200, 100, 100];
    let layout = layout_multi_planar(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
    );

    let layout_clone = layout.clone();
    assert_eq!(layout_clone.format(), VideoPixelFormat::I420);
    assert_eq!(*layout_clone.coded_size(), coded_size);
    assert_eq!(layout_clone.num_planes(), 3);
    assert!(layout_clone.is_multi_planar());
    for i in 0..3 {
        assert_eq!(layout_clone.planes()[i].stride, strides[i]);
        assert_eq!(layout_clone.planes()[i].offset, offsets[i]);
        assert_eq!(layout_clone.planes()[i].size, sizes[i]);
    }
}

#[test]
fn copy_assignment_operator() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192, 192];
    let offsets = [0, 100, 200];
    let sizes = [90, 45, 45];
    let layout = layout_multi_planar(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
    );

    let layout_clone = layout.clone();
    assert_eq!(layout_clone.format(), VideoPixelFormat::I420);
    assert_eq!(*layout_clone.coded_size(), coded_size);
    assert_eq!(layout_clone.num_planes(), 3);
    assert!(layout_clone.is_multi_planar());
    for i in 0..3 {
        assert_eq!(layout_clone.planes()[i].stride, strides[i]);
        assert_eq!(layout_clone.planes()[i].offset, offsets[i]);
        assert_eq!(layout_clone.planes()[i].size, sizes[i]);
    }
}

#[test]
fn move_constructor() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192, 192];
    let offsets = [0, 0, 100];
    let sizes = [90, 45, 45];
    let layout = layout_multi_planar(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
    );

    // The C++ test also checks the object that was moved from. Rust consumes
    // it here, so only the moved-to layout is checked.
    let layout_move = layout;
    assert_eq!(layout_move.format(), VideoPixelFormat::I420);
    assert_eq!(*layout_move.coded_size(), coded_size);
    assert_eq!(layout_move.num_planes(), 3);
    assert!(layout_move.is_multi_planar());
    for i in 0..3 {
        assert_eq!(layout_move.planes()[i].stride, strides[i]);
        assert_eq!(layout_move.planes()[i].offset, offsets[i]);
        assert_eq!(layout_move.planes()[i].size, sizes[i]);
    }
}

#[test]
fn to_string_with_planes() {
    let coded_size = Size::new(320, 180);
    let strides = vec![384, 192, 192];
    let layout = layout_with_strides(VideoPixelFormat::I420, &coded_size, strides);

    let no_modifier = modifier_to_hex_string(VideoFrameLayout::NO_MODIFIER);
    let alignment = layout.buffer_addr_align().to_string();
    assert_eq!(
        layout.to_string(),
        format!(
            "VideoFrameLayout(format: PIXEL_FORMAT_I420, coded_size: 320x180, \
             planes (stride, offset, size): [(384, 0, 69120), (192, 69120, 17280), \
             (192, 86400, 17280)], is_multi_planar: 0, buffer_addr_align: \
             {alignment}, modifier: {no_modifier})"
        )
    );
}

#[test]
fn to_string_multi_planar() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192];
    let offsets = [0, 100];
    let sizes = [100, 100];
    let layout = layout_multi_planar(
        VideoPixelFormat::Nv12,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
    );

    let no_modifier = modifier_to_hex_string(VideoFrameLayout::NO_MODIFIER);
    let alignment = layout.buffer_addr_align().to_string();
    assert_eq!(
        layout.to_string(),
        format!(
            "VideoFrameLayout(format: PIXEL_FORMAT_NV12, coded_size: 320x180, \
             planes (stride, offset, size): [(384, 0, 100), (192, 100, 100)], \
             is_multi_planar: 1, buffer_addr_align: {alignment}, \
             modifier: {no_modifier})"
        )
    );
}

#[test]
fn to_string() {
    let coded_size = Size::new(320, 180);
    let layout = layout_create(VideoPixelFormat::Nv12, &coded_size);

    let no_modifier = modifier_to_hex_string(VideoFrameLayout::NO_MODIFIER);
    let alignment = layout.buffer_addr_align().to_string();
    assert_eq!(
        layout.to_string(),
        format!(
            "VideoFrameLayout(format: PIXEL_FORMAT_NV12, coded_size: 320x180, \
             planes (stride, offset, size): [(0, 0, 0), (0, 0, 0)], \
             is_multi_planar: 0, buffer_addr_align: {alignment}, \
             modifier: {no_modifier})"
        )
    );
}

#[test]
fn equal_operator() {
    let coded_size = Size::new(320, 180);
    let strides = [384, 192, 192];
    let offsets = [0, 200, 300];
    let sizes = [200, 100, 100];
    let align = VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT;
    let modifier = 1;

    let layout = VideoFrameLayout::create_with_planes(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
        align,
        modifier,
    )
    .expect("layout");

    let same_layout = VideoFrameLayout::create_with_planes(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
        align,
        modifier,
    )
    .expect("layout");
    assert_eq!(layout, same_layout);

    let another_sizes = [190, 100, 100];
    let different_layout = VideoFrameLayout::create_with_planes(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &another_sizes),
        align,
        modifier,
    )
    .expect("layout");
    assert_ne!(layout, different_layout);

    let different_layout = VideoFrameLayout::create_multi_planar(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
        align,
        modifier,
    )
    .expect("layout");
    assert_ne!(layout, different_layout);

    let another_align = 0x1000;
    let different_layout = VideoFrameLayout::create_with_planes(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
        another_align,
        modifier,
    )
    .expect("layout");
    assert_ne!(layout, different_layout);

    let another_modifier = 2;
    let different_layout = VideoFrameLayout::create_with_planes(
        VideoPixelFormat::I420,
        &coded_size,
        create_planes(&strides, &offsets, &sizes),
        align,
        another_modifier,
    )
    .expect("layout");
    assert_ne!(layout, different_layout);
}

#[test]
fn fits_in_contiguous_buffer_of_size() {
    let coded_size = Size::new(320, 180);

    let strides = [384, 192, 192];
    let offsets = [0, 70000, 90000];
    let sizes = [70000, 20000, 20000];
    let mut planes = create_planes(&strides, &offsets, &sizes);

    let mut layout = layout_with_planes(VideoPixelFormat::I420, &coded_size, planes.clone());

    assert!(
        layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(sizes[0] + sizes[1] + sizes[2])
    );

    // Validate single plane size exceeds data size.
    assert!(!layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(1));

    // Validate sum of planes exceeds data size.
    assert!(!layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(sizes[0] + sizes[1]));

    // Validate offset exceeds plane size.
    planes[2].offset += 1;
    layout = layout_with_planes(VideoPixelFormat::I420, &coded_size, planes.clone());
    assert!(layout
        .fits_in_contiguous_buffer_of_size::<FrameGeometry>(sizes[0] + sizes[1] + sizes[2] + 1));
    assert!(!layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(sizes[0]));
    planes[2].offset -= 1;

    // Validate overflow.
    planes[0].offset = usize::MAX / 2 + 2;
    planes[0].size = usize::MAX / 2;
    planes[1].size = usize::MAX / 2;
    planes[2].size = usize::MAX / 2;
    layout = layout_with_planes(VideoPixelFormat::I420, &coded_size, planes);
    assert!(!layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(usize::MAX));

    // Validate exact footprint calculation (stride > row_bytes).
    {
        let exact_planes = vec![
            // row_bytes = 320, rows = 180
            ColorPlaneLayout::new(384, 0, 384 * 179 + 320),
            // row_bytes = 160, rows = 90
            ColorPlaneLayout::new(192, 69056, 192 * 89 + 160),
            // row_bytes = 160, rows = 90
            ColorPlaneLayout::new(192, 69056 + 17248, 192 * 89 + 160),
        ];
        let exact_layout =
            layout_with_planes(VideoPixelFormat::I420, &coded_size, exact_planes.clone());
        let exact_data_size = exact_planes[2].offset + exact_planes[2].size;
        assert!(exact_layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(exact_data_size));
        assert!(
            !exact_layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(exact_data_size - 1)
        );
    }

    // Validate out-of-order planes.
    {
        let ooo_planes = vec![
            ColorPlaneLayout::new(512, 5046272, 512 * 112),
            ColorPlaneLayout::new(512, 0, 512 * 56),
        ];
        let ooo_layout =
            layout_with_planes(VideoPixelFormat::Nv12, &Size::new(112, 112), ooo_planes);
        // Max end is 5046272 + 57344 = 5103616.
        // It should fit in a buffer of size 12582912.
        assert!(ooo_layout.fits_in_contiguous_buffer_of_size::<FrameGeometry>(12582912));
    }
}

#[test]
fn fits_in_contiguous_buffer_of_size_mjpeg() {
    // The C++ test is compiled for ChromeOS only. This test takes the ChromeOS
    // branch of the check directly.
    let coded_size = Size::new(320, 180);

    let planes = vec![ColorPlaneLayout::new(0, 1000, 50000)];
    let layout = layout_with_planes(VideoPixelFormat::Mjpeg, &coded_size, planes.clone());
    let fits =
        |size| layout.fits_in_contiguous_buffer_of_size_for_build::<FrameGeometry>(size, true);

    // Exactly fits.
    assert!(fits(51000));
    // Fits with extra.
    assert!(fits(52000));
    // Too small.
    assert!(!fits(50999));

    // Multi-planar MJPEG is invalid for contiguous buffer fit.
    let mut planes = planes;
    planes.push(ColorPlaneLayout::new(0, 0, 0));
    let layout = layout_with_planes(VideoPixelFormat::Mjpeg, &coded_size, planes);
    assert!(!layout.fits_in_contiguous_buffer_of_size_for_build::<FrameGeometry>(51000, true));
}
