// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/services/readaloud/word_timing.h`.

use chromium_base::time::TimeDelta;

/// `readaloud::WordTiming`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WordTiming {
    /// Start time offset relative to the segment start.
    pub start_time: TimeDelta,
    /// End time offset relative to the segment start.
    pub end_time: TimeDelta,
    /// Absolute character offset in the document text where the word begins.
    pub start_character_offset: u32,
    /// Absolute character offset in the document text where the word ends
    /// (exclusive).
    pub end_character_offset: u32,
}
