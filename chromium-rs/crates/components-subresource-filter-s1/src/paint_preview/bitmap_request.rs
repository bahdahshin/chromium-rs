// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/player/bitmap_request.h` and `.cc`.

use chromium_base::token::UnguessableToken;
use chromium_mojom::components::services::paint_preview_compositor::public::mojom::paint_preview_compositor::PaintPreviewCompositor_BitmapStatus;
use third_party_api::skia::Bitmap;
use ui_gfx_s2::geometry::rect::Rect;

/// The callback of a bitmap request. It gets the status and the bitmap.
pub type BitmapRequestCallback = Box<dyn FnOnce(PaintPreviewCompositor_BitmapStatus, &Bitmap)>;

/// A pending request for a bitmap. It is move-only, as in C++.
pub struct BitmapRequest {
    pub frame_guid: Option<UnguessableToken>,
    pub clip_rect: Rect,
    pub scale_factor: f32,
    pub callback: BitmapRequestCallback,
    pub run_callback_on_default_task_runner: bool,
}

impl BitmapRequest {
    /// Makes a request. The parameters are the fields, in order.
    pub fn new(
        frame_guid: Option<UnguessableToken>,
        clip_rect: Rect,
        scale_factor: f32,
        callback: BitmapRequestCallback,
        run_callback_on_default_task_runner: bool,
    ) -> Self {
        Self {
            frame_guid,
            clip_rect,
            scale_factor,
            callback,
            run_callback_on_default_task_runner,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn keeps_the_fields_and_the_callback() {
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let request = BitmapRequest::new(
            None,
            Rect::new(3, 4),
            0.5,
            Box::new(move |_status, _bitmap| flag.set(true)),
            false,
        );
        assert_eq!(None, request.frame_guid);
        assert_eq!(Rect::new(3, 4), request.clip_rect);
        assert_eq!(0.5, request.scale_factor);
        assert!(!request.run_callback_on_default_task_runner);
        (request.callback)(
            PaintPreviewCompositor_BitmapStatus::kSuccess,
            &Bitmap::default(),
        );
        assert!(called.get());
    }
}
