// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Program Map Table (PMT) parsing.
//!
//! Ported from `media/formats/mp2t/ts_section_pmt.{h,cc}`.

use std::collections::BTreeMap;

use crate::bit_reader::BitReader;
use crate::descriptors::Descriptors;
use crate::psi::{PsiTable, TsSectionPsi};

const TABLE_ID_PMT: u64 = 0x02;
const MAX_SECTION_LENGTH: usize = 1021;
const MAX_PROGRAM_INFO_LENGTH: usize = 1024;
const CRC_LENGTH: usize = 4;

/// PMT table state. The callback is called with (es_pid, stream_type,
/// descriptors) for each elementary stream, after the whole section has been
/// checked. Streams are reported in ascending PID order.
pub struct PmtTable<F> {
    register_pes: F,
}

impl<F> PmtTable<F>
where
    F: FnMut(u16, u8, &Descriptors),
{
    /// Creates a PMT table that reports elementary streams through
    /// `register_pes`.
    pub fn new(register_pes: F) -> Self {
        Self { register_pes }
    }

    fn parse_section(&mut self, reader: &mut BitReader<'_>) -> Option<()> {
        let table_id = reader.read_bits(8)?;
        let section_syntax_indicator = reader.read_bits(1)?;
        let dummy_zero = reader.read_bits(1)?;
        reader.read_bits(2)?; // reserved
        let section_length = usize::try_from(reader.read_bits(12)?).ok()?;
        // Byte count left in the buffer after the 3-byte header.
        let section_start_marker = reader.bits_available() / 8;

        reader.read_bits(16)?; // program_number
        reader.read_bits(2)?; // reserved
        reader.read_bits(5)?; // version_number
        reader.read_bits(1)?; // current_next_indicator
        let section_number = reader.read_bits(8)?;
        let last_section_number = reader.read_bits(8)?;

        if table_id != TABLE_ID_PMT
            || section_syntax_indicator != 1
            || dummy_zero != 0
            || section_length > MAX_SECTION_LENGTH
            || section_number != 0
            || last_section_number != 0
        {
            return None;
        }

        // The PCR PID is not used.
        reader.read_bits(3)?; // reserved
        reader.read_bits(13)?; // PCR_PID
        reader.read_bits(4)?; // reserved
        let program_info_length = usize::try_from(reader.read_bits(12)?).ok()?;
        if program_info_length >= MAX_PROGRAM_INFO_LENGTH {
            return None;
        }
        // Program-level descriptors are skipped, as in the C++.
        reader.skip_bits(8 * program_info_length)?;

        // The ES loop stops when only the CRC is left. The section ends
        // section_length bytes after the header, so the loop stops at this
        // byte count of remaining data.
        let pid_map_end_marker = section_start_marker
            .checked_sub(section_length)?
            .checked_add(CRC_LENGTH)?;

        // Streams are collected first and reported only after the whole
        // section has been read. A PID that appears twice keeps its first
        // entry, as with the C++ std::map insert.
        let mut pid_map: BTreeMap<u16, (u8, Descriptors)> = BTreeMap::new();
        while reader.bits_available() > pid_map_end_marker.saturating_mul(8) {
            let stream_type = u8::try_from(reader.read_bits(8)?).ok()?;
            reader.read_bits(3)?; // reserved
            let pid_es = u16::try_from(reader.read_bits(13)?).ok()?;
            reader.read_bits(4)?; // reserved
            let es_info_length = usize::try_from(reader.read_bits(12)?).ok()?;

            let mut descriptors = Descriptors::default();
            descriptors.read(reader, es_info_length)?;
            pid_map.entry(pid_es).or_insert((stream_type, descriptors));
        }

        reader.read_bits(32)?; // CRC_32, not checked

        for (&pid_es, (stream_type, descriptors)) in &pid_map {
            (self.register_pes)(pid_es, *stream_type, descriptors);
        }
        Some(())
    }
}

impl<F> PsiTable for PmtTable<F>
where
    F: FnMut(u16, u8, &Descriptors),
{
    fn parse_psi_section(&mut self, reader: &mut BitReader<'_>) -> bool {
        self.parse_section(reader).is_some()
    }

    fn reset_psi_section(&mut self) {}
}

/// A PSI parser for the PMT. Build it with
/// `TsSectionPsi::new(PmtTable::new(callback))`.
pub type TsSectionPmt<F> = TsSectionPsi<PmtTable<F>>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ts_section::TsSection;

    /// A PMT with PCR PID 0x0100, no program descriptors, and one H.264
    /// stream (type 0x1b) on PID 0x0101 with no descriptors.
    fn one_stream_pmt() -> Vec<u8> {
        let mut section = vec![0x02, 0xb0, 18];
        section.extend_from_slice(&[0x00, 0x01]); // program_number
        section.push(0xc1); // version 0, current_next 1
        section.extend_from_slice(&[0x00, 0x00]); // section numbers
        section.extend_from_slice(&[0xe1, 0x00]); // PCR PID
        section.extend_from_slice(&[0xf0, 0x00]); // program_info_length 0
        section.extend_from_slice(&[0x1b, 0xe1, 0x01, 0xf0, 0x00]); // ES
        section.extend_from_slice(&[0, 0, 0, 0]); // CRC, not checked
        section
    }

    #[test]
    fn reports_streams_after_the_section_is_read() {
        let mut calls: Vec<(u16, u8)> = Vec::new();
        let mut pmt = TsSectionPsi::new(PmtTable::new(|pid, stream_type, _: &Descriptors| {
            calls.push((pid, stream_type));
        }));
        let mut payload = vec![0x00];
        payload.extend_from_slice(&one_stream_pmt());
        assert!(pmt.parse(true, &payload));
        drop(pmt);
        assert_eq!(calls, vec![(0x0101, 0x1b)]);
    }

    #[test]
    fn invalid_section_registers_nothing() {
        let mut section = one_stream_pmt();
        // Table ID 1 is not a PMT.
        section[0] = 0x01;
        let mut payload = vec![0x00];
        payload.extend_from_slice(&section);
        let mut calls = 0;
        let mut pmt = TsSectionPsi::new(PmtTable::new(|_, _, _| calls += 1));
        assert!(!pmt.parse(true, &payload));
        drop(pmt);
        assert_eq!(calls, 0);
    }
}
