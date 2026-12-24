// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! MPEG-2 transport stream packet, PSI section and timestamp parsing.
//!
//! Ported from these Chromium files, at commit 82fdee4bb47d:
//!
//! - `media/formats/mp2t/ts_packet.{h,cc}`
//! - `media/formats/mp2t/ts_section.h`
//! - `media/formats/mp2t/ts_section_psi.{h,cc}`
//! - `media/formats/mp2t/ts_section_pat.{h,cc}`
//! - `media/formats/mp2t/ts_section_pmt.{h,cc}`
//! - `media/formats/mp2t/ts_section_cat.{h,cc}`
//! - `media/formats/mp2t/descriptors.{h,cc}`
//! - `media/formats/mp2t/timestamp_unroller.{h,cc}`
//! - `media/base/bit_reader.{h,cc}`, only the operations used here
//!
//! Unit tests ported: `timestamp_unroller_unittest.cc` (`SingleStream`), with
//! the same inputs and expected values. The other mp2t unit tests were not
//! ported. `mp2t_stream_parser_unittest.cc` depends on out-of-scope components,
//! and no unit test exists for the packet, PSI, PAT, PMT, CAT or descriptor
//! code.
//!
//! # Differences from the C++
//!
//! Left out:
//! - `TsSectionPes`, `ts_section_cets_ecm`, `ts_section_cets_pssh`, the ES
//!   parsers and `Mp2tStreamParser`. They are outside this port, and the two
//!   `cets` sections are encryption-specific.
//! - Descriptor tags other than registration (5), CA (9) and private data
//!   indicator (15) are kept as raw bytes and not decoded, as in the C++.
//! - CENC CA descriptors are decoded only for the `cbcs` scheme. The PSSH
//!   system ID is read past and not returned.
//! - `EncryptionScheme` has only the `Cbcs` variant. The C++ also has
//!   `kUnencrypted` and `kCenc`.
//! - Logging (`DVLOG`, `DLOG`, `DCHECK`) is not ported. The debug-only
//!   version-number check in the PAT is not ported either, since it only logs.
//!
//! Changed:
//! - Out-parameters and `NULL` are now return values, `Option` or tuples.
//!   Callbacks are generic `FnMut` parameters. The `TsSection` and PSI virtual
//!   methods are the `TsSection` and `PsiTable` traits.
//! - `TsPacket::parse` returns `None` where the C++ `DCHECK` (a debug-only
//!   assertion) would fire on a missing sync byte. Release-build behavior is
//!   kept.
//! - `TsPacket` stores the PID as `u16` and the continuity counter as `u8`,
//!   not `uint32_t`. The payload is a borrowed `&[u8]`.
//! - `ByteQueue` is a `Vec<u8>`. The C++ `Push` can fail on allocation, which
//!   makes the parse fail. Here an out-of-memory condition aborts instead.
//! - The C++ `CHECK`s in the PMT (`CheckSub`, `CheckAdd`) become `None`. They
//!   cannot fail for input that passed the section framing.
//! - `TimestampUnroller` does not check the 33-bit input range (the C++ only
//!   `DCHECK`s it). Higher bits are carried through with wrapping arithmetic,
//!   so no input can cause a panic. Timestamps are `i64`.
//! - `BitReader` is a small bit-at-a-time reader with only the operations used
//!   here. After a failed read, `bits_available()` is 0. The C++ can still
//!   report unread bits there, but no caller reads the count after a failure.
//! - The PSI buffer stops growing at 16 KiB once a section has failed to
//!   parse. The C++ keeps appending without limit. The section parsers read at
//!   most about 5.4 KiB past a section start, so the result does not change.
//!
//! Kept, including quirks:
//! - The CRC is not checked during PSI parsing. The C++ logs a mismatch and
//!   parses anyway. `psi::crc32_is_valid` implements the same CRC for callers
//!   that want the check.
//! - Stuffing bytes in an adaptation field are not checked. Adaptation field
//!   length 183 is accepted only with no payload.
//! - A registration descriptor with no bytes after its format identifier is
//!   rejected.
//! - The PSSH PID in a CENC CA descriptor is read as 13 bits directly after
//!   the 16-byte system ID, with no reserved bits in between.
//! - When a tag or PMT PID appears more than once, the first occurrence is
//!   kept.
//! - A PSI section that fails to parse keeps its buffered bytes, and later
//!   packets are appended to them until the 16 KiB limit above. The C++ does
//!   the same without a limit.
//! - A PAT or CAT with a version that was already applied is ignored, and a
//!   PAT or CAT with current_next_indicator 0 is ignored. Both return success,
//!   as in the C++.

pub mod bit_reader;
pub mod cat;
pub mod descriptors;
pub mod pat;
pub mod pmt;
pub mod psi;
pub mod timestamp_unroller;
pub mod ts_packet;
pub mod ts_section;

pub use bit_reader::BitReader;
pub use cat::{CatTable, TsSectionCat};
pub use descriptors::{
    CaDescriptor, CencCaDescriptor, Descriptors, EncryptionScheme, RegistrationDescriptor,
};
pub use pat::{PatTable, TsSectionPat};
pub use pmt::{PmtTable, TsSectionPmt};
pub use psi::{crc32_is_valid, PsiTable, TsSectionPsi};
pub use timestamp_unroller::TimestampUnroller;
pub use ts_packet::{TsPacket, PACKET_SIZE};
pub use ts_section::{special_pid, TsSection};
