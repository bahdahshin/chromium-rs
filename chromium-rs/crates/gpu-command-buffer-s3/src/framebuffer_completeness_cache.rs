// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/framebuffer_completeness_cache.h` and `.cc`, in
//! `gpu::gles2`.

use std::collections::HashSet;

/// `gpu::gles2::FramebufferCompletenessCache`: the framebuffer format
/// signatures that the GL driver reports as complete. The C++ `std::string`
/// signatures may hold any bytes, so they are byte slices.
#[derive(Debug, Default)]
pub struct FramebufferCompletenessCache {
    cache: HashSet<Vec<u8>>,
}

impl FramebufferCompletenessCache {
    /// `FramebufferCompletenessCache()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `IsComplete(signature)`.
    pub fn is_complete(&self, signature: &[u8]) -> bool {
        self.cache.contains(signature)
    }

    /// `SetComplete(signature)`.
    pub fn set_complete(&mut self, signature: &[u8]) {
        self.cache.insert(signature.to_vec());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_check_signatures() {
        let mut cache = FramebufferCompletenessCache::new();
        assert!(!cache.is_complete(b"rgba8"));
        cache.set_complete(b"rgba8");
        assert!(cache.is_complete(b"rgba8"));
        assert!(!cache.is_complete(b"rgba8 "));
        // Signatures are bytes, not text.
        cache.set_complete(&[0xff, 0x00]);
        assert!(cache.is_complete(&[0xff, 0x00]));
    }
}
