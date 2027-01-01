// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cast/sender/performance_metrics_overlay.{h,cc}`.
//!
//! The copy of the frame is made with the Y, U and V planes of I420 frames and
//! the Y and UV planes of NV12 frames, as `libyuv::I420Copy` and
//! `libyuv::CopyPlane` do. The text is drawn with a 3 by 5 pixel font, scaled
//! by 4.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s3::video_frame_metadata::VideoFrameMetadata;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::{Plane, VideoFrame};
use ui_gfx_s2::geometry::rect::scale_to_rounded_rect_uniform;
use ui_gfx_s2::geometry::rect::Rect;

/// Physical pixels per one logical pixel.
const SCALE: i32 = 4;
/// Logical pixel width of one character.
const CHARACTER_WIDTH: i32 = 3;
/// Logical pixel height of one character.
const CHARACTER_HEIGHT: i32 = 5;
/// Logical pixels between each character.
const CHARACTER_SPACING: i32 = 1;
/// Logical pixels between each line of characters.
const LINE_SPACING: i32 = 2;
/// Physical pixels from the top of one line of text to the top of the next.
const LINE_HEIGHT: i32 = (CHARACTER_HEIGHT + LINE_SPACING) * SCALE;
/// The plane that is drawn on.
const PLANE: usize = 0;
/// Physical pixels from one character to the next.
const PIXELS_PER_CHAR: i32 = (CHARACTER_WIDTH + CHARACTER_SPACING) * SCALE;

/// A rectangle of logical pixels of a glyph, as (x, y, width, height).
type Cell = (i32, i32, i32, i32);

const EXCLAMATION: &[Cell] = &[(1, 0, 1, 3), (1, 4, 1, 1)];
const PERCENT: &[Cell] = &[
    (0, 0, 1, 1),
    (2, 1, 1, 1),
    (1, 2, 1, 1),
    (0, 3, 1, 1),
    (2, 4, 1, 1),
];
const PLUS: &[Cell] = &[(1, 1, 1, 1), (1, 3, 1, 1), (0, 2, 3, 1)];
const MINUS: &[Cell] = &[(0, 2, 3, 1)];
const PERIOD: &[Cell] = &[(1, 4, 1, 1)];
const ZERO: &[Cell] = &[(0, 0, 3, 1), (0, 1, 1, 3), (2, 1, 1, 3), (0, 4, 3, 1)];
const ONE: &[Cell] = &[(1, 0, 1, 5)];
const TWO: &[Cell] = &[
    (0, 0, 3, 1),
    (2, 1, 1, 1),
    (0, 2, 3, 1),
    (0, 3, 1, 1),
    (0, 4, 3, 1),
];
const THREE: &[Cell] = &[
    (0, 0, 3, 1),
    (2, 1, 1, 1),
    (0, 2, 3, 1),
    (2, 3, 1, 1),
    (0, 4, 3, 1),
];
const FOUR: &[Cell] = &[(0, 0, 1, 2), (2, 0, 1, 5), (0, 2, 2, 1)];
const FIVE: &[Cell] = &[
    (0, 0, 3, 1),
    (0, 1, 1, 1),
    (0, 2, 3, 1),
    (2, 3, 1, 1),
    (0, 4, 3, 1),
];
const SIX: &[Cell] = &[
    (1, 0, 2, 1),
    (0, 1, 1, 1),
    (0, 2, 3, 1),
    (0, 3, 1, 1),
    (2, 3, 1, 1),
    (0, 4, 3, 1),
];
const SEVEN: &[Cell] = &[(0, 0, 3, 1), (2, 1, 1, 2), (1, 3, 1, 2)];
const EIGHT: &[Cell] = &[
    (0, 0, 3, 1),
    (0, 1, 1, 1),
    (2, 1, 1, 1),
    (0, 2, 3, 1),
    (0, 3, 1, 1),
    (2, 3, 1, 1),
    (0, 4, 3, 1),
];
const NINE: &[Cell] = &[
    (0, 0, 3, 1),
    (0, 1, 1, 1),
    (2, 1, 1, 1),
    (0, 2, 3, 1),
    (2, 3, 1, 1),
    (0, 4, 2, 1),
];
const COLON: &[Cell] = &[(1, 1, 1, 1), (1, 3, 1, 1)];
const E: &[Cell] = &[
    (0, 0, 3, 1),
    (0, 1, 1, 1),
    (0, 2, 2, 1),
    (0, 3, 1, 1),
    (0, 4, 3, 1),
];
const X: &[Cell] = &[
    (0, 1, 1, 1),
    (2, 1, 1, 1),
    (1, 2, 1, 1),
    (0, 3, 1, 1),
    (2, 3, 1, 1),
];

/// `kCharacterRenderMap`: the glyph of a lowercase ASCII character.
fn glyph_for(character: u8) -> Option<&'static [Cell]> {
    match character {
        b'!' => Some(EXCLAMATION),
        b'%' => Some(PERCENT),
        b'+' => Some(PLUS),
        b'-' => Some(MINUS),
        b'.' => Some(PERIOD),
        b'0' => Some(ZERO),
        b'1' => Some(ONE),
        b'2' => Some(TWO),
        b'3' => Some(THREE),
        b'4' => Some(FOUR),
        b'5' => Some(FIVE),
        b'6' => Some(SIX),
        b'7' => Some(SEVEN),
        b'8' => Some(EIGHT),
        b'9' => Some(NINE),
        b':' => Some(COLON),
        b'e' => Some(E),
        b'x' => Some(X),
        _ => None,
    }
}

/// `CopyPlane` of libyuv: copies `height` rows of `width` bytes. Returns false
/// if a row does not fit in either plane.
fn copy_plane(
    src: &[u8],
    src_stride: usize,
    dst: &mut [u8],
    dst_stride: usize,
    width: usize,
    height: usize,
) -> bool {
    for row in 0..height {
        let Some(src_row) = src.get(row * src_stride..row * src_stride + width) else {
            return false;
        };
        let Some(dst_row) = dst.get_mut(row * dst_stride..row * dst_stride + width) else {
            return false;
        };
        dst_row.copy_from_slice(src_row);
    }
    true
}

/// `CopyVideoFrame`: a deep copy of an I420 or NV12 frame, with its metadata and
/// color spaces.
///
/// `feedback` receives the metadata of the copy when the copy is destroyed, so
/// that the feedback signals of the consumers reach the source frame. The C++
/// code sets them on the source frame itself, which a shared `Rc` does not
/// allow.
fn copy_video_frame(
    source: &VideoFrame,
    feedback: Box<dyn FnOnce(VideoFrameMetadata) + Send>,
) -> Option<VideoFrame> {
    // Currently Cast supports I420 and NV12.
    assert!(
        source.format() == VideoPixelFormat::I420 || source.format() == VideoPixelFormat::Nv12,
        "unsupported format"
    );

    // Allocate a new frame, identical in configuration to `source`, then copy
    // over all data and metadata.
    let mut frame = Rc::try_unwrap(VideoFrame::create_frame(
        source.format(),
        source.coded_size(),
        source.visible_rect(),
        source.natural_size(),
        source.timestamp(),
    )?)
    .ok()?;

    let coded_width = source.coded_size().width().max(0) as usize;
    let coded_height = source.coded_size().height().max(0) as usize;
    // (plane, width in bytes, rows) of each plane that is copied.
    let chroma_width = coded_width.div_ceil(2);
    let chroma_height = coded_height.div_ceil(2);
    let planes: &[(usize, usize, usize)] = if source.format() == VideoPixelFormat::I420 {
        &[
            (Plane::Y, coded_width, coded_height),
            (Plane::U, chroma_width, chroma_height),
            (Plane::V, chroma_width, chroma_height),
        ]
    } else {
        &[
            (Plane::Y, coded_width, coded_height),
            (Plane::UV, coded_width, chroma_height),
        ]
    };
    for &(plane, width, rows) in planes {
        let src_stride = source.stride(plane);
        let dst_stride = frame.stride(plane);
        let (Some(src), Some(dst)) = (source.data(plane), frame.writable_data(plane)) else {
            // No CPU access to the copy: the C++ allocation failure path.
            return None;
        };
        if !copy_plane(src, src_stride, dst, dst_stride, width, rows) {
            return None;
        }
    }

    frame.metadata_mut().merge_metadata_from(source.metadata());
    frame.set_color_space(source.color_space());
    frame.set_hdr_metadata(source.hdr_metadata().clone());

    // The destruction observer sends the metadata of the copy back once all
    // consumers are done with the frame.
    let sent_frame_metadata = frame.metadata().clone();
    frame.add_destruction_observer(Box::new(move || feedback(sent_frame_metadata)));
    Some(frame)
}

/// `DivergePixels`: changes the intensity of the pixels of `rect` (in logical
/// pixels), so that the text can be read on any background.
///
/// `data` is the visible plane, `base` is the offset of the first pixel of the
/// character cell, and `stride` is the row length of the plane.
fn diverge_pixels(rect: Rect, data: &mut [u8], base: usize, stride: usize) {
    assert!(stride > 0);
    // These constants and heuristics were chosen based on experimenting with a
    // wide variety of content, and converging on a readable result.
    // Intensity values are changed as follows:
    //
    //    [16,63] --> [64,111]   (always a difference of +48)
    //   [64,235] --> [16,187]  (always a difference of -48)
    const DIVERGE_DOWN_THRESHOLD: i32 = 64;
    const DIVERGE_DOWN_AMOUNT: i32 = 48;
    const DIVERGE_UP_AMOUNT: i32 = 48;

    let scaled_rect = scale_to_rounded_rect_uniform(&rect, SCALE as f32);
    assert!(scaled_rect.y() >= 0);
    assert!(scaled_rect.x() >= 0);
    for y in scaled_rect.y()..scaled_rect.bottom() {
        let row_start = base + (y as usize) * stride;
        for x in scaled_rect.x()..scaled_rect.right() {
            let Some(pixel) = data.get_mut(row_start + x as usize) else {
                continue;
            };
            let mut intensity = i32::from(*pixel);
            if intensity >= DIVERGE_DOWN_THRESHOLD {
                intensity -= DIVERGE_DOWN_AMOUNT;
            } else {
                intensity += DIVERGE_UP_AMOUNT;
            }
            *pixel = intensity as u8;
        }
    }
}

/// `RenderLineOfText`: draws `line` right-aligned, with its top at row `top`.
fn render_line_of_text(line: &str, top: i32, frame: &mut VideoFrame) {
    let line_bytes = line.as_bytes();
    let line_len = line_bytes.len() as i32;
    // Compute number of physical pixels wide the rendered `line` would be,
    // including padding.
    let line_width =
        (((CHARACTER_WIDTH + CHARACTER_SPACING) * line_len) + CHARACTER_SPACING) * SCALE;
    let visible_width = frame.visible_rect().width();

    // Determine if any characters would render past the left edge of the frame,
    // and compute the index of the first character to be rendered.
    let first_idx: usize = if line_width < visible_width {
        0
    } else {
        (((line_width - visible_width) / PIXELS_PER_CHAR) + 1) as usize
    };

    // Compute the offset of the pixel at the upper-left corner of the first
    // character to be rendered.
    let stride = frame.stride(PLANE);
    let start = i64::try_from(stride).unwrap_or(0) * i64::from(top) + i64::from(visible_width)
        - i64::from(line_width)
        + (first_idx as i64) * i64::from(PIXELS_PER_CHAR);
    let Ok(mut offset) = usize::try_from(start) else {
        return;
    };
    let data = frame.get_writable_visible_plane_data(PLANE);

    // Render each character.
    for &character in line_bytes.iter().skip(first_idx) {
        offset += PIXELS_PER_CHAR as usize;
        if let Some(glyph) = glyph_for(character.to_ascii_lowercase()) {
            for &(x, y, width, height) in glyph {
                diverge_pixels(Rect::from_xywh(x, y, width, height), data, offset, stride);
            }
        }
    }
}

/// `RenderPerformanceMetricsOverlay`: draws three lines of metrics at the bottom
/// of the frame, as a copy of `source`.
///
/// Returns `source` itself when the overlay cannot be drawn. `feedback` is the
/// callback that receives the metadata of the copy; see [`copy_video_frame`].
#[allow(clippy::too_many_arguments)]
pub fn render_performance_metrics_overlay(
    target_playout_delay: TimeDelta,
    in_low_latency_mode: bool,
    target_bitrate: i32,
    frames_ago: i32,
    encoder_utilization: f64,
    lossiness: f64,
    source: Rc<VideoFrame>,
    feedback: Box<dyn FnOnce(VideoFrameMetadata) + Send>,
) -> Rc<VideoFrame> {
    if VideoFrame::plane_horizontal_bits_per_pixel(source.format(), PLANE) != 8 {
        return source;
    }
    if !source.has_direct_cpu_access() {
        return source;
    }

    // Compute the physical pixel top row for the bottom-most line of text.
    let mut top = source.visible_rect().height() - LINE_HEIGHT;
    if top < 0 {
        // No pixels would change: return the source frame.
        return source;
    }

    // The source may be shared with other consumers or recycled by a buffer
    // pool, so the overlay is drawn on a deep copy.
    let Some(mut frame) = copy_video_frame(&source, feedback) else {
        return source;
    };

    // Line 3: Frame duration, resolution, and timestamp.
    let mut frame_duration_ms = 0;
    let mut frame_duration_ms_frac = 0;
    if let Some(duration) = frame.metadata().frame_duration {
        let decimilliseconds = (duration.in_micros() as f64 / 100.0 + 0.5) as i32;
        frame_duration_ms = decimilliseconds / 10;
        frame_duration_ms_frac = decimilliseconds % 10;
    }
    let mut rem = frame.timestamp();
    let minutes = rem.in_minutes() as i32;
    rem -= TimeDelta::from_minutes(i64::from(minutes));
    let seconds = rem.in_secs() as i32;
    rem -= TimeDelta::from_secs(i64::from(seconds));
    let hundredth_seconds = (rem.in_millis() / 10) as i32;
    let visible = *frame.visible_rect();
    render_line_of_text(
        &format!(
            "{}.{} {}x{} {}:{:02}.{:02}",
            frame_duration_ms,
            frame_duration_ms_frac,
            visible.width(),
            visible.height(),
            minutes,
            seconds,
            hundredth_seconds
        ),
        top,
        &mut frame,
    );

    // Move up one line's worth of pixels.
    top -= LINE_HEIGHT;
    if top < 0 {
        return Rc::new(frame);
    }

    // Line 2: Capture duration, target playout delay, low-latency mode, and
    // target bitrate.
    let mut capture_duration_ms = 0;
    if let (Some(begin), Some(end)) = (
        frame.metadata().capture_begin_time,
        frame.metadata().capture_end_time,
    ) {
        let millis = (end - begin).in_micros() as f64 / 1000.0;
        capture_duration_ms = (millis + 0.5) as i32;
    }
    let target_playout_delay_ms = (target_playout_delay.in_micros() as f64 / 1000.0 + 0.5) as i32;
    let target_kbits = target_bitrate / 1000;
    render_line_of_text(
        &format!(
            "{} {:>4}{} {:>4}",
            capture_duration_ms,
            target_playout_delay_ms,
            if in_low_latency_mode { '!' } else { '.' },
            target_kbits
        ),
        top,
        &mut frame,
    );

    // Move up one line's worth of pixels.
    top -= LINE_HEIGHT;
    if top < 0 {
        return Rc::new(frame);
    }

    // Line 1: Recent utilization metrics.
    let encoder_pct = (encoder_utilization * 100.0 + 0.5) as i32;
    let lossy_pct = (lossiness * 100.0 + 0.5) as i32;
    render_line_of_text(
        &format!("{} {:>3}% {:>3}%", frames_ago, encoder_pct, lossy_pct),
        top,
        &mut frame,
    );

    Rc::new(frame)
}
