// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/spotlight/spotlight_frame_consumer.h`
//! and `.cc`.
//!
//! The frames are `webrtc::DesktopFrame` objects, which are not in this crate.
//! The frame type is the trait [`DesktopFrame`], which the caller implements.

use std::rc::Rc;

use remoting_protocol_s1::frame_consumer::{FrameConsumer, PixelFormat};
use third_party_api::skia::{AlphaType, Bitmap, ImageInfo, N32};

/// The frame that the consumer allocates and receives: the `webrtc::DesktopFrame`
/// of the C++ interface.
pub trait DesktopFrame: Sized {
    /// Allocates an ARGB frame of `size` (width, height), as
    /// `webrtc::BasicDesktopFrame(size, FOURCC_ARGB)` does.
    fn allocate_argb(size: (i32, i32)) -> Self;

    /// `rect().width()`.
    fn width(&self) -> i32;

    /// `rect().height()`.
    fn height(&self) -> i32;

    /// `stride()`: the number of bytes of one row.
    fn stride(&self) -> i32;

    /// `data()`: the pixels.
    fn data(&self) -> &[u8];
}

/// `GenerateBitmap`: an opaque N32 bitmap for the frame.
///
/// The C++ bitmap points at the frame's pixels. Here the pixels are copied. If the
/// frame's stride or pixel data do not fit the size, the bitmap is the default,
/// empty one.
fn generate_bitmap<F: DesktopFrame>(frame: &F) -> Bitmap {
    let info = ImageInfo {
        width: frame.width(),
        height: frame.height(),
        color_type: N32,
        alpha_type: AlphaType::Opaque,
        color_space: None,
    };
    let row_bytes = usize::try_from(frame.stride()).unwrap_or(0);
    Bitmap::from_pixels(info, row_bytes, frame.data().to_vec()).unwrap_or_default()
}

/// `SpotlightFrameConsumer`: allocates frames for a CRD session and passes each
/// drawn frame, as a bitmap, to a callback.
pub struct SpotlightFrameConsumer<F: DesktopFrame> {
    callback: Rc<dyn Fn(Bitmap, Box<F>)>,
}

impl<F: DesktopFrame> SpotlightFrameConsumer<F> {
    /// The constructor. `callback` receives the bitmap and the frame that the
    /// bitmap was made from. The frame must stay alive while the bitmap is used,
    /// so the callback owns it.
    pub fn new(callback: Rc<dyn Fn(Bitmap, Box<F>)>) -> Self {
        Self { callback }
    }
}

impl<F: DesktopFrame> FrameConsumer for SpotlightFrameConsumer<F> {
    type Frame = Box<F>;

    /// `AllocateFrame(size)`.
    fn allocate_frame(&mut self, size: (i32, i32)) -> Box<F> {
        Box::new(F::allocate_argb(size))
    }

    /// `DrawFrame(frame, done)`: calls the callback with the bitmap and the frame,
    /// then calls `done`.
    fn draw_frame(&mut self, frame: Box<F>, done: Box<dyn FnOnce()>) {
        let bitmap = generate_bitmap(&*frame);
        (self.callback)(bitmap, frame);
        done();
    }

    /// `GetPixelFormat()`: RGBA.
    fn get_pixel_format(&mut self) -> PixelFormat {
        PixelFormat::Rgba
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A frame that stores its pixels in a vector.
    struct TestFrame {
        width: i32,
        height: i32,
        stride: i32,
        pixels: Vec<u8>,
    }

    impl DesktopFrame for TestFrame {
        fn allocate_argb(size: (i32, i32)) -> Self {
            let stride = size.0 * 4;
            let pixels = vec![0; usize::try_from(stride * size.1).unwrap_or(0)];
            Self {
                width: size.0,
                height: size.1,
                stride,
                pixels,
            }
        }
        fn width(&self) -> i32 {
            self.width
        }
        fn height(&self) -> i32 {
            self.height
        }
        fn stride(&self) -> i32 {
            self.stride
        }
        fn data(&self) -> &[u8] {
            &self.pixels
        }
    }

    #[test]
    fn bitmap_has_the_frame_size_and_is_opaque_n32() {
        let frame = TestFrame::allocate_argb((3, 2));
        let bitmap = generate_bitmap(&frame);
        assert_eq!(bitmap.width(), 3);
        assert_eq!(bitmap.height(), 2);
        assert_eq!(bitmap.info().color_type, N32);
        assert_eq!(bitmap.info().alpha_type, AlphaType::Opaque);
        assert_eq!(bitmap.row_bytes(), 12);
    }

    #[test]
    fn bad_stride_gives_empty_bitmap() {
        let frame = TestFrame {
            width: 3,
            height: 2,
            stride: 4,
            pixels: vec![0; 24],
        };
        assert!(generate_bitmap(&frame).is_null());
    }

    #[test]
    fn draw_frame_calls_callback_then_done() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_in_callback = Rc::clone(&seen);
        let callback: Rc<dyn Fn(Bitmap, Box<TestFrame>)> = Rc::new(move |bitmap, frame| {
            seen_in_callback
                .borrow_mut()
                .push(("callback", bitmap.width(), frame.width));
        });
        let mut consumer = SpotlightFrameConsumer::new(callback);
        assert_eq!(consumer.get_pixel_format(), PixelFormat::Rgba);
        let frame = consumer.allocate_frame((5, 4));
        let seen_in_done = Rc::clone(&seen);
        consumer.draw_frame(
            frame,
            Box::new(move || seen_in_done.borrow_mut().push(("done", 0, 0))),
        );
        assert_eq!(*seen.borrow(), vec![("callback", 5, 5), ("done", 0, 0)]);
    }
}
