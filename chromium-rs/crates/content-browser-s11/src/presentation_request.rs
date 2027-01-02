// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/presentation_request.h` and `.cc`.

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::PresentationRequest`: a request to start a presentation.
#[derive(Clone, Debug, PartialEq)]
pub struct PresentationRequest {
    /// ID of RenderFrameHost that initiated the request.
    pub render_frame_host_id: GlobalRenderFrameHostId,
    /// URLs of presentation.
    pub presentation_urls: Vec<GURL>,
    /// Origin of frame from which the request was initiated.
    pub frame_origin: Origin,
}

impl PresentationRequest {
    /// The C++ constructor. The fields are copied.
    pub fn new(
        render_frame_host_id: GlobalRenderFrameHostId,
        presentation_urls: Vec<GURL>,
        frame_origin: Origin,
    ) -> Self {
        Self {
            render_frame_host_id,
            presentation_urls,
            frame_origin,
        }
    }
}
