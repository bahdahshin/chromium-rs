// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`.
//!
//! C++ files covered:
//!
//! - `net/base/ip_address.h` and `net/base/ip_address.cc` as [`ip_address`]
//! - `net/base/registry_controlled_domains/registry_controlled_domain.h` and
//!   `.cc` as [`registry_controlled_domain`]
//! - `net/base/schemeful_site.h` and `net/base/schemeful_site.cc` as
//!   [`schemeful_site`]
//! - `net/base/url_util.h` and `net/base/url_util.cc` as [`url_util`]
//! - `net/base/net_error_details.h` as [`net_error_details`]
//!
//! ## Not ported
//!
//! - `net/base/registry_controlled_domains/effective_tld_names-reversed-inc.cc`
//!   is generated from `effective_tld_names.dat`. The lookup of a host in
//!   that graph, `LookupSuffixInReversedSet`, is in
//!   `net/base/lookup_string_in_fixed_set.cc`, which is not in a crate. The
//!   caller supplies a [`registry_controlled_domain::SuffixSet`] instead.
//! - The process-wide graph and the lookup cache of
//!   `registry_controlled_domain.cc` (`g_graph`, `RegistryLookupCache`,
//!   `ScopedFindDomainGraphForTesting`). The cache returns the same answers
//!   without it, but it is not kept.
//! - `net/base/url_util.cc`: `AppendQueryParameter`,
//!   `AppendOrReplaceQueryParameter`, `QueryIterator`, `GetValueForKeyInQuery`,
//!   `ParseHostAndPort` and `GetIdentityFromURL`. They need `base` escaping
//!   helpers, `url::ExtractQueryKeyValue` or `url::ParseAuthority`, which are
//!   not in a crate.
//! - `net/base/net_error_details.h`: the QUIC types. `quic::QuicErrorCode` and
//!   `quic::ConnectionCloseSource` are stand-ins here, see
//!   [`net_error_details`].
//! - The tracing code: `EstimateMemoryUsage` returns the heap bytes, which are
//!   none for these inline types. The C++ tracing estimate is not kept.
//!
//! ## Tests not ported
//!
//! - `net/base/ip_address_unittest.cc` is ported in full in the `ip_address`
//!   module tests, with the same inputs and expected values.
//! - `net/base/schemeful_site_unittest.cc`,
//!   `net/base/url_util_unittest.cc` and
//!   `net/base/registry_controlled_domains/registry_controlled_domain_unittest.cc`
//!   are not ported. Their cases need the URL parser and the public suffix
//!   graph, which are not in this crate.
//!
//! ## Differences from the C++
//!
//! - `CHECK`s that abort in C++ return `None`, `false` or an empty value here,
//!   and the function documents which. `DCHECK`s are `debug_assert!`.
//! - Functions that read the global URL parser, canonicalizers or IDNA take
//!   the `deps` ([`url_s2::url_util::UrlFunctions`]) and `idna`
//!   ([`third_party_api::icu::Idna`]) arguments. The public suffix graph is a
//!   `graph` argument of type [`registry_controlled_domain::SuffixSet`].
//! - `base::PassKey` arguments that restrict a function to friend classes are
//!   left out. The functions are public.
//! - `std::string` is `Vec<u8>` where the bytes may not be UTF-8, as in the
//!   `url` crates. Hosts are ASCII once canonical, so lossy conversion is used
//!   for display only.

pub mod ip_address;
pub mod net_error_details;
pub mod registry_controlled_domain;
pub mod schemeful_site;
pub mod url_util;
