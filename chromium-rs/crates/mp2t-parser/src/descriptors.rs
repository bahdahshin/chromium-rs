// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! MPEG-2 Systems descriptor lists.
//!
//! Ported from `media/formats/mp2t/descriptors.{h,cc}`. Only the descriptor
//! tags the C++ understands are decoded: registration (5), CA (9) and private
//! data indicator (15). The CENC CA layout is decoded only for the `cbcs`
//! scheme. Other descriptors are kept as raw bytes, as in the C++.

use std::collections::BTreeMap;

use crate::bit_reader::BitReader;

const TAG_REGISTRATION: u8 = 5;
const TAG_CA: u8 = 9;
const TAG_PRIVATE_DATA_INDICATOR: u8 = 15;

/// CA system ID for ISO/IEC 23001-9 common encryption ('ce').
const CA_SYSTEM_ID_CENC: u16 = 0x6365;
/// The 'cbcs' scheme type, as a big-endian FourCC.
const FOURCC_CBCS: u64 = 0x6362_6373;

/// Encryption schemes that the CENC descriptor parser can produce.
///
/// This is a subset of `media::EncryptionScheme`. Only `Cbcs` is produced
/// here, matching the C++.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionScheme {
    /// Pattern encryption with AES-CBC ('cbcs').
    Cbcs,
}

/// Contents of a registration descriptor (tag 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrationDescriptor {
    pub format_identifier: u32,
    /// Bytes after the format identifier. Never empty.
    pub additional_info: Vec<u8>,
}

/// Contents of a CA descriptor (tag 9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaDescriptor {
    pub system_id: u16,
    pub pid: u16,
    /// Bytes after the CA PID. Empty when there are none.
    pub private_data: Vec<u8>,
}

/// A CA descriptor that uses the CENC layout, as decoded by
/// `Descriptors::cenc_ca`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CencCaDescriptor {
    pub ca_pid: u16,
    pub pssh_pid: u16,
    pub scheme: EncryptionScheme,
}

/// A list of descriptors keyed by tag.
///
/// If a tag appears more than once, the first occurrence is kept, as with the
/// C++ `std::map::insert`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Descriptors {
    descriptors: BTreeMap<u8, Vec<u8>>,
}

impl Descriptors {
    /// Reads a descriptor list from `reader`.
    ///
    /// If `size` is 0 the list is empty. Otherwise the descriptors must occupy
    /// exactly `size` bytes. Any previous contents are cleared first. Returns
    /// `None` on error, and the list may then hold a partial result.
    pub fn read(&mut self, reader: &mut BitReader<'_>, size: usize) -> Option<()> {
        self.descriptors.clear();
        if size == 0 {
            return Some(());
        }
        let initial_bits_read = reader.bits_read();
        let size_in_bits = size.checked_mul(8)?;
        if size_in_bits > reader.bits_available() {
            return None;
        }
        loop {
            let tag = u8::try_from(reader.read_bits(8)?).ok()?;
            let length = usize::try_from(reader.read_bits(8)?).ok()?;
            let data = reader.read_bytes(length)?;
            self.descriptors.entry(tag).or_insert(data);
            let bits_read = reader.bits_read().saturating_sub(initial_bits_read);
            if bits_read >= size_in_bits {
                return (bits_read == size_in_bits).then_some(());
            }
        }
    }

    /// Returns the registration descriptor, if present and well formed.
    ///
    /// A descriptor with no bytes after the format identifier is rejected.
    pub fn registration(&self) -> Option<RegistrationDescriptor> {
        let data = self.descriptors.get(&TAG_REGISTRATION)?;
        let mut reader = BitReader::new(data);
        let format_identifier = u32::try_from(reader.read_bits(32)?).ok()?;
        let extra_bits = reader.bits_available();
        if !extra_bits.is_multiple_of(8) || extra_bits == 0 {
            return None;
        }
        let additional_info = reader.read_bytes(extra_bits / 8)?;
        Some(RegistrationDescriptor {
            format_identifier,
            additional_info,
        })
    }

    /// Returns the CA descriptor, if present and well formed.
    pub fn ca(&self) -> Option<CaDescriptor> {
        let data = self.descriptors.get(&TAG_CA)?;
        let mut reader = BitReader::new(data);
        let system_id = u16::try_from(reader.read_bits(16)?).ok()?;
        reader.skip_bits(3)?;
        let pid = u16::try_from(reader.read_bits(13)?).ok()?;
        let extra_bits = reader.bits_available();
        let private_data = if extra_bits == 0 {
            Vec::new()
        } else {
            if !extra_bits.is_multiple_of(8) {
                return None;
            }
            reader.read_bytes(extra_bits / 8)?
        };
        Some(CaDescriptor {
            system_id,
            pid,
            private_data,
        })
    }

    /// Returns the CA descriptor if it uses the CENC layout with `cbcs`.
    ///
    /// The layout is: scheme_type (32 bits), scheme_version (32), num_systems
    /// (8, must be 1), encryption_algorithm (24), a 16-byte PSSH system ID,
    /// then pssh_pid (13 bits). The C++ reads pssh_pid directly after the
    /// system ID, with no reserved bits in between, and this port does the
    /// same. Trailing bits are not checked.
    pub fn cenc_ca(&self) -> Option<CencCaDescriptor> {
        let ca = self.ca()?;
        if ca.system_id != CA_SYSTEM_ID_CENC {
            return None;
        }
        let mut reader = BitReader::new(&ca.private_data);
        if reader.read_bits(32)? != FOURCC_CBCS {
            return None;
        }
        // scheme_version is not checked.
        reader.read_bits(32)?;
        if reader.read_bits(8)? != 1 {
            return None;
        }
        // encryption_algorithm is not checked.
        reader.read_bits(24)?;
        // The PSSH system ID is not used.
        reader.skip_bits(16 * 8)?;
        let pssh_pid = u16::try_from(reader.read_bits(13)?).ok()?;
        Some(CencCaDescriptor {
            ca_pid: ca.pid,
            pssh_pid,
            scheme: EncryptionScheme::Cbcs,
        })
    }

    /// Returns true if a private data indicator descriptor is present with
    /// exactly `value` as its 4-byte payload.
    pub fn has_private_data_indicator(&self, value: u32) -> bool {
        let Some(data) = self.descriptors.get(&TAG_PRIVATE_DATA_INDICATOR) else {
            return false;
        };
        let mut reader = BitReader::new(data);
        let Some(private_data_indicator) = reader.read_bits(32) else {
            return false;
        };
        reader.bits_available() == 0 && private_data_indicator == u64::from(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A CENC CA descriptor with CA PID 0x0123 and PSSH PID 0x0456.
    fn cenc_descriptor_bytes() -> Vec<u8> {
        let mut private_data = Vec::new();
        private_data.extend_from_slice(b"cbcs");
        private_data.extend_from_slice(&[0, 0, 0, 1]); // scheme_version
        private_data.push(1); // num_systems
        private_data.extend_from_slice(&[0, 0, 0]); // encryption_algorithm
        private_data.extend_from_slice(&[0x11; 16]); // PSSH system ID
                                                     // 13-bit PSSH PID 0x0456 in the top bits of two bytes.
        private_data.extend_from_slice(&[0x22, 0xb0]);
        assert_eq!(private_data.len(), 30);

        let mut ca = vec![0x63, 0x65, 0xe1, 0x23];
        ca.extend_from_slice(&private_data);

        let mut out = vec![TAG_CA, u8::try_from(ca.len()).unwrap_or(0)];
        out.extend_from_slice(&ca);
        out
    }

    fn read_list(bytes: &[u8]) -> Option<Descriptors> {
        let mut list = Descriptors::default();
        let mut reader = BitReader::new(bytes);
        list.read(&mut reader, bytes.len())?;
        Some(list)
    }

    #[test]
    fn decodes_cenc_ca_descriptor() {
        let list = read_list(&cenc_descriptor_bytes()).expect("valid list");
        assert_eq!(
            list.cenc_ca(),
            Some(CencCaDescriptor {
                ca_pid: 0x0123,
                pssh_pid: 0x0456,
                scheme: EncryptionScheme::Cbcs,
            })
        );
    }

    #[test]
    fn rejects_other_cenc_schemes() {
        let mut bytes = cenc_descriptor_bytes();
        // Change 'cbcs' to 'cenc' in the private data.
        // The private data starts after the tag, the length and the 4-byte
        // CA header (system ID and CA PID).
        let idx = 2 + 4;
        bytes[idx..idx + 4].copy_from_slice(b"cenc");
        let list = read_list(&bytes).expect("valid list");
        assert_eq!(list.cenc_ca(), None);
    }

    #[test]
    fn registration_and_private_data_indicator() {
        // Registration: tag 5, length 6, format 'HDMV', then two info bytes.
        let bytes = [5, 6, b'H', b'D', b'M', b'V', 0xaa, 0xbb];
        let list = read_list(&bytes).expect("valid list");
        assert_eq!(
            list.registration(),
            Some(RegistrationDescriptor {
                format_identifier: 0x4844_4d56,
                additional_info: vec![0xaa, 0xbb],
            })
        );

        // A registration descriptor with no extra bytes is rejected.
        let list = read_list(&[5, 4, b'H', b'D', b'M', b'V']).expect("valid list");
        assert_eq!(list.registration(), None);

        // Private data indicator: tag 15, length 4, value 0x12345678.
        let list = read_list(&[15, 4, 0x12, 0x34, 0x56, 0x78]).expect("valid list");
        assert!(list.has_private_data_indicator(0x1234_5678));
        assert!(!list.has_private_data_indicator(0x1234_5679));
    }

    #[test]
    fn size_must_match_descriptor_bytes() {
        // The descriptor takes 4 bytes but the list claims 3.
        let bytes = [15, 2, 0x00, 0x01, 0x02];
        let mut list = Descriptors::default();
        let mut reader = BitReader::new(&bytes);
        assert_eq!(list.read(&mut reader, 3), None);
    }

    #[test]
    fn keeps_first_duplicate_tag() {
        let bytes = [15, 4, 0, 0, 0, 1, 15, 4, 0, 0, 0, 2];
        let list = read_list(&bytes).expect("valid list");
        assert!(list.has_private_data_indicator(1));
        assert!(!list.has_private_data_indicator(2));
    }
}
