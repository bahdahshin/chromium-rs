// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`.
//!
//! C++ files covered:
//!
//! - `net/base/ip_address.h` and `net/base/ip_address.cc` as [`ip_address`]
//! - `net/base/registry_controlled_domains/registry_controlled_domain.h` and
//!   `.cc` as [`registry_controlled_domain`]. The graph is an argument, and
//!   [`registry_controlled_domain::CachedSuffixSet`] adds the lookup cache
//! - `net/base/schemeful_site.h` and `.cc` as [`schemeful_site`]
//! - `net/base/url_util.h` and `.cc` as [`url_util`]
//! - `net/base/lookup_string_in_fixed_set.h` and `.cc` as
//!   [`lookup_string_in_fixed_set`]
//!
//! ## Not ported
//!
//! - The generated public suffix graphs (`effective_tld_names-reversed-inc.cc`
//!   and the test graphs `effective_tld_names_unittest*-reversed-inc.cc`) are
//!   built from data files at build time and are not in the tree. A graph is
//!   passed as a [`registry_controlled_domain::SuffixSet`]:
//!   [`lookup_string_in_fixed_set::DafsaSuffixSet`] reads a DAFSA graph, and
//!   [`registry_controlled_domain::RuleList`] takes the rules directly.
//! - Fuzzers: `lookup_string_in_fixed_set_fuzzer.cc`,
//!   `get_domain_and_registry_fuzzer.cc`, `schemeful_site_fuzzer.cc`, and the
//!   `FUZZ_TEST` in `schemeful_site_unittest.cc`. They need the fuzzing engine.
//!
//! ## Tests not ported
//!
//! - `registry_controlled_domain_unittest.cc`: the tests that use the
//!   generated graphs `test2`, `test3` and `test4` (`TestSameDomainOrHost`,
//!   `TestDafsaTwoByteOffsets`, `TestDafsaThreeByteOffsets`), and
//!   `TestDefaultData` (which uses the built-in list).
//!   The other tests are ported with the graph of `test1`, `test5` and `test6`
//!   rebuilt from their word lists in the test module.
//! - `lookup_string_in_fixed_set_unittest.cc`: the test graphs are generated
//!   from `.gperf` files that are not in the tree. The word lists of `test1`,
//!   `test5` and `test6` are the ones that the C++ enumeration tests list, so
//!   those graphs are rebuilt from them with a small DAFSA encoder in the test
//!   module. The word lists of `test3` and `test4` are not in the tree. Their
//!   tests use the same keys and expected values, with words of the same shape
//!   that are long enough to need two-byte and three-byte offsets.
//! - The IDN cases of `Permissive` in `registry_controlled_domain_unittest.cc`
//!   and of `url_util_unittest.cc`: they are compiled only when ICU is linked,
//!   and this crate takes an [`Idna`] argument, so the tests use the ASCII
//!   cases with an `Idna` that returns no mapping.
//!
//! ## Differences from the C++
//!
//! - Functions that read the global URL parser, canonicalizer or IDNA take
//!   the `deps` and `idna` arguments. The public suffix graph is a `graph`
//!   argument of type [`registry_controlled_domain::SuffixSet`].
//! - The tests of this crate hold one lock while they run
//!   (`crate::test_serial`), because the scheme registry is process-wide and
//!   any read of it blocks later changes, as the C++ gtest runs one test at a
//!   time.

pub mod ip_address;
pub mod lookup_string_in_fixed_set;
pub mod net_error_details;
pub mod registry_controlled_domain;
pub mod schemeful_site;
pub mod url_util;

/// Serializes the tests of this crate. The scheme registry is process-wide and
/// marks itself used by any read, so tests that change it must not run beside
/// other tests, as the C++ gtest runs them one at a time.
#[cfg(test)]
pub(crate) fn test_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
