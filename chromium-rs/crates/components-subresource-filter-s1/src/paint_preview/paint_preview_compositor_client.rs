// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/public/paint_preview_compositor_client.h`.
//!
//! The class is an interface, so it is a trait. The mojo calls are made by the
//! implementation, which is not ported here.

use chromium_base::token::UnguessableToken;
use chromium_mojom::components::services::paint_preview_compositor::public::mojom::paint_preview_compositor::{
    PaintPreviewBeginCompositeRequest, PaintPreviewBeginCompositeResponse,
    PaintPreviewCompositor_BeginCompositeStatus, PaintPreviewCompositor_BitmapStatus,
};
use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
use ui_gfx_s2::geometry::rect::Rect;
use url_s2::gurl::GURL;

/// An instance of a paint preview compositor that runs in a utility process
/// service. Its lifetime is tied to that of the compositor in the process, unless
/// the mojo connection is lost.
pub trait PaintPreviewCompositorClient {
    /// The token of the client. `None` if the client is not started.
    fn token(&self) -> Option<&UnguessableToken>;

    /// Sets the closure that runs when the connection is lost.
    fn set_disconnect_handler(&mut self, closure: Box<dyn FnOnce()>);

    /// `mojom::PaintPreviewCompositor::BeginSeparatedFrameComposite`.
    fn begin_separated_frame_composite(
        &mut self,
        request: Box<PaintPreviewBeginCompositeRequest>,
        callback: Box<
            dyn FnOnce(
                PaintPreviewCompositor_BeginCompositeStatus,
                Option<PaintPreviewBeginCompositeResponse>,
            ),
        >,
    );

    /// Requests a bitmap of a separated frame. The `clip_rect` is relative to the
    /// captured content.
    fn bitmap_for_separated_frame(
        &mut self,
        frame_guid: &UnguessableToken,
        clip_rect: &Rect,
        scale_factor: f32,
        callback: Box<dyn FnOnce(PaintPreviewCompositor_BitmapStatus, Option<BitmapN32>)>,
        run_callback_on_default_task_runner: bool,
    );

    /// `mojom::PaintPreviewCompositor::BeginMainFrameComposite`.
    fn begin_main_frame_composite(
        &mut self,
        request: Box<PaintPreviewBeginCompositeRequest>,
        callback: Box<
            dyn FnOnce(
                PaintPreviewCompositor_BeginCompositeStatus,
                Option<PaintPreviewBeginCompositeResponse>,
            ),
        >,
    );

    /// Requests a bitmap of the main frame, with the sub-frame content included.
    /// The `clip_rect` is relative to the captured content.
    fn bitmap_for_main_frame(
        &mut self,
        clip_rect: &Rect,
        scale_factor: f32,
        callback: Box<dyn FnOnce(PaintPreviewCompositor_BitmapStatus, Option<BitmapN32>)>,
        run_callback_on_default_task_runner: bool,
    );

    /// Sets the URL of the root frame.
    fn set_root_frame_url(&mut self, url: &GURL);
}
