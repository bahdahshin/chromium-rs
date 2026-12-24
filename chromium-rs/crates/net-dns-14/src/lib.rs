// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parts of Chromium's `net/dns` code, ported to safe Rust.
//!
//! ## Ported files
//!
//! - `net/dns/nsswitch_reader.{h,cc}`: [`nsswitch_reader`], the reader and
//!   parser for the "hosts:" database of nsswitch.conf.
//! - `net/dns/opt_record_rdata.{h,cc}`: [`opt_record_rdata`], OPT record rdata
//!   with its options (EDE, padding and unknown options).
//! - `net/dns/record_parsed.{h,cc}`: [`record_parsed`], a parsed resource
//!   record and its rdata.
//!
//! The `RecordRdata` interface from `net/dns/record_rdata.h` is in
//! [`record_rdata`]. The constants from `net/dns/public/dns_protocol.h` that
//! these files use are in [`dns_protocol`].
//!
//! ## Not ported
//!
//! - `net/dns/mdns_client_impl.{h,cc}`: not ported. The file is mostly
//!   orchestration. It drives UDP sockets with asynchronous callbacks, the
//!   mDNS cache (`mdns_cache.h`), DNS response and query objects, timers, and
//!   observer lists. All of that is outside this slice, so porting the file
//!   would need most of the mDNS client to be written first. The logic is not
//!   simplified here.
//! - `RecordRdata` subtypes other than OPT: A, AAAA, CNAME, PTR, SRV, TXT, NSEC
//!   and HTTPS (`record_rdata.cc`, `https_record_rdata.cc`). They are outside
//!   this slice. The caller supplies them through
//!   [`record_parsed::RdataFactory`].
//! - The DNS message reader (`DnsRecordParser` in `dns_response.cc`). The
//!   caller supplies it through [`record_parsed::DnsRecordParser`]. The
//!   `DnsResourceRecord` struct that it returns is defined in
//!   [`record_parsed`].
//! - Reading `/etc/nsswitch.conf` from the file system. The caller supplies
//!   the file through [`nsswitch_reader::NsswitchFile`]. The default path is not
//!   used here.
//!
//! ## Tests not ported
//!
//! - `NsswitchReaderTest.ActualReadAndParseHosts` in
//!   `nsswitch_reader_unittest.cc`. It reads the test machine's
//!   `/etc/nsswitch.conf`, and checks the result for sane limits. A machine
//!   file is not a fixed input, so the test is not repeatable here.
//!
//! All other tests are ported with the same inputs and expected values. In
//! `record_parsed`, the DNS message reader and the CNAME, A and PTR rdata are
//! test fakes. The real ones are not in this crate.
//!
//! ## Differences from the C++
//!
//! - Feature flags are passed in as a `FeatureList`. C++ reads the global
//!   `base::FeatureList`. `kUseStructuredDnsErrors` is
//!   [`opt_record_rdata::USE_STRUCTURED_DNS_ERRORS`], with its default of
//!   disabled.
//! - Histograms go to a `chromium_base::metrics::Histograms`, not to UMA.
//! - nsswitch.conf is handled as bytes, not as text. The C++ code is also
//!   byte-based. `NsswitchReader::read_and_parse_hosts` is not virtual. Tests
//!   use the constructor that takes a file-read closure.
//! - `OptRecordRdata::Opt` and its subclasses are one `Opt` enum. The
//!   multimap of options is a `Vec` kept sorted by code. Equal codes keep
//!   insertion order, which is the same order as the C++ `std::multimap`.
//! - C++ `CHECK`s become `Option` results. `UnknownOpt::create_for_testing`
//!   returns `None` for a code that has its own type. The C++ `CHECK_IS_TEST`
//!   is not repeated.
//! - `RecordParsed::rdata<T>` returns `None` when the rdata is missing for a
//!   known type. C++ `DCHECK`s there. Known types always have rdata here, so the
//!   two match.
//! - Filtering details are read with `chromium_base::value::Value::from_json`.
//!   That reader accepts Unicode non-characters, but the C++ JSON reader
//!   rejects them. This crate rejects them after parsing, so the result matches
//!   C++.
//! - `RecordParsed::create_from` takes the factory, the feature list and the
//!   creation time as arguments. C++ uses a static function and the global
//!   feature list.
//! - `DVLOG` output for unrecognized record types is not emitted.

pub mod dns_protocol;
pub mod nsswitch_reader;
pub mod opt_record_rdata;
pub mod record_parsed;
pub mod record_rdata;
