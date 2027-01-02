// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::SurfaceOzoneCanvas`: the platform part of a software output, for when
//! no EGL or GLES2 acceleration is possible.

use ui_gfx_s1::frame_data::FrameData;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::vsync_provider::VSyncProvider;
use ui_gfx_s2::geometry::rect::Rect;

/// `ui::SurfaceOzoneCanvas`. The canvas type is `Canvas`, which stands for the
/// `SkCanvas*` that the C++ method returns. It is an associated type because
/// Skia's canvas is not in `third_party_api`. The canvas must stay valid until
/// the client presents it, or until `resize_canvas` is called.
pub trait SurfaceOzoneCanvas {
    /// The type of `SkCanvas*` for this platform.
    type Canvas;

    /// `GetCanvas()`: the canvas for drawing on the window. The surface keeps
    /// the canvas alive until the client presents the contents.
    fn get_canvas(&mut self) -> &mut Self::Canvas;

    /// `ResizeCanvas(viewport_size, scale)`: resizes the canvas to match the
    /// viewport. `viewport_size` is in pixels, and is a multiple of a size in
    /// screen dips times `scale`. After this call the compositor must get the
    /// next canvas, which invalidates the previous one.
    fn resize_canvas(&mut self, viewport_size: &Size, scale: f32);

    /// `PresentCanvas(damage)`: presents the current canvas. Pixels outside
    /// `damage` are unchanged since the previous call. After this call the
    /// compositor must get the next canvas.
    fn present_canvas(&mut self, damage: &Rect);

    /// `CreateVSyncProvider()`: the vsync provider of this surface, or `None`
    /// on error. Operations that must happen outside the sandbox are done in
    /// the hardware initialisation, before this is called.
    fn create_vsync_provider(&self) -> Option<Box<dyn VSyncProvider>>;

    /// `SupportsAsyncBufferSwap()`: true when the implementation runs
    /// `on_swap_buffers` asynchronously.
    fn supports_async_buffer_swap(&self) -> bool {
        false
    }

    /// `SupportsOverridePlatformSize()`: true when the surface may adopt a size
    /// different from the size the platform proposes.
    fn supports_override_platform_size(&self) -> bool {
        false
    }

    /// `OnSwapBuffers(swap_ack_callback, data)`: handles the buffer swap
    /// callback. An implementation whose swaps are asynchronous, or that needs
    /// to do work before the callback, overrides this. The default is
    /// `NOTREACHED` in C++, so it panics when it is called.
    fn on_swap_buffers(&self, swap_ack_callback: Box<dyn FnOnce(&Size)>, data: FrameData) {
        let _ = (swap_ack_callback, data);
        panic!(
            "If the SurfaceOzoneCanvas wants to handle the buffer swap callback, \
             it must override this method."
        );
    }

    /// `MaxFramesPending()`: the maximum number of pending frames.
    fn max_frames_pending(&self) -> i32 {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canvas that keeps a byte buffer and counts presents.
    struct BufferCanvas {
        buffer: Vec<u8>,
        presents: i32,
    }

    impl SurfaceOzoneCanvas for BufferCanvas {
        type Canvas = Vec<u8>;

        fn get_canvas(&mut self) -> &mut Vec<u8> {
            &mut self.buffer
        }

        fn resize_canvas(&mut self, viewport_size: &Size, _scale: f32) {
            let bytes = (viewport_size.width() * viewport_size.height() * 4) as usize;
            self.buffer = vec![0; bytes];
        }

        fn present_canvas(&mut self, _damage: &Rect) {
            self.presents += 1;
        }

        fn create_vsync_provider(&self) -> Option<Box<dyn VSyncProvider>> {
            None
        }
    }

    #[test]
    fn defaults_match_the_c_defaults() {
        let canvas = BufferCanvas {
            buffer: Vec::new(),
            presents: 0,
        };
        assert!(!canvas.supports_async_buffer_swap());
        assert!(!canvas.supports_override_platform_size());
        assert_eq!(canvas.max_frames_pending(), 1);
    }

    #[test]
    fn resize_then_present_uses_the_new_buffer() {
        let mut canvas = BufferCanvas {
            buffer: Vec::new(),
            presents: 0,
        };
        canvas.resize_canvas(&Size::new(2, 3), 1.0);
        assert_eq!(canvas.get_canvas().len(), 24);
        canvas.present_canvas(&Rect::default());
        assert_eq!(canvas.presents, 1);
        assert!(canvas.create_vsync_provider().is_none());
    }
}
