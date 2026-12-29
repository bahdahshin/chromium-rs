// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `services/webnn/public/cpp`,
//! `services/webnn/public/mojom`, `net/dns/public`, `net/cert` and
//! `net/disk_cache/sql`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/webnn/public/cpp/data_type_limits.{h,cc}`: [`data_type_limits`]
//! - `services/webnn/public/mojom/data_type_limits_mojom_traits.h`:
//!   [`data_type_limits_mojom_traits`]
//! - `services/webnn/public/cpp/webnn_errors.{h,cc}`: [`webnn_errors`]
//! - `net/dns/public/doh_provider_entry.{h,cc}`: [`doh_provider_entry`]. The
//!   struct `DohProviderEntry` is in `net-dns-s2`.
//! - `net/cert/merkle_consistency_proof.{h,cc}`: [`merkle_consistency_proof`]
//! - `net/disk_cache/sql/entry_db_handle.{h,cc}`: [`entry_db_handle`]
//!
//! ## Not ported
//!
//! Nothing in these files is left out. The Windows, Apple and other-system
//! branches are not in any file of this slice.
//!
//! ## Tests not ported
//!
//! The C++ unit tests of the slice are `net/dns/public/doh_provider_entry_unittest.cc`:
//! `DohProviderListTest.GetDohProviderList`, `ProviderNamesAreUnique`,
//! `UiNamesAreUniqueOrEmpty` and `NonEmptyDnsOverTlsHostnames`. They are ported
//! in [`doh_provider_entry`], with a test expander for the URI templates, since
//! the URI template library is in no crate.
//!
//! ## Differences from the C++
//!
//! - `DohProviderEntry::GetList()` needs the URI template library to validate
//!   each DoH template. That library is not in any crate, so [`doh_provider_entry::get_list`]
//!   takes it as a [`net_dns_s2::uri_template::UriTemplateExpander`]. The list is
//!   built on each call and returned by value; the C++ builds it once. A template
//!   or an IP literal that is not valid gives `None`. The C++ only has a `DCHECK`
//!   for these, and does not return an error.
//! - `ConstructForTesting` and the private constructor have their `DCHECK`s as
//!   `debug_assert!`s.
//! - `DataTypeLimits`: the mojom `Read` takes a [`data_type_limits_mojom_traits::DataTypeLimitsDataView`]
//!   trait, since the generated DataView is not in this crate. The C++ `Read`
//!   fills the struct by `&&` in place, and the Rust one returns `None` on the
//!   first field that cannot be read.
//! - `SupportedDataTypes` in `services-webnn-s2` has no `Remove`. It is done with
//!   `retain_all`, which keeps every other type.
//! - `webnn_errors`: the `CHECK`s are `assert!`s and the `NOTREACHED()`s are
//!   panics, both documented on each function.
//! - `MerkleConsistencyProof`: the C++ `std::string` fields hold binary data, so
//!   the log ID and the nodes are `Vec<u8>`.
//! - `EntryDbHandle` is `Rc`-shared, its methods take `&self`, and its
//!   `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are not made. An `Rc` is not
//!   `Send`, so the handle stays on one thread.

pub mod data_type_limits;
pub mod data_type_limits_mojom_traits;
pub mod doh_provider_entry;
pub mod entry_db_handle;
pub mod merkle_consistency_proof;
pub mod webnn_errors;
