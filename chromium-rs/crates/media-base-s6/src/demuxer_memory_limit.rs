// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the constants of `media/base/demuxer_memory_limit.h`.
//!
//! The functions in the header are defined in `demuxer_memory_limit.cc`,
//! which is not in this slice. They are not ported here.
//!
//! The C++ `base::ByteSize` is a `usize` of bytes here. The Android-only
//! constants are not ported.

/// `base::MiB(n)`: `n` mebibytes, in bytes.
const fn mib(n: usize) -> usize {
    n * 1024 * 1024
}

/// The `internal` constants of the C++ header.
pub mod internal {
    use super::mib;

    /// `kDemuxerStreamAudioMemoryLimitDefault`: 12 MiB.
    pub const DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_DEFAULT: usize = mib(12);
    /// `kDemuxerStreamAudioMemoryLimitMedium`: 5 MiB.
    pub const DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM: usize = mib(5);
    /// `kDemuxerStreamAudioMemoryLimitLow`: 2 MiB.
    pub const DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW: usize = mib(2);
    /// `kDemuxerStreamVideoMemoryLimitDefault`: 150 MiB.
    pub const DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_DEFAULT: usize = mib(150);
    /// `kDemuxerStreamVideoMemoryLimitMedium`: 80 MiB.
    pub const DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_MEDIUM: usize = mib(80);
    /// `kDemuxerStreamVideoMemoryLimitLow`: 30 MiB.
    pub const DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW: usize = mib(30);
}
