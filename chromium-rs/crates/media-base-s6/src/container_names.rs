// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/container_names.h`. The header has only types.
//!
//! `DetermineContainer` is declared in the header but defined in
//! `container_names.cc`, which is not in this slice. It is not ported here,
//! and neither is the test that checks it.

/// `media::container_names::MediaContainerName`. The values are the C++ values,
/// in the same order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MediaContainerName {
    /// Unknown.
    #[default]
    ContainerUnknown,
    /// AAC (Advanced Audio Coding).
    ContainerAAC,
    /// AC-3.
    ContainerAC3,
    /// AIFF (Audio Interchange File Format).
    ContainerAIFF,
    /// AMR (Adaptive Multi-Rate Audio).
    ContainerAMR,
    /// APE (Monkey's Audio).
    ContainerAPE,
    /// ASF (Advanced / Active Streaming Format).
    ContainerASF,
    /// SSA (SubStation Alpha) subtitle.
    ContainerASS,
    /// AVI (Audio Video Interleaved).
    ContainerAVI,
    /// Bink.
    ContainerBink,
    /// CAF (Apple Core Audio Format).
    ContainerCAF,
    /// DTS.
    ContainerDTS,
    /// DTS-HD.
    ContainerDTSHD,
    /// DV (Digital Video).
    ContainerDV,
    /// DXA.
    ContainerDXA,
    /// Enhanced AC-3.
    ContainerEAC3,
    /// FLAC (Free Lossless Audio Codec).
    ContainerFLAC,
    /// FLV (Flash Video).
    ContainerFLV,
    /// GSM (Global System for Mobile Audio).
    ContainerGSM,
    /// H.261.
    ContainerH261,
    /// H.263.
    ContainerH263,
    /// H.264.
    ContainerH264,
    /// HLS (Apple HTTP Live Streaming PlayList).
    ContainerHLS,
    /// Berkeley/IRCAM/CARL Sound Format.
    ContainerIRCAM,
    /// MJPEG video.
    ContainerMJPEG,
    /// QuickTime / MOV / MPEG4.
    ContainerMOV,
    /// MP3 (MPEG audio layer 2/3).
    ContainerMP3,
    /// MPEG-2 Program Stream.
    ContainerMPEG2PS,
    /// MPEG-2 Transport Stream.
    ContainerMPEG2TS,
    /// MPEG-4 Bitstream.
    ContainerMPEG4BS,
    /// Ogg.
    ContainerOgg,
    /// RM (RealMedia).
    ContainerRM,
    /// SRT (SubRip subtitle).
    ContainerSRT,
    /// SWF (ShockWave Flash).
    ContainerSWF,
    /// VC-1.
    ContainerVC1,
    /// WAV / WAVE (Waveform Audio).
    ContainerWAV,
    /// Matroska / WebM.
    ContainerWEBM,
    /// WTV (Windows Television).
    ContainerWTV,
    /// DASH (MPEG-DASH).
    ContainerDASH,
    /// SmoothStreaming.
    ContainerSmoothStream,
}

impl MediaContainerName {
    /// The C++ `kMaxValue`, which is the last value.
    pub const MAX_VALUE: Self = Self::ContainerSmoothStream;
}

/// `kMinimumContainerSize`: the number of bytes that a container check needs.
pub const MINIMUM_CONTAINER_SIZE: usize = 12;
