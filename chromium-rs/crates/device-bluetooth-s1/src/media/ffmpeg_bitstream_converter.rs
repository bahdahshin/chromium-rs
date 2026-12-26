// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/filters/ffmpeg_bitstream_converter.h`.

/// `media::FFmpegBitstreamConverter`: rewrites the packets of one codec. The
/// packet type is `P`, which is `AVPacket` in C++. FFmpeg is not in this slice,
/// so the packet type is a parameter.
pub trait FFmpegBitstreamConverter<P: ?Sized> {
    /// `ConvertPacket(packet)`: `false` when the conversion fails.
    fn convert_packet(&mut self, packet: &mut P) -> bool;
}
