// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `net/dns`: `dns_response` and `record_rdata`.
//!
//! The C++ files covered are `net/dns/dns_response.h`, `net/dns/dns_response.cc`,
//! `net/dns/record_rdata.h` and `net/dns/record_rdata.cc`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! * `net/dns/dns_query.h`: the C++ `DnsQuery` class is not in any crate. Its
//!   role is the [`dns_response::DnsQuery`] trait, which has the same methods
//!   that this code uses. The tests implement the trait with a small test
//!   double.
//! * `net/dns/dns_test_util.h`: only its constants (`kT0...`) and
//!   `BuildTestOptRecord` are copied into the tests. Its other helper functions
//!   are not ported.
//! * `net/dns/dns_response_result_extractor`: this code does not use it, so it
//!   is not ported.
//! * The `DnsRecordParser` and `DnsResponse` classes are ported, but only the
//!   parts that the two C++ files define. Nothing outside those two files is
//!   ported.
//!
//! ## Tests not ported
//!
//! All 58 TESTs in `net/dns/dns_response_unittest.cc` (48) and
//! `net/dns/record_rdata_unittest.cc` (10) have a Rust counterpart. Some are
//! changed as described below. Two TEST names are written differently in Rust:
//! `CreateNsecRecordWithEmptyBitmapReturnsNull` and
//! `CreateNsecRecordWithOversizedBitmapReturnsNull` are
//! `create_nsec_record_with_..._returns_none`, because Rust uses `Option`
//! instead of a null pointer. The C++ TEST `NoanglingPtrOnMoveConstructor` has
//! a typo in its name. The Rust name is `no_dangling_ptr_on_move_constructor`.
//!
//! ## Differences from the C++
//!
//! * `DnsRecordParser` borrows the packet as `&[u8]`. The C++ keeps a pointer
//!   into the buffer. The offset of a name is found from the pointer into the
//!   packet, so the parser has no separate pointer state.
//! * `DnsResourceRecord` owns its name and its owned RDATA as `Vec<u8>`. A
//!   record read from a packet also keeps a view of its RDATA in the packet.
//!   Names are bytes, not `std::string`. A name that is not valid UTF-8 is
//!   refused when a response is written, because it cannot be checked as a
//!   dotted name.
//! * `DnsQuery` is a trait. The tests use a test double, and one test builds
//!   the query from a raw packet.
//! * `DnsResponse::with_length` uses a buffer that is filled once. The C++
//!   allows partial reads from TCP. That is not ported in this crate.
//! * `MalformedThenValid_NoTailAccumulated` builds a new response for the
//!   valid packet, because a buffer that is filled once cannot be filled
//!   again.
//! * The `NoDanglingPtr` move tests check the values after a move or copy.
//!   In Rust a moved-from value cannot be used, so the test checks that the
//!   value that remains is still correct.
//! * C++ `CHECK` becomes `assert!`, and C++ `DCHECK` becomes `debug_assert!`.
//!   The public functions that can fail a `CHECK` document this under
//!   `# Panics`. The `DCHECK`s are not listed one by one.
//! * Errors in data read from the network return `None` or `false`. They do
//!   not panic.

pub mod dns_response;
pub mod record_rdata;
