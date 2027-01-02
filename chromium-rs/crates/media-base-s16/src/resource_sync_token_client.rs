// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gfx/resource_sync_token_client.h` and `.cc`.
//!
//! `ResourceSyncTokenClient` handles the sync tokens of a resource that is
//! returned in a `viz::ReleaseCallback`. It waits and generates as few sync
//! tokens as it can.

use gpu_command_buffer_client_s1::sync_token::{SyncToken, GL_SYNC_TOKEN_SIZE_CHROMIUM};
use gpu_command_buffer_s1::interface_base::InterfaceBase;
use media_base_s7::video_frame::SyncTokenClient;

/// The bytes of a sync token, as the GL interface passes them (`GLbyte`).
fn to_gl_bytes(bytes: [u8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) -> [i8; GL_SYNC_TOKEN_SIZE_CHROMIUM] {
    bytes.map(|byte| byte as i8)
}

/// The inverse of [`to_gl_bytes`].
fn from_gl_bytes(bytes: &[i8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) -> [u8; GL_SYNC_TOKEN_SIZE_CHROMIUM] {
    bytes.map(|byte| byte as u8)
}

/// A `SyncTokenClient` specialized in handling sync tokens provided for resource
/// return during a `viz::ReleaseCallback`. It attempts to minimize the number
/// of waits and new sync tokens generated.
pub struct ResourceSyncTokenClient<'a> {
    ib: &'a dyn InterfaceBase,
    // The sync token that the underlying frame had when the resource was
    // imported and the release callback was bound.
    old_frame_release_token: SyncToken,
    // The sync token that the plane release callback was called with. Never
    // null, unless it has been adopted in a wait.
    new_plane_release_token: SyncToken,
}

impl<'a> ResourceSyncTokenClient<'a> {
    /// `old_frame_release_token` is the sync token that the underlying frame
    /// had when the resource was imported. `new_plane_release_token` is the
    /// sync token the plane release callback was called with. It must not be
    /// null.
    ///
    /// # Panics
    ///
    /// Panics when `new_plane_release_token` has no data, as the C++ DCHECK
    /// does.
    pub fn new(
        ib: &'a dyn InterfaceBase,
        old_frame_release_token: SyncToken,
        new_plane_release_token: SyncToken,
    ) -> Self {
        assert!(new_plane_release_token.has_data());
        Self {
            ib,
            old_frame_release_token,
            new_plane_release_token,
        }
    }
}

impl SyncTokenClient for ResourceSyncTokenClient<'_> {
    fn generate_sync_token(&mut self, sync_token: &mut SyncToken) {
        if self.new_plane_release_token.has_data() {
            *sync_token = self.new_plane_release_token;
            return;
        }

        let mut bytes = [0i8; GL_SYNC_TOKEN_SIZE_CHROMIUM];
        self.ib.gen_sync_token_chromium(&mut bytes);
        // The GL interface writes a token of the client. A token whose bytes do
        // not parse is left out, so `sync_token` keeps its old value.
        sync_token.set_data(&from_gl_bytes(&bytes));
    }

    fn wait_sync_token(&mut self, sync_token: &SyncToken) {
        // This function isn't called if `sync_token` is null.
        assert!(sync_token.has_data());

        // Do nothing if `sync_token` matches the one we're injecting. It can end
        // up matching since we can get the same sync token back for each plane
        // in the frame, yet we only have a single per-frame release token.
        if self.new_plane_release_token == *sync_token {
            return;
        }

        // If the frame's release token is the same as it was when the resource
        // was imported by viz, we can adopt `new_plane_release_token` without
        // waiting, since it is guaranteed to be later in sequence.
        if self.old_frame_release_token == *sync_token {
            return;
        }

        // Otherwise wait on the old one and the new one, and generate an even
        // newer one during the `generate_sync_token` call.
        self.ib
            .wait_sync_token_chromium(&to_gl_bytes(sync_token.get_const_data()));
        self.ib
            .wait_sync_token_chromium(&to_gl_bytes(self.new_plane_release_token.get_const_data()));
        self.new_plane_release_token.clear();
    }
}

#[cfg(test)]
#[path = "resource_sync_token_client_tests.rs"]
mod tests;
