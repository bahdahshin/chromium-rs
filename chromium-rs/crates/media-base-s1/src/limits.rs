// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/limits.h`.
//!
//! The constants are those of the Linux build. The `chromeos` feature gives
//! the ChromeOS (`USE_CRAS`) audio buffer sizes. The Apple branch is not
//! ported.

/// `media::limits::kMaxDimension`.
pub const MAX_DIMENSION: i32 = (1 << 15) - 1;

/// `media::limits::kMaxCanvas`.
pub const MAX_CANVAS: i32 = (1 << 29) - 1;

/// `media::limits::kMaxVideoFrames`.
pub const MAX_VIDEO_FRAMES: i32 = 4;

/// `media::limits::kMaxSampleRate`.
pub const MAX_SAMPLE_RATE: i32 = 768_000;
/// `media::limits::kMinSampleRate`.
pub const MIN_SAMPLE_RATE: i32 = 3_000;
/// `media::limits::kMaxChannels`.
pub const MAX_CHANNELS: i32 = 32;
/// `media::limits::kAbsoluteMaxChannels`.
pub const ABSOLUTE_MAX_CHANNELS: i32 = 1024;
/// `media::limits::kMaxBytesPerSample`.
pub const MAX_BYTES_PER_SAMPLE: i32 = 4;
/// `media::limits::kMaxBitsPerSample`.
pub const MAX_BITS_PER_SAMPLE: i32 = MAX_BYTES_PER_SAMPLE * 8;
/// `media::limits::kMaxSamplesPerPacket`.
pub const MAX_SAMPLES_PER_PACKET: i32 = MAX_SAMPLE_RATE;
/// `media::limits::kMaxPacketSizeInBytes`.
pub const MAX_PACKET_SIZE_IN_BYTES: i32 =
    MAX_BYTES_PER_SAMPLE * MAX_CHANNELS * MAX_SAMPLES_PER_PACKET;

/// `media::limits::kMaxFramesPerSecond`.
pub const MAX_FRAMES_PER_SECOND: i32 = 1_000;

/// `media::limits::kMinimumElapsedWatchTimeSecs`.
pub const MINIMUM_ELAPSED_WATCH_TIME_SECS: i32 = 7;

/// `media::limits::kMinCertificateLength`.
pub const MIN_CERTIFICATE_LENGTH: i32 = 128;
/// `media::limits::kMaxCertificateLength`.
pub const MAX_CERTIFICATE_LENGTH: i32 = 16 * 1024;
/// `media::limits::kMaxSessionIdLength`.
pub const MAX_SESSION_ID_LENGTH: i32 = 512;
/// `media::limits::kMinKeyIdLength`.
pub const MIN_KEY_ID_LENGTH: i32 = 1;
/// `media::limits::kMaxKeyIdLength`.
pub const MAX_KEY_ID_LENGTH: i32 = 512;
/// `media::limits::kMaxKeyIds`.
pub const MAX_KEY_IDS: i32 = 128;
/// `media::limits::kMaxInitDataLength`: 64 KB.
pub const MAX_INIT_DATA_LENGTH: i32 = 64 * 1024;
/// `media::limits::kMaxSessionResponseLength`: 64 KB.
pub const MAX_SESSION_RESPONSE_LENGTH: i32 = 64 * 1024;
/// `media::limits::kMaxKeySystemLength`.
pub const MAX_KEY_SYSTEM_LENGTH: i32 = 256;

/// `media::limits::kMaxSubsamplesPerBuffer`.
pub const MAX_SUBSAMPLES_PER_BUFFER: i32 = 65_535;

/// `media::limits::kMinAudioBufferSize`, the `USE_CRAS` value. Only ChromeOS
/// builds define it.
#[cfg(feature = "chromeos")]
pub const MIN_AUDIO_BUFFER_SIZE: i32 = 256;
/// `media::limits::kMaxAudioBufferSize`, the `USE_CRAS` value.
#[cfg(feature = "chromeos")]
pub const MAX_AUDIO_BUFFER_SIZE: i32 = 8192;

/// `media::limits::kMinWebAudioBufferSize`.
pub const MIN_WEB_AUDIO_BUFFER_SIZE: i32 = 128;
/// `media::limits::kMaxWebAudioBufferSize`.
pub const MAX_WEB_AUDIO_BUFFER_SIZE: i32 = 8192;

/// `media::limits::kMinVideoDecodeThreads`.
pub const MIN_VIDEO_DECODE_THREADS: i32 = 2;
/// `media::limits::kMaxVideoDecodeThreads`: matches ffmpeg's MAX_AUTO_THREADS.
pub const MAX_VIDEO_DECODE_THREADS: i32 = 16;

/// `media::limits::kFFmpegBufferAddressAlignment`: 64 on x86, 32 elsewhere.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub const FFMPEG_BUFFER_ADDRESS_ALIGNMENT: u32 = 64;
/// `media::limits::kFFmpegBufferAddressAlignment`: 64 on x86, 32 elsewhere.
#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
pub const FFMPEG_BUFFER_ADDRESS_ALIGNMENT: u32 = 32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_limits() {
        assert_eq!(MAX_BITS_PER_SAMPLE, 32);
        assert_eq!(MAX_SAMPLES_PER_PACKET, 768_000);
        assert_eq!(MAX_PACKET_SIZE_IN_BYTES, 4 * 32 * 768_000);
    }
}
