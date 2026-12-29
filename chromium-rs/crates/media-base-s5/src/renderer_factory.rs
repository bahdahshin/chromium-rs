// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/renderer_factory.h` and `renderer_factory.cc`.
//!
//! `RendererFactory` creates renderers. The task runners and the sinks are
//! associated types, because their interfaces are in other slices.

use media_base_s4::overlay_info::RequestOverlayInfoCb;
use std::sync::Arc;
use ui_gfx_s3::color_space::ColorSpace;

/// The C++ `RendererFactory` interface.
pub trait RendererFactory {
    /// The renderer that the factory creates.
    type Renderer: ?Sized;
    /// The task runner type, for `SequencedTaskRunner` and `TaskRunner`.
    type TaskRunner: ?Sized;
    /// The audio sink that the renderer renders audio to.
    type AudioRendererSink: ?Sized;
    /// The video sink that the renderer renders video to.
    type VideoRendererSink: ?Sized;

    /// Creates and returns a renderer. All methods of the created renderer,
    /// except `get_media_time`, are called on `media_task_runner`.
    /// `get_media_time` may be called on any thread. The renderer uses
    /// `audio_renderer_sink` to render audio, and `video_renderer_sink` to render
    /// video.
    fn create_renderer(
        &mut self,
        media_task_runner: Arc<Self::TaskRunner>,
        worker_task_runner: Arc<Self::TaskRunner>,
        audio_renderer_sink: Arc<Self::AudioRendererSink>,
        video_renderer_sink: Arc<Self::VideoRendererSink>,
        request_overlay_info_cb: RequestOverlayInfoCb,
        target_color_space: &ColorSpace,
    ) -> Box<Self::Renderer>;
}
