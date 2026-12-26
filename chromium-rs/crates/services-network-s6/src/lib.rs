// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `services/network/public/cpp` and
//! `services/network/shared_dictionary`, and of `trust_tokens/operating_system_matching`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `public/cpp/resource_request.h` and `.cc`: [`resource_request`].
//! - `public/cpp/data_buffer_factory.h` and `.cc`: [`data_buffer_factory`].
//! - `public/cpp/document_isolation_policy.h` and `.cc`: [`document_isolation_policy`].
//! - `public/cpp/features.h` and `.cc`: [`features`].
//! - `public/cpp/integrity_policy.h` and `.cc`: [`integrity_policy`].
//! - `public/cpp/request_header_to_enum.h` and `.cc`: [`request_header_to_enum`].
//! - `shared_dictionary/shared_dictionary_in_memory.h` and `.cc`: [`shared_dictionary_in_memory`].
//! - `shared_dictionary/shared_dictionary_on_disk.h` and `.cc`: [`shared_dictionary_on_disk`].
//! - `trust_tokens/operating_system_matching.h` and `.cc`: [`operating_system_matching`].
//! - `public/cpp/is_potentially_trustworthy.h`: only the declarations that
//!   the header re-exports from `net`. See "Not ported" below.
//!
//! Every function in these files is ported. The C++ function list is in
//! `PORTED.tsv`.
//!
//! ## Not ported
//!
//! - `public/cpp/is_potentially_trustworthy.h` re-exports
//!   `net::IsOriginPotentiallyTrustworthy`, `net::IsUrlPotentiallyTrustworthy`
//!   and `net::SecureOriginAllowlist` from `net/base/is_potentially_trustworthy.h`.
//!   No crate in the workspace has that header, so the code is not ported.
//! - The `TRACE_EVENT` calls in the observer copy helpers of `resource_request.cc`
//!   are not ported. Tracing is not part of this crate.
//! - The Windows, Apple and Fuchsia sides of the C++ are not ported. Only the
//!   Linux and Android sides are.
//!
//! ## Tests not ported
//!
//! - `SecureOriginAllowlistTest.UnsafelyTreatInsecureOriginAsSecure`,
//!   `SecureOriginAllowlistTest.HostnamePatterns`,
//!   `SecureOriginAllowlistTest.MixOfOriginAndHostnamePatterns` and
//!   `SecureOriginAllowlistTest.Canonicalization` test
//!   `net::SecureOriginAllowlist` and `net::IsOriginPotentiallyTrustworthy`.
//!   Their implementation is `net/base/is_potentially_trustworthy.cc`, which is in
//!   no slice, and the header `net/base/is_potentially_trustworthy.h` is not
//!   ported either.
//!
//! All tests of `shared_dictionary_on_disk_unittest.cc` are ported in
//! `shared_dictionary_on_disk.rs`, with the same names in snake case and the
//! same expected values. They use a fake disk cache backend.
//!
//! ## Differences from the C++
//!
//! - `features`: a `BASE_FEATURE` takes its name from the identifier, without
//!   the `k` prefix, unless the C++ gives an explicit name. Feature state is
//!   read from a `FeatureList` passed as an argument, not from a global.
//! - `resource_request`: `ResourceRequest` is not `Clone`. Its copy is
//!   `copy_with`, which takes the `TaskQueue` that the mojo observers need.
//!   `UpdateOnRedirect` takes the `net::SiteForCookies` that the caller has
//!   converted from the redirect info. `TrustedParams` uses
//!   `IsolationInfo::is_equal_for_testing` for equality. `SocketTag` is a
//!   unit struct. The null `UnguessableToken` of the C++ is `None`.
//!   `WebBundleTokenParams` with no token and no handle is the default value.
//! - `features`: `ShouldBindNetworkContextDirectReceiver` is
//!   `should_bind_network_context_direct_receiver`. It takes the `FeatureList`,
//!   whether direct receivers are supported and whether the current thread is
//!   the IO thread, as parameters, where the C++ reads globals. The Rust
//!   reads the same three conditions in the same order.
//!   `features.h` and `features.cc` were checked name by name: all 84
//!   `BASE_FEATURE`s and 29 `BASE_FEATURE_PARAM`s, with their string names,
//!   default states, parent features and parameter defaults. The Linux value
//!   of `kDnsOverHttpsUpgrade` is enabled, as in the C++. The C++ `#include` of
//!   `net/base/mime_sniffer.h` is not needed, since no code of that file is used.
//! - `shared_dictionary_on_disk`: a dictionary whose size does not fit in an
//!   `i32` fails the entry, where the C++ passes the size to an `int`
//!   parameter. Histograms go to the [`chromium_base::metrics::Histograms`]
//!   object that is passed in.
//! - `operating_system_matching`: `IsCurrentOperatingSystem` is true only on
//!   Android, through `cfg!(target_os = "android")`, as in the C++.
//!   The Linux build returns false, as the C++ does.

pub mod data_buffer_factory;
pub mod document_isolation_policy;
pub mod features;
pub mod integrity_policy;
pub mod operating_system_matching;
pub mod request_header_to_enum;
pub mod resource_request;
pub mod shared_dictionary_in_memory;
pub mod shared_dictionary_on_disk;
