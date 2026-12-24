// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The byte ranges of an encrypted sample. This mirrors `SubsampleEntry` in
//! `media/base/subsample_entry.h`, which is not part of this slice.

/// One clear range followed by one encrypted range. A sample's subsamples
/// cover the whole sample, and the clear and encrypted bytes alternate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubsampleEntry {
    pub clear_bytes: u32,
    pub cypher_bytes: u32,
}

impl SubsampleEntry {
    /// Builds an entry with the given clear and encrypted byte counts.
    pub fn new(clear_bytes: u32, cypher_bytes: u32) -> Self {
        Self {
            clear_bytes,
            cypher_bytes,
        }
    }
}
