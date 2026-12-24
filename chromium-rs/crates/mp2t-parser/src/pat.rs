// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Program Association Table (PAT) parsing.
//!
//! Ported from `media/formats/mp2t/ts_section_pat.{h,cc}`.

use crate::bit_reader::BitReader;
use crate::psi::{PsiTable, TsSectionPsi};

const TABLE_ID_PAT: u64 = 0x00;
const MIN_SECTION_LENGTH: usize = 5;
const MAX_SECTION_LENGTH: usize = 1021;
const CRC_LENGTH: usize = 4;
/// Length of one program entry: program_number (2 bytes) and 3 reserved bits
/// with a 13-bit PID (2 bytes).
const PROGRAM_ENTRY_LENGTH: usize = 4;

/// PAT table state. The callback is called with (program_number, pmt_pid)
/// for the first non-zero program in each new PAT version.
pub struct PatTable<F> {
    register_pmt: F,
    /// Version of the last PAT that was applied.
    version_number: Option<u8>,
}

impl<F> PatTable<F>
where
    F: FnMut(u16, u16),
{
    /// Creates a PAT table that reports PMT PIDs through `register_pmt`.
    pub fn new(register_pmt: F) -> Self {
        Self {
            register_pmt,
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
        reader.read_bits(16)?; // transport_stream_id
        reader.read_bits(2)?; // reserved
        let version_number = u8::try_from(reader.read_bits(5)?).ok()?;
        let current_next_indicator = reader.read_bits(1)?;
        reader.read_bits(8)?; // section_number
        reader.read_bits(8)?; // last_section_number
        section_length -= MIN_SECTION_LENGTH;

        if table_id != TABLE_ID_PAT || section_syntax_indicator != 1 || dummy_zero != 0 {
            return None;
        }

        // The program table and the CRC are both multiples of 4 bytes. The
        // CRC takes the last 4 bytes, so the program count is the rest.
        if section_length == 0 || section_length % PROGRAM_ENTRY_LENGTH != 0 {
            return None;
        }
        let pmt_pid_count = (section_length - CRC_LENGTH) / PROGRAM_ENTRY_LENGTH;

        // Read every entry, and keep the first one, which is the only one
        // used when there is a single program.
        let mut first_program = None;
        for _ in 0..pmt_pid_count {
            let program_number = u16::try_from(reader.read_bits(16)?).ok()?;
            reader.read_bits(3)?; // reserved
            let pmt_pid = u16::try_from(reader.read_bits(13)?).ok()?;
            if first_program.is_none() && program_number != 0 {
                first_program = Some((program_number, pmt_pid));
            }
        }
        reader.read_bits(32)?; // CRC_32, not checked

        // A PAT that does not apply yet is ignored.
        if current_next_indicator == 0 {
            return Some(());
        }
        // A PAT with the version already applied is ignored.
        if Some(version_number) == self.version_number {
            return Some(());
        }
        // The spec says a stream carries exactly one program.
        if pmt_pid_count > 1 {
            return None;
        }

        if let Some((program_number, pmt_pid)) = first_program {
            (self.register_pmt)(program_number, pmt_pid);
        }
        self.version_number = Some(version_number);
        Some(())
    }
}

impl<F> PsiTable for PatTable<F>
where
    F: FnMut(u16, u16),
{
    fn parse_psi_section(&mut self, reader: &mut BitReader<'_>) -> bool {
        self.parse_section(reader).is_some()
    }

    fn reset_psi_section(&mut self) {
        self.version_number = None;
    }
}

/// A PSI parser for the PAT. Build it with
/// `TsSectionPsi::new(PatTable::new(callback))`.
pub type TsSectionPat<F> = TsSectionPsi<PatTable<F>>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ts_section::TsSection;

    /// A PAT with one program, number 1, PMT PID 0x1000, version 0.
    fn one_program_pat(version: u8, current_next: u8, program: u16) -> Vec<u8> {
        let mut section = vec![0x00, 0xb0, 13];
        section.extend_from_slice(&[0x00, 0x01]); // transport_stream_id
        section.push(0xc0 | (version << 1) | current_next);
        section.extend_from_slice(&[0x00, 0x00]); // section numbers
        section.extend_from_slice(&program.to_be_bytes());
        section.extend_from_slice(&[0xf0, 0x00]); // PID 0x1000
        section.extend_from_slice(&[0, 0, 0, 0]); // CRC, not checked
        section
    }

    #[test]
    fn registers_pmt_pid_and_pointer_field_is_skipped() {
        let mut calls = Vec::new();
        let mut pat = TsSectionPsi::new(PatTable::new(|program, pid| {
            calls.push((program, pid));
        }));
        let mut payload = vec![0x00];
        payload.extend_from_slice(&one_program_pat(0, 1, 1));
        assert!(pat.parse(true, &payload));
        assert!(!pat.has_unparsed_section_data());
        drop(pat);
        assert_eq!(calls, vec![(1, 0x1000)]);
    }

    #[test]
    fn section_split_across_packets() {
        let mut calls = Vec::new();
        let mut pat = TsSectionPsi::new(PatTable::new(|program, pid| {
            calls.push((program, pid));
        }));
        let section = one_program_pat(0, 1, 1);
        let mut first = vec![0x00];
        first.extend_from_slice(&section[..10]);
        assert!(pat.parse(true, &first));
        assert!(pat.has_unparsed_section_data());
        assert!(pat.parse(false, &section[10..]));
        assert!(!pat.has_unparsed_section_data());
        drop(pat);
        assert_eq!(calls, vec![(1, 0x1000)]);
    }

    #[test]
    fn unchanged_version_is_not_registered_twice() {
        let mut calls = Vec::new();
        let mut pat = TsSectionPsi::new(PatTable::new(|program, pid| {
            calls.push((program, pid));
        }));
        let mut payload = vec![0x00];
        payload.extend_from_slice(&one_program_pat(0, 1, 1));
        assert!(pat.parse(true, &payload));
        assert!(pat.parse(true, &payload));
        drop(pat);
        assert_eq!(calls.len(), 1);
    }

    #[test]
    fn rejects_wrong_table_id() {
        let mut section = one_program_pat(0, 1, 1);
        section[0] = 0x02;
        let mut payload = vec![0x00];
        payload.extend_from_slice(&section);
        let mut pat = TsSectionPsi::new(PatTable::new(|_, _| {}));
        assert!(!pat.parse(true, &payload));
    }
}
