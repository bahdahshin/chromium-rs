// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/sample_format.h` and `media/base/sample_format.cc`.

/// `media::SampleFormat`. The values are histogrammed, so they must not change.
/// `Dtse` is the largest value ever logged (`kMaxValue`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SampleFormat {
    /// `kUnknownSampleFormat`.
    Unknown = 0,
    /// Unsigned 8-bit w/ bias of 128.
    U8 = 1,
    /// Signed 16-bit.
    S16 = 2,
    /// Signed 32-bit.
    S32 = 3,
    /// Float 32-bit.
    F32 = 4,
    /// Signed 16-bit planar.
    PlanarS16 = 5,
    /// Float 32-bit planar.
    PlanarF32 = 6,
    /// Signed 32-bit planar.
    PlanarS32 = 7,
    /// Signed 24-bit.
    S24 = 8,
    /// Compressed AC3 bitstream.
    Ac3 = 9,
    /// Compressed E-AC3 bitstream.
    Eac3 = 10,
    /// Compressed MPEG-H audio bitstream.
    MpegHAudio = 11,
    /// Unsigned 8-bit w/ bias of 128 planar.
    PlanarU8 = 12,
    /// Compressed DTS audio bitstream.
    Dts = 13,
    /// Compressed DTSX audio bitstream.
    DtsxP2 = 14,
    /// IEC-61937 encapsulated DTS audio bitstream.
    IecDts = 15,
    /// Compressed DTS Express audio bitstream.
    Dtse = 16,
}

/// `media::SampleFormat::kMaxValue`: the largest value ever logged.
pub const SAMPLE_FORMAT_MAX_VALUE: SampleFormat = SampleFormat::Dtse;

/// `media::SampleFormatToBytesPerChannel`.
pub const fn sample_format_to_bytes_per_channel(sample_format: SampleFormat) -> i32 {
    match sample_format {
        SampleFormat::Unknown => 0,
        SampleFormat::U8
        | SampleFormat::PlanarU8
        | SampleFormat::Ac3
        | SampleFormat::Eac3
        | SampleFormat::MpegHAudio
        | SampleFormat::Dts
        | SampleFormat::DtsxP2
        | SampleFormat::Dtse => 1,
        SampleFormat::S16 | SampleFormat::PlanarS16 => 2,
        SampleFormat::S24
        | SampleFormat::S32
        | SampleFormat::F32
        | SampleFormat::PlanarF32
        | SampleFormat::PlanarS32
        | SampleFormat::IecDts => 4,
    }
}

/// `media::SampleFormatToBitsPerChannel`.
pub const fn sample_format_to_bits_per_channel(sample_format: SampleFormat) -> i32 {
    sample_format_to_bytes_per_channel(sample_format) * 8
}

/// `media::SampleFormatToString`.
pub const fn sample_format_to_string(sample_format: SampleFormat) -> &'static str {
    match sample_format {
        SampleFormat::Unknown => "Unknown sample format",
        SampleFormat::U8 => "Unsigned 8-bit with bias of 128",
        SampleFormat::S16 => "Signed 16-bit",
        SampleFormat::S24 => "Signed 24-bit",
        SampleFormat::S32 => "Signed 32-bit",
        SampleFormat::F32 => "Float 32-bit",
        SampleFormat::PlanarU8 => "Unsigned 8-bit with bias of 128 planar",
        SampleFormat::PlanarS16 => "Signed 16-bit planar",
        SampleFormat::PlanarF32 => "Float 32-bit planar",
        SampleFormat::PlanarS32 => "Signed 32-bit planar",
        SampleFormat::Ac3 => "Compressed AC3 bitstream",
        SampleFormat::Eac3 => "Compressed E-AC3 bitstream",
        SampleFormat::MpegHAudio => "Compressed MPEG-H audio bitstream",
        SampleFormat::Dts => "Compressed DTS bitstream",
        SampleFormat::DtsxP2 => "Compressed DTSXP2 bitstream",
        SampleFormat::IecDts => "IEC-61937 encapsulated DTS bitstream",
        SampleFormat::Dtse => "Compressed DTS Express bitstream",
    }
}

/// `media::IsPlanar`.
pub const fn is_planar(sample_format: SampleFormat) -> bool {
    matches!(
        sample_format,
        SampleFormat::PlanarU8
            | SampleFormat::PlanarS16
            | SampleFormat::PlanarF32
            | SampleFormat::PlanarS32
    )
}

/// `media::IsInterleaved`.
pub const fn is_interleaved(sample_format: SampleFormat) -> bool {
    matches!(
        sample_format,
        SampleFormat::U8
            | SampleFormat::S16
            | SampleFormat::S24
            | SampleFormat::S32
            | SampleFormat::F32
    )
}

/// `media::IsBitstream`.
///
/// If on-device decoding is required, the sample format is `S16`, which is not
/// a bitstream. Bitstream passthrough uses the bitstream formats.
pub const fn is_bitstream(sample_format: SampleFormat) -> bool {
    matches!(
        sample_format,
        SampleFormat::Ac3
            | SampleFormat::Eac3
            | SampleFormat::MpegHAudio
            | SampleFormat::Dts
            | SampleFormat::DtsxP2
            | SampleFormat::IecDts
            | SampleFormat::Dtse
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [SampleFormat; 17] = [
        SampleFormat::Unknown,
        SampleFormat::U8,
        SampleFormat::S16,
        SampleFormat::S32,
        SampleFormat::F32,
        SampleFormat::PlanarS16,
        SampleFormat::PlanarF32,
        SampleFormat::PlanarS32,
        SampleFormat::S24,
        SampleFormat::Ac3,
        SampleFormat::Eac3,
        SampleFormat::MpegHAudio,
        SampleFormat::PlanarU8,
        SampleFormat::Dts,
        SampleFormat::DtsxP2,
        SampleFormat::IecDts,
        SampleFormat::Dtse,
    ];

    #[test]
    fn mutually_exclusive_format_properties() {
        for format in ALL.iter().copied().filter(|&f| f != SampleFormat::Unknown) {
            let true_count = [
                is_planar(format),
                is_interleaved(format),
                is_bitstream(format),
            ]
            .iter()
            .filter(|&&b| b)
            .count();
            assert_eq!(1, true_count, "{}", sample_format_to_string(format));
        }
        assert!(!is_planar(SampleFormat::Unknown));
        assert!(!is_interleaved(SampleFormat::Unknown));
        assert!(!is_bitstream(SampleFormat::Unknown));
    }

    #[test]
    fn format_classification() {
        for format in [
            SampleFormat::U8,
            SampleFormat::S16,
            SampleFormat::S24,
            SampleFormat::S32,
            SampleFormat::F32,
        ] {
            assert!(is_interleaved(format));
        }
        for format in [
            SampleFormat::PlanarU8,
            SampleFormat::PlanarS16,
            SampleFormat::PlanarF32,
            SampleFormat::PlanarS32,
        ] {
            assert!(is_planar(format));
        }
        for format in [
            SampleFormat::Ac3,
            SampleFormat::Eac3,
            SampleFormat::MpegHAudio,
            SampleFormat::Dts,
            SampleFormat::DtsxP2,
            SampleFormat::IecDts,
            SampleFormat::Dtse,
        ] {
            assert!(is_bitstream(format));
        }
    }

    #[test]
    fn bytes_and_bits_per_channel() {
        assert_eq!(0, sample_format_to_bytes_per_channel(SampleFormat::Unknown));
        assert_eq!(1, sample_format_to_bytes_per_channel(SampleFormat::U8));
        assert_eq!(
            2,
            sample_format_to_bytes_per_channel(SampleFormat::PlanarS16)
        );
        assert_eq!(4, sample_format_to_bytes_per_channel(SampleFormat::S24));
        assert_eq!(32, sample_format_to_bits_per_channel(SampleFormat::F32));
    }

    #[test]
    fn max_value_is_the_largest_value() {
        let largest = ALL.iter().map(|&f| f as i32).max();
        assert_eq!(Some(SAMPLE_FORMAT_MAX_VALUE as i32), largest);
    }
}
