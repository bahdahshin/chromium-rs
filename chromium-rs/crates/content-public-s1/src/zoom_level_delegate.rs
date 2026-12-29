// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/zoom_level_delegate.h`.

/// `content::ZoomLevelDelegate`. `HostZoomMap` is the `content::HostZoomMap`
/// of the embedder, which is not in this slice.
pub trait ZoomLevelDelegate {
    type HostZoomMap: ?Sized;

    /// `InitHostZoomMap`.
    fn init_host_zoom_map(&self, host_zoom_map: &Self::HostZoomMap);
}
