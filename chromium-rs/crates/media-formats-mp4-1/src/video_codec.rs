// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The codecs that the NAL unit helpers handle. This mirrors the part of
//! `media::VideoCodec` used by `avc.cc`, which is not part of this slice.
//! The C++ `NOTREACHED()` for any other codec cannot be reached from these
//! two variants.

/// The video codecs whose NAL units the MP4 converter handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCodec {
    /// H.264 / AVC.
    H264,
    /// H.265 / HEVC.
    Hevc,
}
