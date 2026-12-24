// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conditional Access Table (CAT) parsing.
//!
//! Ported from `media/formats/mp2t/ts_section_cat.{h,cc}`. Only the CENC
//! (`cbcs`) CA descriptor is used. Other CA descriptors are not an error, but
//! they do not produce a callback.

use crate::bit_reader::BitReader;
use crate::descriptors::{Descriptors, EncryptionScheme};
use crate::psi::{PsiTable, TsSectionPsi};

const TABLE_ID_CAT: u64 = 0x01;
const MIN_SECTION_LENGTH: usize = 5;
const MAX_SECTION_LENGTH: usize = 1021;
const CRC_LENGTH: usize = 4;

/// CAT table state.
///
/// `register_cenc_pids(ca_pid, pssh_pid)` and `register_scheme(scheme)` are
/// called once for each new CAT version that carries a CENC CA descriptor.
pub struct CatTable<FPids, FScheme> {
    register_cenc_pids: FPids,
    register_scheme: FScheme,
    /// Version of the last CAT that was applied.
    version_number: Option<u8>,
}

impl<FPids, FScheme> CatTable<FPids, FScheme>
where
    FPids: FnMut(u16, u16),
    FScheme: FnMut(EncryptionScheme),
{
    /// Creates a CAT table with the given callbacks.
    pub fn new(register_cenc_pids: FPids, register_scheme: FScheme) -> Self {
        Self {
            register_cenc_pids,
            register_scheme,
            version_number: None,
        }
    }

    fn parse_section(&mut self, reader: &mut BitReader<'_>) -> Option<()> {
        let table_id = reader.read_bits(8)?;
        let section_syntax_indicator = reader.read_bits(1)?;
        let dummy_zero = reader.read_bits(1)?;
        reader.read_bits(2)?; // reserved
        let mut section_length = usize::try_from(reader.read_bits(12)?).ok()?;
        if !(MIN_SECTION_LENGTH..=MAX_SECTION_LENGTH).contains(&section_length) {
            return None;
        }
        reader.read_bits(18)?; // reserved
        let version_number = u8::try_from(reader.read_bits(5)?).ok()?;
        let current_next_indicator = reader.read_bits(1)?;
        reader.read_bits(8)?; // section_number
        reader.read_bits(8)?; // last_section_number
        section_length -= MIN_SECTION_LENGTH;

        if table_id != TABLE_ID_CAT || section_syntax_indicator != 1 || dummy_zero != 0 {
            return None;
        }

        // The descriptors take everything before the CRC.
        if section_length < CRC_LENGTH {
            return None;
        }
        let mut descriptors = Descriptors::default();
        descriptors.read(reader, section_length - CRC_LENGTH)?;
        let cenc = descriptors.cenc_ca()?;
        reader.read_bits(32)?; // CRC_32, not checked

        // A CAT that does not apply yet is ignored.
        if current_next_indicator == 0 {
            return Some(());
        }
        // A CAT with the version already applied is ignored.
        if Some(version_number) == self.version_number {
            return Some(());
        }

        (self.register_cenc_pids)(cenc.ca_pid, cenc.pssh_pid);
        (self.register_scheme)(cenc.scheme);
        self.version_number = Some(version_number);
        Some(())
    }
}

impl<FPids, FScheme> PsiTable for CatTable<FPids, FScheme>
where
    FPids: FnMut(u16, u16),
    FScheme: FnMut(EncryptionScheme),
{
    fn parse_psi_section(&mut self, reader: &mut BitReader<'_>) -> bool {
        self.parse_section(reader).is_some()
    }

    fn reset_psi_section(&mut self) {
        self.version_number = None;
    }
}

/// A PSI parser for the CAT. Build it with
/// `TsSectionPsi::new(CatTable::new(pids_callback, scheme_callback))`.
pub type TsSectionCat<FPids, FScheme> = TsSectionPsi<CatTable<FPids, FScheme>>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ts_section::TsSection;

    /// A CAT with one CENC CA descriptor: CA PID 0x0123 and PSSH PID 0x0456.
    fn cenc_cat(version: u8) -> Vec<u8> {
        let mut private_data = Vec::new();
        private_data.extend_from_slice(b"cbcs");
        private_data.extend_from_slice(&[0, 0, 0, 1]);
        private_data.push(1);
        private_data.extend_from_slice(&[0, 0, 0]);
        private_data.extend_from_slice(&[0x11; 16]);
        private_data.extend_from_slice(&[0x22, 0xb0]);

        let mut ca_descriptor = vec![0x63, 0x65, 0xe1, 0x23];
        ca_descriptor.extend_from_slice(&private_data);

        let mut descriptors = vec![9, ca_descriptor.len() as u8];
        descriptors.extend_from_slice(&ca_descriptor);

        // section_length counts the bytes after itself: 5 header bytes, the
        // descriptors and the CRC.
        let section_length = 5 + descriptors.len() + 4;
        let mut section = vec![0x01, 0xb0, section_length as u8];
        section.extend_from_slice(&[0xff, 0xff]); // reserved
                                                  // Two reserved bits, the 5-bit version and current_next_indicator 1.
        section.push(0xc1 | ((version << 1) & 0x3e));
        section.extend_from_slice(&[0x00, 0x00]);
        section.extend_from_slice(&descriptors);
        section.extend_from_slice(&[0, 0, 0, 0]); // CRC, not checked
        section
    }

    #[test]
    fn registers_cenc_pids_and_scheme() {
        let mut pids = Vec::new();
        let mut schemes = Vec::new();
        let mut cat = TsSectionPsi::new(CatTable::new(
            |ca_pid, pssh_pid| pids.push((ca_pid, pssh_pid)),
            |scheme| schemes.push(scheme),
        ));
        let mut payload = vec![0x00];
        payload.extend_from_slice(&cenc_cat(0));
        assert!(cat.parse(true, &payload));
        drop(cat);
        assert_eq!(pids, vec![(0x0123, 0x0456)]);
        assert_eq!(schemes, vec![EncryptionScheme::Cbcs]);
    }

    #[test]
    fn same_version_is_not_registered_twice() {
        let mut pids = Vec::new();
        let mut cat = TsSectionPsi::new(CatTable::new(
            |ca_pid, pssh_pid| pids.push((ca_pid, pssh_pid)),
            |_| {},
        ));
        let mut payload = vec![0x00];
        payload.extend_from_slice(&cenc_cat(3));
        assert!(cat.parse(true, &payload));
        assert!(cat.parse(true, &payload));
        drop(cat);
        assert_eq!(pids.len(), 1);
    }

    #[test]
    fn missing_cenc_descriptor_is_an_error() {
        // section_length 9 covers the 5 header bytes and the 4-byte CRC, which
        // leaves no room for descriptors.
        let section = [0x01, 0xb0, 0x09, 0xff, 0xff, 0xc1, 0x00, 0x00, 0, 0, 0, 0];
        let mut payload = vec![0x00];
        payload.extend_from_slice(&section);
        let mut cat = TsSectionPsi::new(CatTable::new(|_, _| {}, |_| {}));
        assert!(!cat.parse(true, &payload));
    }
}
