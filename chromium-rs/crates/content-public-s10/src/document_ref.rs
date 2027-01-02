// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/document_ref.h` and `.cc`.

use std::rc::{Rc, Weak};

use content_public_s7::stand_ins::RenderFrameHost;

/// `content::DocumentRef`: a copyable reference to a document. It does not keep
/// the frame alive. `base::SafeRef` is a `Weak` here, so a reference to a frame
/// that has been destroyed cannot be used.
#[derive(Clone)]
pub struct DocumentRef {
    safe_document: Weak<dyn RenderFrameHost>,
}

impl DocumentRef {
    /// The C++ constructor is private and only `RenderFrameHostImpl` calls it (it is
    /// a friend). Here it is public, since that class is not in this crate.
    pub fn new(safe_document: Weak<dyn RenderFrameHost>) -> Self {
        Self { safe_document }
    }

    /// `AsRenderFrameHost()`: the frame of the document.
    ///
    /// # Panics
    ///
    /// Panics if the frame has been destroyed, as the `base::SafeRef` of the C++
    /// does.
    pub fn as_render_frame_host(&self) -> Rc<dyn RenderFrameHost> {
        match self.safe_document.upgrade() {
            Some(frame) => frame,
            None => panic!("DocumentRef used after its RenderFrameHost was destroyed"),
        }
    }
}
