// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/lobster/lobster_image_candidate.h` and `.cc`.

/// `ash::LobsterImageCandidate`: one generated image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobsterImageCandidate {
    pub id: u32,
    /// The image bytes. They are binary, so they are not text.
    pub image_bytes: Vec<u8>,
    pub seed: u32,
    pub user_query: String,
    /// When the Query Rewritten feature is enabled, the server returns this.
    /// Otherwise, it is the same as `user_query`.
    pub rewritten_query: String,
}

impl LobsterImageCandidate {
    pub fn new(
        id: u32,
        image_bytes: Vec<u8>,
        seed: u32,
        user_query: String,
        rewritten_query: String,
    ) -> Self {
        Self {
            id,
            image_bytes,
            seed,
            user_query,
            rewritten_query,
        }
    }
}
