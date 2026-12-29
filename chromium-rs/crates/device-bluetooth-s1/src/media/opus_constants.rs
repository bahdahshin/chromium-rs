// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/common/opus_constants.h` and `.cc`.

/// `kOpusDefaultSampleRate`.
pub const OPUS_DEFAULT_SAMPLE_RATE: i32 = 48000;

/// `OPUS_MAX_CHANNELS_WITH_DEFAULT_LAYOUT`.
pub const OPUS_MAX_CHANNELS_WITH_DEFAULT_LAYOUT: u8 = 2;
/// `OPUS_MAX_VORBIS_CHANNELS`.
pub const OPUS_MAX_VORBIS_CHANNELS: u8 = 8;
/// `OPUS_CHANNEL_MAPPING_FAMILY_DEFAULT`.
pub const OPUS_CHANNEL_MAPPING_FAMILY_DEFAULT: u8 = 0;
/// `OPUS_CHANNEL_MAPPING_FAMILY_VORBIS`.
pub const OPUS_CHANNEL_MAPPING_FAMILY_VORBIS: u8 = 1;
/// `OPUS_CHANNEL_MAPPING_FAMILY_AMBISONICS`.
pub const OPUS_CHANNEL_MAPPING_FAMILY_AMBISONICS: u8 = 2;
/// `OPUS_CHANNEL_MAPPING_FAMILY_UNDEFINED`.
pub const OPUS_CHANNEL_MAPPING_FAMILY_UNDEFINED: u8 = 255;
/// `OPUS_EXTRADATA_SIZE`.
pub const OPUS_EXTRADATA_SIZE: u8 = 19;
/// `OPUS_EXTRADATA_LABEL_OFFSET`.
pub const OPUS_EXTRADATA_LABEL_OFFSET: u8 = 0;
/// `OPUS_EXTRADATA_VERSION_OFFSET`.
pub const OPUS_EXTRADATA_VERSION_OFFSET: u8 = 8;
/// `OPUS_EXTRADATA_CHANNELS_OFFSET`.
pub const OPUS_EXTRADATA_CHANNELS_OFFSET: u8 = 9;
/// `OPUS_EXTRADATA_SKIP_SAMPLES_OFFSET`.
pub const OPUS_EXTRADATA_SKIP_SAMPLES_OFFSET: u8 = 10;
/// `OPUS_EXTRADATA_SAMPLE_RATE_OFFSET`.
pub const OPUS_EXTRADATA_SAMPLE_RATE_OFFSET: u8 = 12;
/// `OPUS_EXTRADATA_GAIN_OFFSET`.
pub const OPUS_EXTRADATA_GAIN_OFFSET: u8 = 16;
/// `OPUS_EXTRADATA_CHANNEL_MAPPING_OFFSET`.
pub const OPUS_EXTRADATA_CHANNEL_MAPPING_OFFSET: u8 = 18;
/// `OPUS_EXTRADATA_NUM_STREAMS_OFFSET`.
pub const OPUS_EXTRADATA_NUM_STREAMS_OFFSET: u8 = OPUS_EXTRADATA_SIZE;
/// `OPUS_EXTRADATA_NUM_COUPLED_OFFSET`.
pub const OPUS_EXTRADATA_NUM_COUPLED_OFFSET: u8 = OPUS_EXTRADATA_NUM_STREAMS_OFFSET + 1;
/// `OPUS_EXTRADATA_STREAM_MAP_OFFSET`.
pub const OPUS_EXTRADATA_STREAM_MAP_OFFSET: u8 = OPUS_EXTRADATA_NUM_STREAMS_OFFSET + 2;

// The static_asserts of opus_constants.cc.
const _: () = assert!(OPUS_EXTRADATA_VERSION_OFFSET < OPUS_EXTRADATA_SIZE);
const _: () = assert!(OPUS_EXTRADATA_CHANNELS_OFFSET < OPUS_EXTRADATA_SIZE);
const _: () = assert!(OPUS_EXTRADATA_SKIP_SAMPLES_OFFSET < OPUS_EXTRADATA_SIZE);
const _: () = assert!(OPUS_EXTRADATA_SAMPLE_RATE_OFFSET < OPUS_EXTRADATA_SIZE);
const _: () = assert!(OPUS_EXTRADATA_GAIN_OFFSET < OPUS_EXTRADATA_SIZE);
const _: () = assert!(OPUS_EXTRADATA_CHANNEL_MAPPING_OFFSET < OPUS_EXTRADATA_SIZE);

/// The Vorbis channel order of each channel count, 1 to 8. Row `n - 1` holds
/// the `n` offsets.
const VORBIS_TO_CHROMIUM_CHANNEL_LAYOUT_OFFSETS: [&[u8]; 8] = [
    &[0],
    &[0, 1],
    &[0, 2, 1],
    &[0, 1, 2, 3],
    &[0, 2, 1, 3, 4],
    &[0, 2, 1, 5, 3, 4],
    &[0, 2, 1, 6, 5, 3, 4],
    &[0, 2, 1, 7, 5, 6, 3, 4],
];

/// `GetVorbisToChromiumChannelLayoutOffsets(channels)`. The C++ CHECKs that
/// `channels` is 1 to 8. Here any other count gives `None`.
pub fn get_vorbis_to_chromium_channel_layout_offsets(channels: usize) -> Option<&'static [u8]> {
    let row = channels.checked_sub(1)?;
    VORBIS_TO_CHROMIUM_CHANNEL_LAYOUT_OFFSETS.get(row).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vorbis_channel_layout_offsets() {
        assert_eq!(
            get_vorbis_to_chromium_channel_layout_offsets(1),
            Some(&[0u8][..])
        );
        assert_eq!(
            get_vorbis_to_chromium_channel_layout_offsets(2),
            Some(&[0u8, 1][..])
        );
        assert_eq!(
            get_vorbis_to_chromium_channel_layout_offsets(8),
            Some(&[0u8, 2, 1, 7, 5, 6, 3, 4][..])
        );
        assert_eq!(get_vorbis_to_chromium_channel_layout_offsets(0), None);
        assert_eq!(get_vorbis_to_chromium_channel_layout_offsets(9), None);
    }

    #[test]
    fn offsets_are_consistent() {
        assert_eq!(OPUS_EXTRADATA_NUM_COUPLED_OFFSET, 20);
        assert_eq!(OPUS_EXTRADATA_STREAM_MAP_OFFSET, 21);
        assert_eq!(OPUS_DEFAULT_SAMPLE_RATE, 48000);
    }
}
