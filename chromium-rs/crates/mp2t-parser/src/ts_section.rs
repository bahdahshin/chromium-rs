// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Common interface for transport stream section parsers.
//!
//! Ported from `media/formats/mp2t/ts_section.h`.

/// PIDs with a fixed meaning, from ISO/IEC 13818-1 Table 2-3.
pub mod special_pid {
    /// Program Association Table.
    pub const PAT: u16 = 0x0000;
    /// Conditional Access Table.
    pub const CAT: u16 = 0x0001;
    /// Transport Stream Description Table.
    pub const TSDT: u16 = 0x0002;
    /// Null packets.
    pub const NULL_PACKET: u16 = 0x1fff;
    /// Largest valid PID.
    pub const MAX: u16 = 0x1fff;
}

/// A parser for one kind of transport stream section, fed one packet payload
/// at a time.
pub trait TsSection {
    /// Parses the payload of one TS packet. Returns false on a parse error.
    fn parse(&mut self, payload_unit_start_indicator: bool, buf: &[u8]) -> bool;

    /// Processes any data still pending. Parsers that buffer nothing do
    /// nothing here.
    fn flush(&mut self);

    /// Returns the parser to its initial state.
    fn reset(&mut self);

    /// Returns true if the parser holds a partial section or PES packet that
    /// is waiting for more data.
    fn has_unparsed_section_data(&self) -> bool;
}
