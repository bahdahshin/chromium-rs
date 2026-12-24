// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Framing of program-specific information (PSI) sections.
//!
//! Ported from `media/formats/mp2t/ts_section_psi.{h,cc}`. The C++ used a
//! virtual `ParsePsiSection` and `ResetPsiSection`; here those are the
//! `PsiTable` trait, and `TsSectionPsi<T>` holds the framing state.
//!
//! The CRC is not checked during parsing. The C++ computes it and only logs a
//! mismatch, so a section with a bad CRC is still parsed. `crc32_is_valid` is
//! provided for callers that want the check.

use crate::bit_reader::BitReader;
use crate::ts_section::TsSection;

/// A section_length of this value or more is rejected, as in the C++.
const MAX_SECTION_LENGTH: usize = 1021;

/// Once the buffer holds this many bytes, further bytes are dropped.
///
/// The C++ keeps appending to a section that failed to parse. Its section
/// parsers read at most about 5.4 KiB past the start of a section (the
/// largest case is a PMT whose program info or elementary stream descriptors
/// run past the section end). So a buffer this large already holds every byte
/// the parsers can read, and the result for the section cannot change. The
/// only difference from the C++ is that memory stays bounded.
const MAX_BUFFERED_BYTES: usize = 16 * 1024;

/// The table-specific part of a PSI parser.
pub trait PsiTable {
    /// Parses a complete section. `reader` covers all the bytes buffered for
    /// the section, which may include bytes after it. Returns false on error.
    fn parse_psi_section(&mut self, reader: &mut BitReader<'_>) -> bool;

    /// Clears table-specific state, such as a stored version number.
    fn reset_psi_section(&mut self);
}

/// Collects PSI section bytes from TS packets and hands complete sections to
/// a `PsiTable`.
#[derive(Clone)]
pub struct TsSectionPsi<T: PsiTable> {
    table: T,
    /// Bytes of the section being collected.
    psi_byte_queue: Vec<u8>,
    /// Ignore payloads until one starts a new section.
    wait_for_pusi: bool,
    /// Bytes to skip before the section starts, from the pointer field.
    leading_bytes_to_discard: usize,
}

impl<T: PsiTable> TsSectionPsi<T> {
    /// Creates a parser that passes complete sections to `table`.
    pub fn new(table: T) -> Self {
        Self {
            table,
            psi_byte_queue: Vec::new(),
            wait_for_pusi: true,
            leading_bytes_to_discard: 0,
        }
    }

    /// Returns the table parser.
    pub fn table(&self) -> &T {
        &self.table
    }

    /// Returns the table parser, mutably.
    pub fn table_mut(&mut self) -> &mut T {
        &mut self.table
    }

    /// Clears the bytes collected for the current section.
    fn reset_psi_state(&mut self) {
        self.wait_for_pusi = true;
        self.psi_byte_queue.clear();
        self.leading_bytes_to_discard = 0;
    }
}

impl<T: PsiTable> TsSection for TsSectionPsi<T> {
    fn parse(&mut self, payload_unit_start_indicator: bool, buf: &[u8]) -> bool {
        // Ignore a section that started before the first unit start.
        if self.wait_for_pusi && !payload_unit_start_indicator {
            return true;
        }

        let mut buf = buf;
        if payload_unit_start_indicator {
            self.reset_psi_state();
            self.wait_for_pusi = false;
            // A payload unit must start with the pointer field.
            let Some((&pointer_field, rest)) = buf.split_first() else {
                return false;
            };
            self.leading_bytes_to_discard = usize::from(pointer_field);
            buf = rest;
        }

        if self.leading_bytes_to_discard > 0 {
            let nbytes_to_discard = self.leading_bytes_to_discard.min(buf.len());
            self.leading_bytes_to_discard -= nbytes_to_discard;
            buf = buf.get(nbytes_to_discard..).unwrap_or_default();
        }
        if buf.is_empty() {
            return true;
        }

        // A full buffer only happens after a section failed to parse, and the
        // result for that section cannot change (see MAX_BUFFERED_BYTES).
        if self.psi_byte_queue.len() >= MAX_BUFFERED_BYTES {
            return false;
        }
        self.psi_byte_queue.extend_from_slice(buf);
        let psi = self.psi_byte_queue.as_slice();

        // Wait until the 3-byte header is available.
        let [_, length_high, length_low, ..] = psi else {
            return true;
        };
        let section_length = ((usize::from(*length_high) << 8) | usize::from(*length_low)) & 0xfff;
        if section_length >= MAX_SECTION_LENGTH {
            return false;
        }
        let psi_length = section_length + 3;
        if psi.len() < psi_length {
            // Not enough data yet. This is not an error.
            return true;
        }

        // The reader covers every buffered byte, as in the C++.
        let mut reader = BitReader::new(psi);
        let status = self.table.parse_psi_section(&mut reader);
        if status {
            self.reset_psi_state();
        }
        status
    }

    fn flush(&mut self) {}

    fn reset(&mut self) {
        self.table.reset_psi_section();
        self.reset_psi_state();
    }

    fn has_unparsed_section_data(&self) -> bool {
        !self.wait_for_pusi
    }
}

/// Returns true if the CRC-32/MPEG-2 of `section` is zero.
///
/// `section` must include the 4 CRC bytes at its end. This is the check the
/// C++ `IsCrcValid` performs: CRC-32 with polynomial 0x04c11db7, initial value
/// 0xffffffff, no reflection and no final XOR.
pub fn crc32_is_valid(section: &[u8]) -> bool {
    const POLY: u32 = 0x04c1_1db7;
    let mut crc: u32 = 0xffff_ffff;
    for &byte in section {
        let mut data = u32::from(byte) << 24;
        for _ in 0..8 {
            if ((data ^ crc) & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ POLY;
            } else {
                crc <<= 1;
            }
            data <<= 1;
        }
    }
    crc == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table that rejects every section.
    struct RejectAll;

    impl PsiTable for RejectAll {
        fn parse_psi_section(&mut self, _reader: &mut BitReader<'_>) -> bool {
            false
        }

        fn reset_psi_section(&mut self) {}
    }

    #[test]
    fn rejected_section_buffer_is_bounded() {
        let mut parser = TsSectionPsi::new(RejectAll);
        // Pointer field 0, then a section with section_length 10. The table
        // rejects it once the first packet holds all 13 bytes.
        let mut first = vec![0x00, 0x00, 0xb0, 0x0a];
        first.resize(184, 0x00);
        assert!(!parser.parse(true, &first));

        // Later packets carry no unit start. Each parse call must still fail,
        // and the buffer must not grow with the input.
        let rest = [0x11u8; 184];
        for _ in 0..10_000 {
            assert!(!parser.parse(false, &rest));
        }
        assert!(parser.psi_byte_queue.len() <= MAX_BUFFERED_BYTES + rest.len());
    }

    #[test]
    fn crc_matches_mpeg2_check_value() {
        // CRC-32/MPEG-2 of "123456789" is 0x0376e6e7. Appending the CRC
        // big-endian gives a zero residue.
        let mut section = b"123456789".to_vec();
        assert!(!crc32_is_valid(&section));
        section.extend_from_slice(&[0x03, 0x76, 0xe6, 0xe7]);
        assert!(crc32_is_valid(&section));
        assert!(!crc32_is_valid(&[]));
    }
}
