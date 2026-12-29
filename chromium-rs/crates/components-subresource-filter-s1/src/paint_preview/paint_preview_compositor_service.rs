// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/public/paint_preview_compositor_service.h`.
//!
//! The C++ `unique_ptr` with a task runner deleter is a `Box`, since the task
//! runner is not ported.

use super::paint_preview_compositor_client::PaintPreviewCompositorClient;

/// An instance of a paint preview compositor utility process service. Its
/// lifetime is tied to that of the utility process: when the service is dropped,
/// the process exits soon after. If the process is killed, or disconnected through
/// mojo, that is not necessarily the case.
pub trait PaintPreviewCompositorService {
    /// Creates a compositor for this service. `connected_closure` runs once the
    /// compositor has started.
    fn create_compositor(
        &mut self,
        connected_closure: Box<dyn FnOnce()>,
    ) -> Box<dyn PaintPreviewCompositorClient>;

    /// Whether there are any active clients. Killing the service is safe when
    /// there are none, since it drops no messages.
    fn has_active_clients(&self) -> bool;

    /// Sets the disconnect handler of this service.
    fn set_disconnect_handler(&mut self, disconnect_handler: Box<dyn FnOnce()>);
}
