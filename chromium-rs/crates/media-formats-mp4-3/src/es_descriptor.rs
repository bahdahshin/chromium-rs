// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The elementary stream descriptor in an `esds` box, after
//! `media/formats/mp4/es_descriptor.{h,cc}`.

use media_formats_mp4_1::bit_reader::BitReader;

/// Object type indications, from ISO/IEC 14496-1. The C++ `ObjectType` enum.
pub mod object_type {
    pub const FORBIDDEN: u8 = 0x00;
    /// MPEG-4 AAC.
    pub const ISO_14496_3: u8 = 0x40;
    /// MPEG-2 AAC-LC.
    pub const ISO_13818_7_AAC_LC: u8 = 0x67;
    /// AC-3.
    pub const AC3: u8 = 0xa5;
    /// E-AC-3 (Dolby Digital Plus).
    pub const EAC3: u8 = 0xa6;
    /// DTS.
    pub const DTS: u8 = 0xa9;
    /// DTS Express / LBR.
    pub const DTSE: u8 = 0xac;
    /// DTS:X.
    pub const DTSX: u8 = 0xb2;
    /// AC-4.
    pub const AC4: u8 = 0xae;
}

/// Descriptor tags. The C++ `Tag` enum.
pub mod tag {
    pub const ES_DESCR: u8 = 0x03;
    pub const DECODER_CONFIG_DESCR: u8 = 0x04;
    pub const DECODER_SPECIFIC_INFO: u8 = 0x05;
}

/// The size of a descriptor header: the tag and four size bytes.
const DESCRIPTOR_HEADER_SIZE: usize = 5;
/// The `flags` value for an audio stream, in the decoder config descriptor.
const AUDIO_STREAM_FLAGS: u8 = 0x15;

/// Reads a variable-length descriptor size. Each byte holds 7 bits, and the
/// top bit says whether another byte follows. At most four bytes are read.
fn read_es_size(reader: &mut BitReader<'_>) -> Option<u32> {
    let mut size: u32 = 0;
    for _ in 0..4 {
        let msb = reader.read_bits(1)?;
        let byte = reader.read_bits(7)?;
        size = (size << 7) + byte as u32;
        if msb == 0 {
            break;
        }
    }
    Some(size)
}

/// Writes `size` as a four-byte descriptor size. Each byte holds 7 bits, and
/// the top bit of the first three is set. The C++ requires `size` below
/// `2^28`, and bits above that are dropped by the byte truncation here too.
fn encode_descriptor_size(size: usize) -> [u8; 4] {
    [
        ((size >> 21) as u8) | 0x80,
        ((size >> 14) as u8) | 0x80,
        ((size >> 7) as u8) | 0x80,
        (size & 0x7f) as u8,
    ]
}

/// The elementary stream descriptor. Only the parts that are needed are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EsDescriptor {
    object_type: u8,
    decoder_specific_info: Vec<u8>,
}

impl Default for EsDescriptor {
    fn default() -> Self {
        Self {
            object_type: object_type::FORBIDDEN,
            decoder_specific_info: Vec::new(),
        }
    }
}

impl EsDescriptor {
    /// Returns true if `object_type` is one of the AAC types.
    pub fn is_aac(object_type: u8) -> bool {
        object_type == object_type::ISO_14496_3 || object_type == object_type::ISO_13818_7_AAC_LC
    }

    /// Builds an `esds` box body for AAC with the given decoder specific
    /// information, such as an AudioSpecificConfig.
    pub fn create_esds(aac_extra_data: &[u8]) -> Vec<u8> {
        let extra_len = aac_extra_data.len();
        // ES descriptor: header (5), ES_ID (2), flags (1), then the decoder
        // config descriptor, which is 23 bytes without its extra data.
        // Sizes in the headers do not count their own header.
        let es_size = 31 - DESCRIPTOR_HEADER_SIZE + extra_len;
        let decoder_config_size = 23 - DESCRIPTOR_HEADER_SIZE + extra_len;
        let extra_size = extra_len;

        let mut esds: Vec<u8> = Vec::with_capacity(31 + extra_len);
        // ES descriptor header.
        esds.push(tag::ES_DESCR);
        esds.extend_from_slice(&encode_descriptor_size(es_size));
        // ES_ID and flags are zero.
        esds.extend_from_slice(&[0, 0, 0]);
        // Decoder config descriptor header.
        esds.push(tag::DECODER_CONFIG_DESCR);
        esds.extend_from_slice(&encode_descriptor_size(decoder_config_size));
        // Object type: AAC. Then the stream type flags.
        esds.push(object_type::ISO_14496_3);
        esds.push(AUDIO_STREAM_FLAGS);
        // Eleven zero bytes: buffer size, max and average bit rates.
        esds.extend_from_slice(&[0; 11]);
        // Decoder specific info header, then its data.
        esds.push(tag::DECODER_SPECIFIC_INFO);
        esds.extend_from_slice(&encode_descriptor_size(extra_size));
        esds.extend_from_slice(aac_extra_data);
        esds
    }

    /// Parses the descriptor in `data`. Returns false on error.
    ///
    /// The fields read before an error may already have changed, as in the C++.
    pub fn parse(&mut self, data: &[u8]) -> bool {
        let mut reader = BitReader::new(data);
        let Some(tag_value) = reader.read_bits(8) else {
            return false;
        };
        if tag_value != u64::from(tag::ES_DESCR) {
            return false;
        }
        // The size is read but not checked against the data.
        if read_es_size(&mut reader).is_none() {
            return false;
        }
        // ES_ID (16 bits) is not needed.
        if reader.read_bits(16).is_none() {
            return false;
        }
        let Some(stream_dependency_flag) = reader.read_bits(1) else {
            return false;
        };
        let Some(url_flag) = reader.read_bits(1) else {
            return false;
        };
        // URLs are not supported.
        if url_flag != 0 {
            return false;
        }
        let Some(ocr_stream_flag) = reader.read_bits(1) else {
            return false;
        };
        // streamPriority (5 bits) is not needed.
        if reader.read_bits(5).is_none() {
            return false;
        }
        if stream_dependency_flag != 0 && reader.read_bits(16).is_none() {
            // dependsOn_ES_ID
            return false;
        }
        if ocr_stream_flag != 0 && reader.read_bits(16).is_none() {
            // OCR_ES_Id
            return false;
        }
        self.parse_decoder_config_descriptor(&mut reader)
    }

    /// The object type of the decoder config descriptor.
    pub fn object_type(&self) -> u8 {
        self.object_type
    }

    /// The decoder specific information, such as an AudioSpecificConfig.
    pub fn decoder_specific_info(&self) -> &[u8] {
        &self.decoder_specific_info
    }

    fn parse_decoder_config_descriptor(&mut self, reader: &mut BitReader<'_>) -> bool {
        let Some(tag_value) = reader.read_bits(8) else {
            return false;
        };
        if tag_value != u64::from(tag::DECODER_CONFIG_DESCR) {
            return false;
        }
        if read_es_size(reader).is_none() {
            return false;
        }
        let Some(object_type) = reader.read_bits(8) else {
            return false;
        };
        self.object_type = object_type as u8;
        // The stream type, buffer size and bit rates are not needed: 64 + 32 bits.
        if reader.read_bits(64).is_none() || reader.read_bits(32).is_none() {
            return false;
        }
        self.parse_decoder_specific_info(reader)
    }

    fn parse_decoder_specific_info(&mut self, reader: &mut BitReader<'_>) -> bool {
        let Some(tag_value) = reader.read_bits(8) else {
            return false;
        };
        if tag_value != u64::from(tag::DECODER_SPECIFIC_INFO) {
            return false;
        }
        let Some(size) = read_es_size(reader) else {
            return false;
        };
        // The vector is resized before the data is read, as in the C++. On a
        // failed read it keeps the new size, and the bytes already there stay.
        self.decoder_specific_info.resize(size as usize, 0);
        for byte in self.decoder_specific_info.iter_mut() {
            let Some(value) = reader.read_bits(8) else {
                return false;
            };
            *byte = value as u8;
        }
        true
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn single_byte_length() {
        let data = [
            0x03, 0x19, 0x00, 0x01, 0x00, 0x04, 0x11, 0x40, 0x15, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x02, 0x12, 0x10, 0x06, 0x01, 0x02,
        ];
        let mut es_desc = EsDescriptor::default();
        assert_eq!(es_desc.object_type(), object_type::FORBIDDEN);
        assert!(es_desc.parse(&data));
        assert_eq!(es_desc.object_type(), object_type::ISO_14496_3);
        assert_eq!(es_desc.decoder_specific_info().len(), 2);
        assert_eq!(es_desc.decoder_specific_info()[0], 0x12);
        assert_eq!(es_desc.decoder_specific_info()[1], 0x10);
    }

    #[test]
    fn non_aac() {
        let data = [
            0x03, 0x19, 0x00, 0x01, 0x00, 0x04, 0x11, 0x66, 0x15, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x02, 0x12, 0x10, 0x06, 0x01, 0x02,
        ];
        let mut es_desc = EsDescriptor::default();
        assert!(es_desc.parse(&data));
        assert_ne!(es_desc.object_type(), object_type::ISO_14496_3);
        assert_eq!(es_desc.decoder_specific_info().len(), 2);
        assert_eq!(es_desc.decoder_specific_info()[0], 0x12);
        assert_eq!(es_desc.decoder_specific_info()[1], 0x10);
    }

    #[test]
    fn multi_byte_length() {
        let data = [
            0x03, 0x80, 0x19, 0x00, 0x01, 0x00, 0x04, 0x80, 0x80, 0x11, 0x40, 0x15, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x80, 0x80, 0x80, 0x02,
            0x12, 0x10, 0x06, 0x01, 0x02,
        ];
        let mut es_desc = EsDescriptor::default();
        assert!(es_desc.parse(&data));
        assert_eq!(es_desc.object_type(), object_type::ISO_14496_3);
        assert_eq!(es_desc.decoder_specific_info().len(), 2);
        assert_eq!(es_desc.decoder_specific_info()[0], 0x12);
        assert_eq!(es_desc.decoder_specific_info()[1], 0x10);
    }

    #[test]
    fn five_byte_length() {
        let data = [
            0x03, 0x80, 0x19, 0x00, 0x01, 0x00, 0x04, 0x80, 0x80, 0x11, 0x40, 0x15, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x80, 0x80, 0x80, 0x80,
            0x02, 0x12, 0x10, 0x06, 0x01, 0x02,
        ];
        let mut es_desc = EsDescriptor::default();
        assert!(es_desc.parse(&data));
        assert_eq!(es_desc.object_type(), object_type::ISO_14496_3);
        assert_eq!(es_desc.decoder_specific_info().len(), 0);
    }

    #[test]
    fn empty_data() {
        let mut es_desc = EsDescriptor::default();
        assert!(!es_desc.parse(&[]));
    }

    #[test]
    fn create_esds_round_trips() {
        let extra_data = [0x12, 0x10];
        let esds_data = EsDescriptor::create_esds(&extra_data);
        let mut es_desc = EsDescriptor::default();
        assert!(es_desc.parse(&esds_data));
        assert_eq!(es_desc.object_type(), object_type::ISO_14496_3);
        assert_eq!(es_desc.decoder_specific_info(), &extra_data);
    }

    #[test]
    fn create_esds_layout_matches_the_c_struct() {
        // The C++ struct is 31 bytes, plus the extra data.
        let esds = EsDescriptor::create_esds(&[0x12, 0x10]);
        assert_eq!(esds.len(), 33);
        assert_eq!(
            esds[..31],
            [
                0x03, 0x80, 0x80, 0x80, 0x1c, // ES descriptor, size 26 + 2
                0x00, 0x00, 0x00, // ES_ID and flags
                0x04, 0x80, 0x80, 0x80, 0x14, // decoder config, size 18 + 2
                0x40, 0x15, // AAC, audio stream flags
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // unused
                0x05, 0x80, 0x80, 0x80, 0x02, // decoder specific info, size 2
            ]
        );
        assert_eq!(esds[31..], [0x12, 0x10]);
    }
}
