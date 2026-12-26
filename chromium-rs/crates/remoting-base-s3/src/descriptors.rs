// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mp2t/descriptors.h` and `.cc`.
//!
//! The descriptors of an MPEG-2 TS section are kept by tag. The bit reader is
//! `mp2t_parser::BitReader`, and the encryption scheme type is
//! `mp2t_parser::descriptors::EncryptionScheme`.

use std::collections::BTreeMap;

use mp2t_parser::descriptors::EncryptionScheme;
use mp2t_parser::BitReader;

/// Tag of the registration descriptor.
const DESCRIPTOR_TAG_REGISTRATION: u8 = 5;
/// Tag of the CA descriptor.
const DESCRIPTOR_TAG_CA: u8 = 9;
/// Tag of the private data indicator descriptor.
const DESCRIPTOR_TAG_PRIVATE_DATA_INDICATOR: u8 = 15;

/// The CA system ID of ISO/IEC 23001-9 (`'ce'`).
const CA_SYSTEM_ID_CENC: u16 = 0x6365;
/// The FourCC `'cbcs'` of the scheme type.
const FOURCC_CBCS: u32 = 0x6362_6373;

/// The descriptors of a section, by tag. A tag that occurs twice keeps its
/// first descriptor, as `std::map::insert` does in the C++.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Descriptors {
    descriptors: BTreeMap<u8, Vec<u8>>,
}

impl Descriptors {
    /// Creates an empty list of descriptors.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads a (possibly empty) list of descriptors from `reader`. If `size`
    /// is more than 0, the descriptors must occupy exactly `size` bytes.
    /// Otherwise they use all the bits that the reader has left.
    ///
    /// Returns `None` on failure. The list is empty after a call, even a
    /// failed one. A negative `size` returns `None`.
    pub fn read(&mut self, reader: &mut BitReader<'_>, size: i32) -> Option<()> {
        self.descriptors.clear();
        let Ok(size) = usize::try_from(size) else {
            return None;
        };
        if size == 0 {
            return Some(());
        }

        let initial_bits_read = reader.bits_read();
        let size_in_bits = size.checked_mul(8)?;
        if size_in_bits > reader.bits_available() {
            return None;
        }
        let bits_available = size_in_bits;

        loop {
            let tag = u8::try_from(reader.read_bits(8)?).ok()?;
            let length = usize::try_from(reader.read_bits(8)?).ok()?;
            let data = reader.read_bytes(length)?;
            self.descriptors.entry(tag).or_insert(data);

            let bits_read = reader.bits_read() - initial_bits_read;
            if bits_read >= bits_available {
                return if bits_read == bits_available {
                    Some(())
                } else {
                    None
                };
            }
        }
    }

    /// Returns whether a registration descriptor is present. If so,
    /// `format_identifier` and `additional_info` are set to its contents.
    pub fn has_registration_descriptor(
        &self,
        format_identifier: &mut u32,
        additional_info: &mut Vec<u8>,
    ) -> bool {
        let Some(data) = self.descriptors.get(&DESCRIPTOR_TAG_REGISTRATION) else {
            return false;
        };
        let mut reader = BitReader::new(data);
        let Some(identifier) = reader.read_bits(32) else {
            return false;
        };
        *format_identifier = identifier as u32;
        let extra_bits = reader.bits_available();
        if !extra_bits.is_multiple_of(8) || extra_bits == 0 {
            return false;
        }
        let Some(info) = reader.read_bytes(extra_bits / 8) else {
            return false;
        };
        *additional_info = info;
        true
    }

    /// Returns whether a CA descriptor is present. If so, `system_id`, `pid`
    /// and `private_data` are set to its contents. `private_data` is left
    /// as it is when the descriptor has no data.
    pub fn has_ca_descriptor(
        &self,
        system_id: &mut u16,
        pid: &mut u16,
        private_data: &mut Vec<u8>,
    ) -> bool {
        let Some(data) = self.descriptors.get(&DESCRIPTOR_TAG_CA) else {
            return false;
        };
        let mut reader = BitReader::new(data);
        let Some(id) = reader.read_bits(16) else {
            return false;
        };
        *system_id = id as u16;
        if reader.skip_bits(3).is_none() {
            return false;
        }
        let Some(ca_pid) = reader.read_bits(13) else {
            return false;
        };
        *pid = ca_pid as u16;
        let extra_bits = reader.bits_available();
        if extra_bits == 0 {
            return true;
        }
        if !extra_bits.is_multiple_of(8) {
            return false;
        }
        let Some(bytes) = reader.read_bytes(extra_bits / 8) else {
            return false;
        };
        *private_data = bytes;
        true
    }

    /// Returns whether a CA descriptor of the type of ISO/IEC 23001-9:2014
    /// is present, with the `'ce'` system ID and the `'cbcs'` scheme. If so,
    /// `ca_pid`, `pssh_pid` and `scheme` are set.
    pub fn has_ca_descriptor_cenc(
        &self,
        ca_pid: &mut u16,
        pssh_pid: &mut u16,
        scheme: &mut EncryptionScheme,
    ) -> bool {
        let mut system_id = 0u16;
        let mut private_data = Vec::new();
        if !self.has_ca_descriptor(&mut system_id, ca_pid, &mut private_data) {
            return false;
        }
        if system_id != CA_SYSTEM_ID_CENC {
            return false;
        }

        let mut reader = BitReader::new(&private_data);
        // The scheme type must be 'cbcs'. The version, the number of systems
        // and the algorithm are read but not checked, as in the C++, which
        // checks the number of systems only.
        let Some(scheme_type) = reader.read_bits(32) else {
            return false;
        };
        if scheme_type as u32 != FOURCC_CBCS {
            return false;
        }
        if reader.read_bits(32).is_none() {
            return false;
        }
        let Some(num_systems) = reader.read_bits(8) else {
            return false;
        };
        if num_systems != 1 {
            return false;
        }
        if reader.read_bits(24).is_none() {
            return false;
        }
        // The PSSH system ID: 16 bytes.
        if reader.read_bytes(16).is_none() {
            return false;
        }
        let Some(pssh) = reader.read_bits(13) else {
            return false;
        };
        *pssh_pid = pssh as u16;

        // The pattern is set differently for audio and video, so it is not set
        // here. What matters is the cipher mode.
        *scheme = EncryptionScheme::Cbcs;
        true
    }

    /// Returns whether a private data indicator descriptor with `value` is
    /// present.
    pub fn has_private_data_indicator(&self, value: u32) -> bool {
        let Some(data) = self.descriptors.get(&DESCRIPTOR_TAG_PRIVATE_DATA_INDICATOR) else {
            return false;
        };
        let mut reader = BitReader::new(data);
        let Some(indicator) = reader.read_bits(32) else {
            return false;
        };
        if reader.bits_available() != 0 {
            return false;
        }
        indicator as u32 == value
    }
}
