// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `net/dns`, `net/disk_cache/sql` and `net/filter`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `net/dns/public/dns_over_https_server_config.{h,cc}`: [`dns_over_https_server_config`].
//! - `net/dns/public/dns_over_https_config.{h,cc}`: [`dns_over_https_config`].
//! - `net/dns/public/doh_provider_entry.h`: only the data of `DohProviderEntry`,
//!   in [`doh_provider_entry`]. Its list, `GetList()`, is in
//!   `doh_provider_entry.cc`, which is in no slice.
//! - `net/dns/dns_util.{h,cc}`: [`dns_util`].
//! - `net/dns/dns_hosts.{h,cc}`: [`dns_hosts`].
//! - `net/dns/dns_config.{h,cc}`: [`dns_config`].
//! - `net/disk_cache/sql/eviction_candidate_aggregator.{h,cc}`:
//!   [`disk_cache::sql::eviction_candidate_aggregator`].
//! - `net/filter/filter_source_stream.{h,cc}`: only `ParseEncodingType` and
//!   `GetContentEncodingTypes`, in [`filter::filter_source_stream`].
//!
//! ## Not ported
//!
//! - `FilterSourceStream` and `CreateDecodingSourceStream`. The class writes
//!   decoded bytes into the buffer that a caller passes to `Read`. Here that
//!   buffer is shared, and `net_base_s4::io_buffer::IOBuffer::fill` stores data
//!   only once, so a stream cannot write into it in pieces. The brotli, gzip and
//!   zstd source streams are not ported either.
//! - `DohProviderEntry::GetList()` and `DohProviderEntry::ConstructForTesting`.
//!   The list is in `doh_provider_entry.cc`, which is in no slice. Functions
//!   that need the list take it as a slice.
//! - The URI template library, `net/third_party/uri_template`. It is taken as
//!   the trait [`uri_template::UriTemplateExpander`], which the caller supplies.
//! - `SqlPersistentStore` and `net/android/network_library.h`. The eviction
//!   aggregator takes the store's ID types as type parameters, and its shard IDs
//!   through the trait `ShardId`.
//! - The Android branch of `dns_util.cc` and the POSIX `ifaddrs` includes.
//!
//! ## Tests not ported
//!
//! - `net/dns/dns_hosts_unittest.cc`, `DnsHostsTest.ParseHosts`, without its
//!   line `127.0.0.5 fóó.test` and the entry `xn--f-vgaa.test`. That name is
//!   canonicalized with IDNA through the `Idna` trait, and no IDNA
//!   implementation is in the tree. The other twelve tests are ported.
//! - `net/dns/public/dns_over_https_server_config_unittest.cc`,
//!   `ValidWithGet`, `ValidWithPost` and `Invalid`. They use template
//!   expressions (`{?dns,extra}`, `{/dns}`, `{?query}`, `{{?dns}}`, and `{dns}`
//!   in the host) that the test stand-in for the URI template library does not
//!   expand, so their results depend on the library. The other eight tests are
//!   ported.
//! - `net/filter/filter_source_stream_unittest.cc`, 11 of 12 tests. They run
//!   `FilterSourceStream` subclasses, which are not ported. The
//!   `GetContentEncodingTypes` test is ported.
//!
//! ## Differences from the C++
//!
//! - The URI template library is a trait. Every function that expands a template
//!   takes a [`uri_template::UriTemplateExpander`].
//! - `GetHttpsHost` gives the scheme and host with the GURL parser,
//!   `url_parse_s1::gurl`, instead of canonicalizing by hand before the scheme
//!   registry is ready.
//! - `DnsOverHttpsConfig::ToString` pretty-prints JSON with the layout of
//!   `JSONWriter` with `OPTIONS_PRETTY_PRINT`: three spaces per level, a list
//!   on one line as `[ a, b ]`, and keys in sorted order, as in `base::Value`.
//! - The DoH config tests use `uri_template::test_support::SubsetExpander`,
//!   a test-only stand-in for the URI template library. It expands literal
//!   templates and `{?dns}`, and nothing else. These tests check this crate's
//!   logic on those templates, not the library's expansion.
//! - The `dns_util` tests run on three entries copied from
//!   `doh_provider_entry.cc`, not on the whole list.
//! - `ParseHosts` skips a hostname that is not valid UTF-8, because the host
//!   canonicalizer takes text. It also needs an `Idna` argument, since the C++
//!   calls ICU directly.
//! - The eviction aggregator takes a `Clock` in its constructor, in place of
//!   `base::TimeTicks::Now()`. Its task runners are the trait `ShardTaskRunner`,
//!   which can post `Send` tasks and says whether the caller is on the runner's
//!   sequence. `std::sort` does not keep ties in order, but `sort_by` here is
//!   stable, so tied candidates can be selected in a different order.
//! - `DnsQueryTypeToQtype` returns `None` for `Unspecified`, where the C++ has
//!   `NOTREACHED()`. `CreateNamePointer` checks its `offset` with
//!   `debug_assert!`, as the C++ does with `DCHECK`.
//! - The eviction aggregator adds the sizes of the selected entries with
//!   saturation, so the total stops at `i64::MAX` instead of overflowing.
//! - `DnsConfig::operator==` is `PartialEq`, which compares the hosts as
//!   `Equals` does.

pub mod disk_cache;
pub mod dns_config;
pub mod dns_hosts;
pub mod dns_over_https_config;
pub mod dns_over_https_server_config;
pub mod dns_util;
pub mod doh_provider_entry;
pub mod filter;
pub mod uri_template;
