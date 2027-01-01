// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/mirroring/service/text_document_content.{h,cc}`.
//!
//! Renders frames that resemble a tab showing a text document: a static
//! toolbar at the top, a gray canvas and white pages of glyph-like strokes.
//! The document area scrolls vertically by any number of pixels while the
//! toolbar stays fixed.
//!
//! The C++ `LumaCanvas` keeps a reference to the pixel vector. Here it is a
//! `&mut Vec<u8>` for the length of one drawing pass.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::{Plane, VideoFrame};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

// Luma values, in limited (studio) range, matching the REC709 color space used
// by the fake capturer.
const PAGE_LUMA: u8 = 235; // White page.
const CANVAS_LUMA: u8 = 226; // Light gray canvas around the page.
const TOOLBAR_LUMA: u8 = 230; // Toolbar background.
const INK_LUMA: u8 = 20; // Near-black text.
const NEUTRAL_CHROMA: u8 = 128;

// Layout constants, in pixels, approximating Google Docs at 100% zoom on a
// 96 DPI display with 11pt Arial text and 1.15 line spacing.
const TOOLBAR_HEIGHT: i32 = 120;
const PAGE_WIDTH: i32 = 816;
const PAGE_HEIGHT: i32 = 1056;
const PAGE_GAP: i32 = 16;
const PAGE_MARGIN: i32 = 96;
const LINE_PITCH: i32 = 20;
const BASELINE_OFFSET: i32 = 15;
const X_HEIGHT: i32 = 7;
const ASCENDER: i32 = 11;
const DESCENDER: i32 = 3;
const NUM_PAGES: i32 = 2;

/// Default coverage of [`LumaCanvas::bar`], the C++ default argument `0.9`.
const BAR_INK: f64 = 0.9;

/// A simple luma canvas with anti-aliased, ink-on-paper drawing primitives.
struct LumaCanvas<'a> {
    pixels: &'a mut Vec<u8>,
    width: i32,
    height: i32,
}

impl<'a> LumaCanvas<'a> {
    /// # Panics
    ///
    /// If `pixels` does not hold `width * height` bytes (`CHECK_EQ`).
    fn new(pixels: &'a mut Vec<u8>, width: i32, height: i32) -> Self {
        assert_eq!(
            pixels.len(),
            usize::try_from(width).unwrap_or(0) * usize::try_from(height).unwrap_or(0)
        );
        Self {
            pixels,
            width,
            height,
        }
    }

    fn fill(&mut self, rect: Rect, value: u8) {
        let mut clipped = rect;
        clipped.intersect(&Rect::new(self.width, self.height));
        let row_len = usize::try_from(clipped.width()).unwrap_or(0);
        for y in clipped.y()..clipped.bottom() {
            let Ok(start) = usize::try_from(y * self.width + clipped.x()) else {
                continue;
            };
            if let Some(row) = self.pixels.get_mut(start..start + row_len) {
                row.fill(value);
            }
        }
    }

    /// Blends ink into the pixel at (x, y) with coverage `ink` in [0, 1].
    fn ink(&mut self, x: i32, y: i32, ink: f64) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let Some(index) = usize::try_from(y * self.width + x).ok() else {
            return;
        };
        let Some(pixel) = self.pixels.get_mut(index) else {
            return;
        };
        let current = f64::from(*pixel);
        let value = current - ink * (current - f64::from(INK_LUMA));
        // The clamp keeps the value in [0, 255], so the cast is exact.
        *pixel = (value + 0.5).clamp(0.0, 255.0) as u8;
    }

    /// Vertical stroke about 1.5 px wide, from `top` to `bottom` (exclusive).
    fn stem(&mut self, x: i32, top: i32, bottom: i32) {
        for y in top..bottom {
            self.ink(x, y, 1.0);
            self.ink(x + 1, y, 0.45);
        }
    }

    /// Horizontal stroke about 1 px tall.
    fn bar(&mut self, left: i32, right: i32, y: i32) {
        for x in left..right {
            self.ink(x, y, BAR_INK);
        }
    }

    /// A rounded box, used for bowls ("o", "e", "a", ...).
    fn bowl(&mut self, left: i32, right: i32, top: i32, bottom: i32) {
        self.bar(left + 1, right - 1, top);
        self.bar(left + 1, right - 1, bottom - 1);
        for y in (top + 1)..(bottom - 1) {
            self.ink(left, y, 1.0);
            self.ink(right - 1, y, 1.0);
        }
        // Soft corners.
        self.ink(left, top, 0.35);
        self.ink(right - 1, top, 0.35);
        self.ink(left, bottom - 1, 0.35);
        self.ink(right - 1, bottom - 1, 0.35);
    }
}

/// Seeded Lehmer PRNG (`x_{n+1} = 48271 * x_n mod (2^31 - 1)`), used so layout
/// generation is deterministic across platforms without `<random>`.
struct LehmerRng {
    state: u32,
}

impl LehmerRng {
    const MODULUS: u32 = 2_147_483_647;
    const MULTIPLIER: u64 = 48_271;

    fn new(seed: u32) -> Self {
        let reduced = seed % Self::MODULUS;
        Self {
            state: if reduced == 0 { 1 } else { reduced },
        }
    }

    /// Uniform integer in [lo, hi].
    ///
    /// # Panics
    ///
    /// If `lo > hi` (`CHECK_LE`).
    fn random_int(&mut self, lo: i32, hi: i32) -> i32 {
        assert!(lo <= hi, "CHECK_LE(lo, hi)");
        self.state = ((u64::from(self.state) * Self::MULTIPLIER) % u64::from(Self::MODULUS)) as u32;
        let range = (hi.wrapping_sub(lo).wrapping_add(1)) as u32;
        lo.wrapping_add(((self.state.wrapping_sub(1)) % range) as i32)
    }
}

/// Draws a single glyph-like shape with its left edge at `x` and baseline at
/// `baseline`. Returns the advance width.
fn draw_glyph(canvas: &mut LumaCanvas, rng: &mut LehmerRng, x: i32, baseline: i32) -> i32 {
    let x_top = baseline - X_HEIGHT;
    let asc_top = baseline - ASCENDER;
    let desc_bottom = baseline + DESCENDER;
    match rng.random_int(0, 9) {
        0 => {
            // "l"
            canvas.stem(x, asc_top, baseline);
            4
        }
        1 => {
            // "i"
            canvas.stem(x, x_top, baseline);
            canvas.ink(x, x_top - 3, 1.0);
            canvas.ink(x + 1, x_top - 3, 0.45);
            4
        }
        2 => {
            // "n"
            canvas.stem(x, x_top, baseline);
            canvas.bar(x + 1, x + 6, x_top);
            canvas.stem(x + 6, x_top + 1, baseline);
            9
        }
        3 => {
            // "o"
            canvas.bowl(x, x + 7, x_top, baseline);
            9
        }
        4 => {
            // "e"
            canvas.bowl(x, x + 7, x_top, baseline);
            canvas.bar(x + 1, x + 6, x_top + X_HEIGHT / 2);
            9
        }
        5 => {
            // "d"
            canvas.bowl(x, x + 6, x_top, baseline);
            canvas.stem(x + 6, asc_top, baseline);
            9
        }
        6 => {
            // "p"
            canvas.stem(x, x_top, desc_bottom);
            canvas.bowl(x + 1, x + 7, x_top, baseline);
            9
        }
        7 => {
            // "t"
            canvas.stem(x + 2, asc_top + 2, baseline);
            canvas.bar(x, x + 6, x_top);
            7
        }
        8 => {
            // "m"
            canvas.stem(x, x_top, baseline);
            canvas.bar(x + 1, x + 10, x_top);
            canvas.stem(x + 5, x_top + 1, baseline);
            canvas.stem(x + 10, x_top + 1, baseline);
            13
        }
        _ => {
            // "s"/"z"-like
            canvas.bar(x, x + 6, x_top);
            canvas.bar(x, x + 6, x_top + X_HEIGHT / 2);
            canvas.bar(x, x + 6, baseline - 1);
            canvas.ink(x, x_top + 1, 0.8);
            canvas.ink(x + 5, baseline - 2, 0.8);
            8
        }
    }
}

/// `TextDocumentContent`: deterministic frames of a text document.
pub struct TextDocumentContent {
    frame_size: Size,
    toolbar_height: i32,
    document_height: i32,
    /// Luma of the static toolbar, `frame_size.width()` x `toolbar_height`.
    toolbar_luma: Vec<u8>,
    /// Luma of the full, scrollable document,
    /// `frame_size.width()` x `document_height`.
    document_luma: Vec<u8>,
}

impl TextDocumentContent {
    /// `frame_size` is the size of the captured tab. `seed` controls the
    /// generated text layout.
    ///
    /// # Panics
    ///
    /// If `frame_size` is empty, has a negative side, or has an odd width or
    /// height (the CHECKs of the C++ constructor). A negative side is also
    /// rejected here, where the C++ would fail when it allocates.
    pub fn new(frame_size: Size, seed: u32) -> Self {
        assert!(!frame_size.is_empty(), "CHECK(!frame_size_.IsEmpty())");
        assert!(
            frame_size.width() > 0 && frame_size.height() > 0,
            "frame size must be positive"
        );
        assert_eq!(frame_size.width() % 2, 0);
        assert_eq!(frame_size.height() % 2, 0);
        let toolbar_height = TOOLBAR_HEIGHT.min(frame_size.height() / 4);
        let document_height = NUM_PAGES * (PAGE_HEIGHT + PAGE_GAP);
        let mut content = Self {
            frame_size,
            toolbar_height,
            document_height,
            toolbar_luma: Vec::new(),
            document_luma: Vec::new(),
        };
        content.generate_document(seed);
        content
    }

    /// Renders the document scrolled down by `scroll_offset` pixels. The
    /// document wraps around once the end is reached.
    ///
    /// # Panics
    ///
    /// If the frame cannot be created (`CHECK(frame)`).
    pub fn render(&self, scroll_offset: i32, timestamp: TimeDelta) -> Rc<VideoFrame> {
        let Some(mut frame) = VideoFrame::create_frame(
            VideoPixelFormat::I420,
            &self.frame_size,
            &Rect::from_size(self.frame_size),
            &self.frame_size,
            timestamp,
        ) else {
            panic!("CHECK(frame) failed");
        };
        let Some(frame_mut) = Rc::get_mut(&mut frame) else {
            panic!("a new frame is shared");
        };
        self.render_into(scroll_offset, frame_mut);
        frame
    }

    /// Renders into an existing I420 frame of size [`Self::frame_size`].
    ///
    /// # Panics
    ///
    /// If the frame is not I420 or its visible size differs (`CHECK_EQ`), or a
    /// plane is too small for the copied rows.
    pub fn render_into(&self, scroll_offset: i32, frame: &mut VideoFrame) {
        assert_eq!(frame.format(), VideoPixelFormat::I420);
        assert_eq!(frame.visible_rect().size(), &self.frame_size);
        let width = self.frame_size.width();
        let width_us = usize::try_from(width).unwrap_or(0);

        let y_stride = frame.stride(Plane::Y);
        let y_plane = frame.get_writable_visible_plane_data(Plane::Y);
        for row in 0..self.frame_size.height() {
            let source: &[u8] = if row < self.toolbar_height {
                let start = usize::try_from(row).unwrap_or(0) * width_us;
                self.toolbar_luma
                    .get(start..start + width_us)
                    .unwrap_or_default()
            } else {
                let doc_row = (row - self.toolbar_height)
                    .wrapping_add(scroll_offset)
                    .rem_euclid(self.document_height);
                let start = usize::try_from(doc_row).unwrap_or(0) * width_us;
                self.document_luma
                    .get(start..start + width_us)
                    .unwrap_or_default()
            };
            let dest_start = usize::try_from(row).unwrap_or(0) * y_stride;
            let Some(dest) = y_plane.get_mut(dest_start..dest_start + width_us) else {
                panic!("Y plane is too small");
            };
            assert_eq!(dest.len(), source.len(), "CHECK_EQ in copy_from");
            dest.copy_from_slice(source);
        }

        for plane in [Plane::U, Plane::V] {
            let stride = frame.stride(plane);
            let rows = self.frame_size.height() / 2;
            let cols = width / 2;
            let data = frame.get_writable_visible_plane_data(plane);
            for row in 0..rows {
                let start = usize::try_from(row).unwrap_or(0) * stride;
                let Some(dest) = data.get_mut(start..start + usize::try_from(cols).unwrap_or(0))
                else {
                    panic!("chroma plane is too small");
                };
                dest.fill(NEUTRAL_CHROMA);
            }
        }
    }

    /// The size of the captured tab.
    pub fn frame_size(&self) -> &Size {
        &self.frame_size
    }

    /// Height of the fixed toolbar, in pixels.
    pub fn toolbar_height(&self) -> i32 {
        self.toolbar_height
    }

    /// Height of the scrollable document, in pixels.
    pub fn document_height(&self) -> i32 {
        self.document_height
    }

    fn generate_document(&mut self, seed: u32) {
        let mut rng = LehmerRng::new(seed);
        let width = self.frame_size.width();
        let toolbar_height = self.toolbar_height;
        let document_height = self.document_height;

        // Toolbar: light background with a title, a menu row and a row of icons.
        let mut toolbar_luma =
            vec![TOOLBAR_LUMA; usize::try_from(width * toolbar_height).unwrap_or(0)];
        {
            let mut toolbar = LumaCanvas::new(&mut toolbar_luma, width, toolbar_height);
            let mut x = 60;
            while x < (width - 200).min(400) {
                x += draw_glyph(&mut toolbar, &mut rng, x, 30) + 1;
            }
            let mut x = 60;
            while x < (width - 200).min(520) {
                // The glyph is drawn before the random gap, as in the C++ sum.
                let advance = draw_glyph(&mut toolbar, &mut rng, x, 52);
                x += advance + if rng.random_int(0, 5) == 0 { 12 } else { 1 };
            }
            let mut x = 20;
            while x + 16 < width - 20 {
                toolbar.bowl(x, x + 16, 74, 90);
                if rng.random_int(0, 2) == 0 {
                    toolbar.bar(x + 4, x + 12, 82);
                }
                x += 30;
            }
            toolbar.fill(Rect::from_xywh(0, toolbar_height - 1, width, 1), 200);
        }
        self.toolbar_luma = toolbar_luma;

        // Document: pages of text on a gray canvas.
        let mut document_luma =
            vec![CANVAS_LUMA; usize::try_from(width * document_height).unwrap_or(0)];
        {
            let mut document = LumaCanvas::new(&mut document_luma, width, document_height);
            let page_width = PAGE_WIDTH.min(width - 2 * PAGE_GAP);
            let page_left = (width - page_width) / 2;
            let margin = PAGE_MARGIN.min(page_width / 8);
            let text_left = page_left + margin;
            let text_right = page_left + page_width - margin;

            for page in 0..NUM_PAGES {
                let page_top = page * (PAGE_HEIGHT + PAGE_GAP) + PAGE_GAP / 2;
                document.fill(
                    Rect::from_xywh(page_left, page_top, page_width, PAGE_HEIGHT),
                    PAGE_LUMA,
                );

                let mut lines_left_in_paragraph = rng.random_int(3, 9);
                let mut line_top = page_top + margin;
                while line_top + LINE_PITCH <= page_top + PAGE_HEIGHT - margin {
                    if lines_left_in_paragraph == 0 {
                        // Blank line between paragraphs.
                        lines_left_in_paragraph = rng.random_int(3, 9);
                        line_top += LINE_PITCH;
                        continue;
                    }
                    lines_left_in_paragraph -= 1;
                    let baseline = line_top + BASELINE_OFFSET;
                    // The last line of a paragraph is ragged.
                    let line_right = if lines_left_in_paragraph == 0 {
                        text_left + (text_right - text_left) * rng.random_int(20, 90) / 100
                    } else {
                        text_right
                    };
                    let mut x = text_left;
                    loop {
                        let word_length = rng.random_int(2, 10);
                        if x + word_length * 9 > line_right {
                            break;
                        }
                        for _ in 0..word_length {
                            x += draw_glyph(&mut document, &mut rng, x, baseline);
                        }
                        x += 4; // Word space.
                    }
                    line_top += LINE_PITCH;
                }
            }
        }
        self.document_luma = document_luma;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract_y_plane_rows(frame: &VideoFrame, start_row: i32, num_rows: i32) -> Vec<u8> {
        let width = usize::try_from(frame.visible_rect().width()).unwrap_or(0);
        let stride = frame.stride(Plane::Y);
        let y_plane = frame.get_visible_plane_data(Plane::Y);
        let mut out = Vec::with_capacity(width * usize::try_from(num_rows).unwrap_or(0));
        for row in start_row..start_row + num_rows {
            let start = usize::try_from(row).unwrap_or(0) * stride;
            out.extend_from_slice(&y_plane[start..start + width]);
        }
        out
    }

    fn millis(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn renders_deterministic_i420_with_fixed_toolbar_and_neutral_chroma() {
        let frame_size = Size::new(640, 480);
        let first = TextDocumentContent::new(frame_size, 7);
        let second = TextDocumentContent::new(frame_size, 7);

        let frame1 = first.render(0, millis(42));
        let frame2 = second.render(0, millis(42));

        assert_eq!(frame1.format(), VideoPixelFormat::I420);
        assert_eq!(frame1.visible_rect().size(), &frame_size);
        assert_eq!(frame1.timestamp(), millis(42));

        assert_eq!(
            extract_y_plane_rows(&frame1, 0, frame_size.height()),
            extract_y_plane_rows(&frame2, 0, frame_size.height())
        );

        // Verify neutral chroma (128) across U and V planes.
        for plane in [Plane::U, Plane::V] {
            let data = frame1.get_visible_plane_data(plane);
            let stride = frame1.stride(plane);
            let rows = frame_size.height() / 2;
            let cols = usize::try_from(frame_size.width() / 2).unwrap_or(0);
            for row in 0..rows {
                let start = usize::try_from(row).unwrap_or(0) * stride;
                assert!(data[start..start + cols].iter().all(|&v| v == 128));
            }
        }

        // Scrolling keeps the top toolbar fixed while updating the document area,
        // and the document area includes both dark text ink and white page luma.
        let toolbar_height = first.toolbar_height();
        let body_rows = frame_size.height() - toolbar_height;
        assert!(toolbar_height > 0);
        assert!(body_rows > 0);

        let body_unscrolled = extract_y_plane_rows(&frame1, toolbar_height, body_rows);
        assert!(body_unscrolled.contains(&235));
        assert!(body_unscrolled.iter().any(|&luma| luma < 100));

        let scrolled = first.render(80, millis(84));
        assert_eq!(
            extract_y_plane_rows(&frame1, 0, toolbar_height),
            extract_y_plane_rows(&scrolled, 0, toolbar_height)
        );
        assert_ne!(
            body_unscrolled,
            extract_y_plane_rows(&scrolled, toolbar_height, body_rows)
        );
    }

    #[test]
    fn wraps_scroll_offset_across_document_height_and_negative_offsets() {
        let frame_size = Size::new(640, 480);
        let content = TextDocumentContent::new(frame_size, 11);
        let doc_height = content.document_height();
        assert!(doc_height > 0);

        let base_offset = 123;
        let base_frame = content.render(base_offset, millis(10));
        let wrapped_positive = content.render(base_offset + 2 * doc_height, millis(20));
        let wrapped_negative = content.render(base_offset - 2 * doc_height, millis(30));

        let expected_y = extract_y_plane_rows(&base_frame, 0, frame_size.height());
        assert_eq!(
            expected_y,
            extract_y_plane_rows(&wrapped_positive, 0, frame_size.height())
        );
        assert_eq!(
            expected_y,
            extract_y_plane_rows(&wrapped_negative, 0, frame_size.height())
        );
    }
}
