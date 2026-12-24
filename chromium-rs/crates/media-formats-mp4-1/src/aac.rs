// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! AAC configuration from the `esds` box (ISO/IEC 14496-3 AudioSpecificConfig).
//! Port of `media/formats/mp4/aac.{h,cc}`.

use crate::bit_reader::BitReader;
use crate::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use crate::media_log::MediaLog;

/// The audio object type that marks xHE-AAC (USAC). It cannot be written in
/// the two-bit ADTS profile field.
pub const XHE_AAC_TYPE: u8 = 42;

/// `ADTSHeaderMinSize` from `media/formats/mpeg/adts_constants.h`, which is
/// not part of this slice.
const ADTS_HEADER_MIN_SIZE: usize = 7;

/// `kADTSFrequencyTable` from `media/formats/mpeg/adts_constants.h`.
const ADTS_FREQUENCY_TABLE: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

/// `kADTSChannelLayoutTable` from `media/formats/mpeg/adts_constants.h`.
const ADTS_CHANNEL_LAYOUT_TABLE: [ChannelLayout; 8] = [
    ChannelLayout::None,
    ChannelLayout::Mono,
    ChannelLayout::Stereo,
    ChannelLayout::Surround,
    ChannelLayout::FourZero,
    ChannelLayout::FiveZeroBack,
    ChannelLayout::FiveOneBack,
    ChannelLayout::SevenOne,
];

/// The audio codec profile. Only the xHE-AAC case is set by this parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCodecProfile {
    /// `AudioCodecProfile::kUnknown`.
    Unknown,
    /// `AudioCodecProfile::kXHE_AAC`.
    XheAac,
}

/// Parses the AAC information in the decoder specific information of an
/// `esds` box.
#[derive(Clone, Debug)]
pub struct Aac {
    profile: u8,
    frequency_index: u8,
    channel_config: u8,
    codec_specific_data: Vec<u8>,
    frequency: u32,
    extension_frequency: u32,
    channel_layout: ChannelLayout,
}

impl Default for Aac {
    fn default() -> Self {
        Self {
            profile: 0,
            frequency_index: 0,
            channel_config: 0,
            codec_specific_data: Vec::new(),
            frequency: 0,
            extension_frequency: 0,
            channel_layout: ChannelLayout::Unsupported,
        }
    }
}

/// Returns `false` from the enclosing function when the expression is `None`.
/// Otherwise the macro gives the value. Mirrors the C++ `RCHECK` on a read.
macro_rules! take {
    ($e:expr) => {
        match $e {
            Some(value) => value,
            None => return false,
        }
    };
}

impl Aac {
    /// Creates a parser with no configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses the AudioSpecificConfig in `data`. Returns `false` when the
    /// config is too short, malformed, or uses a profile, frequency index or
    /// channel configuration this parser does not support. Errors are sent to
    /// `media_log`.
    ///
    /// The fields are updated as they are read, so after a failed parse some
    /// of them can hold new values. The C++ does the same.
    pub fn parse(&mut self, data: &[u8], media_log: &dyn MediaLog) -> bool {
        self.codec_specific_data = data.to_vec();

        if data.is_empty() {
            return false;
        }

        let mut reader = BitReader::new(data);
        let mut extension_type: u8 = 0;
        let mut ps_present = false;
        let mut extension_frequency_index: u8 = 0xff;

        self.frequency = 0;
        self.extension_frequency = 0;

        // Parsing below is a partial implementation of ISO 14496-3:2009 that
        // covers profiles in range of [1, 4] as well as SBR (5) and PS (29)
        // extensions.

        // Read base configuration.
        self.profile = take!(reader.read_u8(5));

        // Signals that we need more than 5 bits for profile.
        if self.profile == 31 {
            let tmp = take!(reader.read_u8(6));
            self.profile = 32 + tmp;
        }

        self.frequency_index = take!(reader.read_u8(4));
        if self.frequency_index == 0xf {
            self.frequency = take!(reader.read_u32(24));
        }
        self.channel_config = take!(reader.read_u8(4));

        // Read extension configuration for explicitly signaled HE-AAC profiles
        // 5 = HEv1 (Spectral Band Replication), 29 = HEv2 (Parametric Stereo).
        if self.profile == 5 || self.profile == 29 {
            ps_present = self.profile == 29;
            extension_type = 5;
            extension_frequency_index = take!(reader.read_u8(4));
            if extension_frequency_index == 0xf {
                self.extension_frequency = take!(reader.read_u32(24));
            }
            // With HE extensions now known, determine underlying profile.
            self.profile = take!(reader.read_u8(5));
        }

        // Parsing not implemented for profiles outside this range, so error
        // out. Values of 5 (HE-AACv1) and 29 (HE-AACv2) are parsed above, and
        // the value of profile must now be the underlying profile.
        // 1 = AAC main, 2 = AAC LC, 3 = AAC SSR, 4 = AAC LTP.
        if !(1..=4).contains(&self.profile) && self.profile != XHE_AAC_TYPE {
            media_log.error(&format!(
                "Audio codec(mp4a.40.{}) is not supported.",
                self.profile
            ));
            return false;
        }

        if !self.skip_decoder_ga_specific_config(&mut reader) {
            return false;
        }

        // Read extension configuration again.
        // Note: The check for 16 available bits comes from the AAC spec.
        if extension_type != 5 && reader.bits_available() >= 16 {
            // A read failure here is not an error in the C++, so it is only
            // checked against the expected value.
            if reader.read_u16(11) == Some(0x2b7) && reader.read_u8(5) == Some(5) {
                let sbr_present_flag = take!(reader.read_u8(1));
                if sbr_present_flag != 0 {
                    extension_frequency_index = take!(reader.read_u8(4));
                    if extension_frequency_index == 0xf {
                        self.extension_frequency = take!(reader.read_u32(24));
                    }

                    // Note: The check for 12 available bits comes from the AAC
                    // spec.
                    if reader.bits_available() >= 12 {
                        let sync_extension_type = take!(reader.read_u16(11));
                        if sync_extension_type == 0x548 {
                            let ps_present_flag = take!(reader.read_u8(1));
                            ps_present = ps_present_flag != 0;
                        }
                    }
                }
            }
        }

        if self.frequency == 0 {
            let Some(&frequency) = ADTS_FREQUENCY_TABLE.get(usize::from(self.frequency_index))
            else {
                media_log.error(&format!(
                    "Sampling Frequency Index(0x{:x}) is not supported. Please see ISO \
                     14496-3:2009 Table 1.18 for supported Sampling Frequencies.",
                    self.frequency_index
                ));
                return false;
            };
            self.frequency = frequency;
        }

        if self.extension_frequency == 0 && extension_frequency_index != 0xff {
            let Some(&frequency) = ADTS_FREQUENCY_TABLE.get(usize::from(extension_frequency_index))
            else {
                media_log.error(&format!(
                    "Extension Sampling Frequency Index(0x{extension_frequency_index:x}) is not \
                     supported. Please see ISO 14496-3:2009 Table 1.18 for supported Sampling \
                     Frequencies."
                ));
                return false;
            };
            self.extension_frequency = frequency;
        }

        // When Parametric Stereo is on, mono will be played as stereo.
        if ps_present && self.channel_config == 1 {
            self.channel_layout = ChannelLayout::Stereo;
        } else {
            let Some(&layout) = ADTS_CHANNEL_LAYOUT_TABLE.get(usize::from(self.channel_config))
            else {
                media_log.error(&format!(
                    "Channel Configuration({}) is not supported. Please see ISO \
                     14496-3:2009 Table 1.19 for supported Channel Configurations.",
                    self.channel_config
                ));
                return false;
            };
            self.channel_layout = layout;
        }

        true
    }

    /// The output sample rate for the stream. `sbr_in_mimetype` is true when
    /// the codecs parameter says SBR is in use (`mp4a.40.5`).
    pub fn output_samples_per_second(&self, sbr_in_mimetype: bool) -> i32 {
        // The frequencies are at most 24 bits, so they fit in an `i32`.
        if self.extension_frequency > 0 {
            return self.extension_frequency as i32;
        }

        if !sbr_in_mimetype {
            return self.frequency as i32;
        }

        // The following code is written according to ISO 14496-3:2009 Table
        // 1.11 and Table 1.25. (Table 1.11 refers to the capping to 48000,
        // Table 1.25 refers to SBR doubling the AAC sample rate.)
        // The C++ notes that the cap could be raised to 96 kHz for Level 5
        // content. That is not done here either.
        self.frequency.saturating_mul(2).min(48000) as i32
    }

    /// The channel layout for the stream. `sbr_in_mimetype` is as for
    /// [`Aac::output_samples_per_second`].
    pub fn channel_layout(&self, sbr_in_mimetype: bool) -> ChannelLayoutConfig {
        // Check for implicit signalling of HE-AAC and indicate stereo output
        // if the mono channel configuration is signalled. See ISO 14496-3:2009
        // Section 1.6.5.3 for details about this special casing.
        if sbr_in_mimetype && self.channel_config == 1 {
            return ChannelLayoutConfig::stereo();
        }

        ChannelLayoutConfig::from_layout(self.channel_layout)
    }

    /// Converts a raw AAC frame into an AAC frame with an ADTS header.
    ///
    /// Returns a new buffer holding the header followed by a copy of
    /// `buffer`, and sets `adts_header_size` to the header length. Returns an
    /// empty buffer, with `adts_header_size` set to 0, when the frame cannot
    /// be written as ADTS.
    pub fn create_adts_from_esds(&self, buffer: &[u8], adts_header_size: &mut usize) -> Vec<u8> {
        *adts_header_size = 0;
        if !self.fits_in_adts() {
            return Vec::new();
        }

        // `total_size` might be too big; ADTS represents packet size in 13
        // bits.
        let total_size = buffer.len().saturating_add(ADTS_HEADER_MIN_SIZE);
        if total_size >= (1 << 13) {
            return Vec::new();
        }

        let mut output = Vec::with_capacity(total_size);
        output.extend_from_slice(&self.adts_header(total_size));
        output.extend_from_slice(buffer);
        *adts_header_size = ADTS_HEADER_MIN_SIZE;
        output
    }

    /// The profile, when it is known. Only xHE-AAC is reported.
    pub fn profile(&self) -> AudioCodecProfile {
        if self.profile == XHE_AAC_TYPE {
            AudioCodecProfile::XheAac
        } else {
            AudioCodecProfile::Unknown
        }
    }

    /// True when [`Aac::create_adts_from_esds`] can write an ADTS header.
    pub fn fits_in_adts(&self) -> bool {
        self.profile != XHE_AAC_TYPE && self.frequency_index != 0xf
    }

    /// The codec specific data, as the Android MediaCodec needs it.
    pub fn codec_specific_data(&self) -> &[u8] {
        &self.codec_specific_data
    }

    /// Builds the seven-byte ADTS header for a frame of `total_size` bytes,
    /// the header included. `total_size` must be below 2^13.
    ///
    /// The C++ checks that the profile is not xHE-AAC here. The caller
    /// checks it first with [`Aac::fits_in_adts`]. Values outside the
    /// supported range wrap as they do in the C++ assignments to `uint8_t`.
    fn adts_header(&self, total_size: usize) -> [u8; ADTS_HEADER_MIN_SIZE] {
        let total = total_size as u32;
        let profile_minus_one = i32::from(self.profile) - 1;
        let frequency_index = i32::from(self.frequency_index);
        let channel_config = i32::from(self.channel_config);
        let byte2 = (profile_minus_one << 6) + (frequency_index << 2) + (channel_config >> 2);
        let byte3 = ((channel_config & 0x3) << 6) + (total >> 11) as i32;
        [
            0xff,
            0xf1,
            byte2 as u8,
            byte3 as u8,
            ((total & 0x7ff) >> 3) as u8,
            (((total & 7) << 5) + 0x1f) as u8,
            0xfc,
        ]
    }

    /// Skips the GASpecificConfig for the profiles that have one.
    fn skip_decoder_ga_specific_config(&self, reader: &mut BitReader<'_>) -> bool {
        match self.profile {
            1 | 2 | 3 | 4 | 6 | 7 | 17 | 19 | 20 | 21 | 22 | 23 | XHE_AAC_TYPE => {
                self.skip_ga_specific_config(reader)
            }
            _ => false,
        }
    }

    /// Skips GASpecificConfig, as defined in ISO 14496-3:2009 Table 4.1.
    fn skip_ga_specific_config(&self, reader: &mut BitReader<'_>) -> bool {
        // frameLengthFlag.
        if reader.read_bits(1).is_none() {
            return false;
        }
        let depends_on_core_coder = take!(reader.read_u8(1));
        if depends_on_core_coder == 1 && reader.read_bits(14).is_none() {
            // coreCoderDelay.
            return false;
        }

        let extension_flag = take!(reader.read_u8(1));
        if self.channel_config == 0 {
            return false;
        }

        if self.profile == 6 || self.profile == 20 {
            // layerNr.
            if reader.read_bits(3).is_none() {
                return false;
            }
        }

        if extension_flag != 0 {
            if self.profile == 22 {
                // numOfSubFrame and layer_length.
                if reader.read_bits(5).is_none() || reader.read_bits(11).is_none() {
                    return false;
                }
            }

            if matches!(self.profile, 17 | 19 | 20 | 23) {
                // Resilience flags.
                if reader.read_bits(3).is_none() {
                    return false;
                }
            }

            // extensionFlag3.
            if reader.read_bits(1).is_none() {
                return false;
            }
        }

        true
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::channel_layout::ChannelLayout;
    use std::cell::RefCell;

    /// Records error messages so tests can check them, like the gmock
    /// `MockMediaLog` does in the C++ tests.
    #[derive(Default)]
    struct RecordingLog {
        messages: RefCell<Vec<String>>,
    }

    impl RecordingLog {
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.messages.borrow_mut())
        }
    }

    impl MediaLog for RecordingLog {
        fn error(&self, message: &str) {
            self.messages.borrow_mut().push(message.to_owned());
        }
    }

    /// Parses `data`, and asserts that exactly `expected` messages were
    /// logged, each one containing the given text.
    fn parse_expecting(aac: &mut Aac, log: &RecordingLog, data: &[u8], expected: &[&str]) -> bool {
        let result = aac.parse(data, log);
        let messages = log.take();
        assert_eq!(messages.len(), expected.len(), "messages: {messages:?}");
        for (message, text) in messages.iter().zip(expected) {
            assert!(
                message.contains(text),
                "{message:?} does not contain {text:?}"
            );
        }
        result
    }

    fn stream_frequency(aac: &Aac) -> i32 {
        aac.output_samples_per_second(false)
    }

    #[test]
    fn basic_profile_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(parse_expecting(&mut aac, &log, &[0x12, 0x10], &[]));
        assert_eq!(aac.output_samples_per_second(false), 44100);
        assert_eq!(aac.channel_layout(false), ChannelLayoutConfig::stereo());
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);
    }

    #[test]
    fn extension_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(parse_expecting(
            &mut aac,
            &log,
            &[0x13, 0x08, 0x56, 0xe5, 0x9d, 0x48, 0x80],
            &[]
        ));
        assert_eq!(aac.output_samples_per_second(false), 48000);
        assert_eq!(aac.output_samples_per_second(true), 48000);
        assert_eq!(aac.channel_layout(false), ChannelLayoutConfig::stereo());
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);
    }

    // Test implicit SBR with mono channel config. Mono channel layout should
    // only be reported if SBR is not specified. Otherwise stereo should be
    // reported. See ISO 14496-3:2005 Section 1.6.5.3.
    #[test]
    fn implicit_sbr_channel_config0() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(parse_expecting(&mut aac, &log, &[0x13, 0x08], &[]));

        // Without implicit SBR.
        assert_eq!(aac.output_samples_per_second(false), 24000);
        assert_eq!(aac.channel_layout(false), ChannelLayoutConfig::mono());
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);

        // With implicit SBR.
        assert_eq!(aac.output_samples_per_second(true), 48000);
        assert_eq!(aac.channel_layout(true), ChannelLayoutConfig::stereo());
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);
    }

    #[test]
    fn implicit_sbr_channel_config1() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(parse_expecting(&mut aac, &log, &[0x13, 0x10], &[]));

        assert_eq!(aac.output_samples_per_second(false), 24000);
        assert_eq!(aac.channel_layout(false), ChannelLayoutConfig::stereo());
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);

        assert_eq!(aac.output_samples_per_second(true), 48000);
        assert_eq!(aac.channel_layout(true), ChannelLayoutConfig::stereo());
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);
    }

    #[test]
    fn six_channel_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(parse_expecting(&mut aac, &log, &[0x11, 0xb0], &[]));
        assert_eq!(aac.output_samples_per_second(false), 48000);
        assert_eq!(
            aac.channel_layout(false),
            ChannelLayoutConfig::from_layout(ChannelLayout::FiveOneBack)
        );
        assert_eq!(aac.profile(), AudioCodecProfile::Unknown);
    }

    #[test]
    fn data_too_short_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(&mut aac, &log, &[], &[]));
        assert!(!parse_expecting(&mut aac, &log, &[0x12], &[]));
    }

    #[test]
    fn incorrect_profile_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(
            &mut aac,
            &log,
            &[0x0, 0x08],
            &["mp4a.40.0"]
        ));
        assert!(parse_expecting(&mut aac, &log, &[0x08, 0x08], &[]));
        // No log for this profile 5, since not enough bits are in the data to
        // first parse profile 5's extension frequency index.
        assert!(!parse_expecting(&mut aac, &log, &[0x28, 0x08], &[]));
    }

    #[test]
    fn incorrect_frequency_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(&mut aac, &log, &[0x0f, 0x88], &[]));
        assert!(parse_expecting(&mut aac, &log, &[0x0e, 0x08], &[]));
    }

    #[test]
    fn incorrect_channel_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(&mut aac, &log, &[0x0e, 0x00], &[]));
        assert!(parse_expecting(&mut aac, &log, &[0x0e, 0x08], &[]));
    }

    #[test]
    fn unsupported_profile_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(
            &mut aac,
            &log,
            &[0x3a, 0x08],
            &["mp4a.40.7"]
        ));
        assert!(parse_expecting(&mut aac, &log, &[0x12, 0x18], &[]));
    }

    #[test]
    fn unsupported_channel_layout_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(
            &mut aac,
            &log,
            &[0x12, 0x78],
            &["Channel Configuration(15) is not supported"]
        ));
        assert!(parse_expecting(&mut aac, &log, &[0x12, 0x18], &[]));
    }

    #[test]
    fn unsupported_frequency_index_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(
            &mut aac,
            &log,
            &[0x17, 0x10],
            &["Sampling Frequency Index(0xe) is not supported."]
        ));
        assert!(parse_expecting(&mut aac, &log, &[0x13, 0x10], &[]));
    }

    #[test]
    fn unsupported_ex_frequency_index_test() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        assert!(!parse_expecting(
            &mut aac,
            &log,
            &[0x29, 0x17, 0x08, 0x0],
            &["Extension Sampling Frequency Index(0xe) is not supported."]
        ));
        assert!(parse_expecting(
            &mut aac,
            &log,
            &[0x29, 0x11, 0x08, 0x0],
            &[]
        ));
    }

    #[test]
    fn xhe_aac() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        let data = [
            0xf9, 0x46, 0x43, 0x22, 0x2c, 0xc0, 0x4c, 0x00, 0x85, 0xa0, 0x01, 0x13, 0x84, 0x00,
            0x20, 0x00, 0x02, 0x50, 0x01, 0x19, 0x72, 0xc0, 0x00,
        ];
        assert!(parse_expecting(&mut aac, &log, &data, &[]));
        assert_eq!(aac.output_samples_per_second(false), 48000);
        assert_eq!(aac.channel_layout(false), ChannelLayoutConfig::stereo());
        assert_eq!(aac.profile(), AudioCodecProfile::XheAac);

        // ADTS conversion should do nothing since xHE-AAC can't be represented
        // with only two bits for the profile.
        let mut adts_header_size = 1;
        let adts = aac.create_adts_from_esds(&data, &mut adts_header_size);
        assert!(adts.is_empty());
        assert_eq!(adts_header_size, 0);
    }

    #[test]
    fn create_adts_from_esds() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        // Prime `aac` with a codec description.
        let codec_desc = [0x12, 0x10];
        assert!(parse_expecting(&mut aac, &log, &codec_desc, &[]));

        let packet = [0x00, 0x01, 0x03, 0x04];
        let mut adts_header_size = 0;
        let adts_packet = aac.create_adts_from_esds(&packet, &mut adts_header_size);

        let total_size = packet.len() + adts_header_size;

        // Make sure the conversion succeeded.
        assert!(!adts_packet.is_empty());
        assert_eq!(adts_header_size, ADTS_HEADER_MIN_SIZE);

        // Verify the packet data.
        assert_eq!(&adts_packet[adts_header_size..], &packet[..]);

        // Verify the header fields, as the ADTS parser reads them.
        let header = &adts_packet[..total_size];
        let frame_size = (usize::from(header[3] & 0x3) << 11)
            | (usize::from(header[4]) << 3)
            | (usize::from(header[5]) >> 5);
        assert_eq!(frame_size, total_size);
        let sample_rate = ADTS_FREQUENCY_TABLE[usize::from((header[2] >> 2) & 0xf)];
        assert_eq!(sample_rate, 44100);
        let channel_config = ((header[2] & 0x1) << 2) | (header[3] >> 6);
        assert_eq!(
            ADTS_CHANNEL_LAYOUT_TABLE[usize::from(channel_config)],
            ChannelLayout::Stereo
        );
        assert_eq!(aac.codec_specific_data(), &codec_desc[..]);
    }

    #[test]
    fn fits_in_adts_explicit_frequency_returns_false() {
        let log = RecordingLog::default();
        let mut aac = Aac::new();
        // AAC-LC, explicit 22050Hz, stereo (see the C++ test for the layout).
        let data = [0x17, 0x80, 0x2b, 0x11, 0x10];
        assert!(parse_expecting(&mut aac, &log, &data, &[]));
        assert!(!aac.fits_in_adts());
        assert_eq!(stream_frequency(&aac), 22050);
    }

    /// The C++ fuzz test runs the parser on attacker-controlled input. The
    /// same seed inputs run here, as plain tests, so the parser is checked on
    /// its corners without the fuzzing engine.
    #[test]
    fn seed_inputs_do_not_panic() {
        let oversized = {
            let mut data = vec![0u8; 1 << 13];
            data[0] = 0x12;
            data[1] = 0x10;
            data
        };
        let seeds: Vec<Vec<u8>> = vec![
            vec![0x12, 0x10],
            vec![0x12, 0x08],
            vec![0x11, 0x90],
            vec![0x12, 0x30],
            vec![0x1a, 0x10],
            vec![0x2b, 0x92, 0x08, 0x00],
            vec![0x13, 0x08, 0x56, 0xe5, 0x9d, 0x48, 0x80],
            vec![0x12, 0x10, 0x56, 0xe5, 0x9d, 0x48, 0x80],
            vec![0x17, 0x80, 0x56, 0x22, 0x10],
            vec![0xf9, 0x48, 0x40],
            oversized,
        ];
        let log = RecordingLog::default();
        for data in seeds {
            let mut aac = Aac::new();
            if !aac.parse(&data, &log) {
                continue;
            }
            for sbr in [false, true] {
                aac.output_samples_per_second(sbr);
                aac.channel_layout(sbr);
            }
            aac.profile();
            aac.codec_specific_data();
            if aac.fits_in_adts() {
                let mut size = 0;
                aac.create_adts_from_esds(&data, &mut size);
            }
        }
    }
}
