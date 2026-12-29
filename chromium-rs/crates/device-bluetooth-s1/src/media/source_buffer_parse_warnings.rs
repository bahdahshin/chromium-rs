// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/filters/source_buffer_parse_warnings.h`.

use std::rc::Rc;

/// `media::SourceBufferParseWarning`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceBufferParseWarning {
    /// Reported up to once per track.
    KeyframeTimeGreaterThanDependant,
    /// Reported up to once per SourceBuffer.
    MuxedSequenceMode,
    GroupEndTimestampDecreaseWithinMediaSegment,
}

/// `media::SourceBufferParseWarningCB`: a repeating callback, which is `Rc<dyn Fn>` here.
pub type SourceBufferParseWarningCb = Rc<dyn Fn(SourceBufferParseWarning)>;
