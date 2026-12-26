// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the second part of Chromium's `components/trusted_vault`, and
//! of files of `components/subresource_filter`, `components/omnibox` and
//! `components/leveldb_proto` that the same slice holds.
//!
//! The C++ files of this slice:
//! `components/trusted_vault/domain_state_handler.h`,
//! `components/trusted_vault/enrollment_handler.h`,
//! `components/trusted_vault/proto_time_conversion.h` and `.cc`,
//! `components/trusted_vault/securebox.h` and `.cc`,
//! `components/trusted_vault/trusted_vault_connection.h` and `.cc`,
//! `components/trusted_vault/trusted_vault_crypto.h` and `.cc`,
//! `components/subresource_filter/core/browser/subresource_filter_constants.h` and `.cc`,
//! `components/subresource_filter/core/common/activation_decision.h`,
//! `components/subresource_filter/core/common/common_features.h` and `.cc`,
//! `components/subresource_filter/core/common/ruleset_config.h`,
//! `components/subresource_filter/core/common/constants.h` and `.cc`,
//! `components/subresource_filter/core/common/load_policy.h` and `.cc`,
//! `components/subresource_filter/core/common/memory_mapped_ruleset.h` and `.cc`,
//! `components/omnibox/browser/autocomplete_scheme_classifier.h`,
//! `components/omnibox/browser/history_match.h` and `.cc`,
//! `components/omnibox/browser/omnibox_event_global_tracker.h` and `.cc`,
//! `components/omnibox/browser/tailored_word_break_iterator.h` and `.cc`,
//! `components/leveldb_proto/internal/leveldb_proto_feature_list.h` and `.cc`,
//! `components/leveldb_proto/public/shared_proto_database_client_list.h` and `.cc`.
//!
//! ## Not ported
//!
//! - `components/omnibox/browser/omnibox_event_global_tracker.cc`: `GetInstance`.
//!   It is a `base::Singleton` of `OmniboxLog`, a class that no crate has. The
//!   tracker is generic over the log type, and the caller creates it.
//! - `components/subresource_filter/core/common/common_features.h`:
//!   `kDelayUnsafeAds`, `kInsecureDelayParam` and `kNonIsolatedDelayParam` are
//!   declared, but their definitions are in a file that is not in the source
//!   tree.
//! - The crypto primitives of SecureBox and the trusted vault proofs are the
//!   trait [`securebox::SecureBoxCrypto`], which the caller supplies. No crate
//!   in this workspace provides AES-GCM, NIST P-256 or HKDF, so no real
//!   implementation is here, and the known-answer tests of the C++ cannot run.
//! - The `TrustedVaultConnection` implementation (the HTTP requests) is not in
//!   this slice. Only its interface is here.
//! - The UMA enums of `components/trusted_vault/trusted_vault_histograms.h` are
//!   not in a crate. The handler traits take them as associated types.
//!
//! ## Differences from the C++
//!
//! - `ProtoDbType::LAST` is a sentinel in C++. The Rust arrays are slices, so
//!   the sentinel is not a variant.
//! - `ShouldUseSharedDB` takes the feature list as an argument, instead of
//!   reading the process-wide `base::FeatureList`.
//! - `MemoryMappedRuleset` reads the file into memory. This crate has no
//!   `unsafe` code, so it does not map the file.
//! - `TailoredWordBreakIterator` takes the word break services as a constructor
//!   argument. Its tests use a stand-in for ICU's word rules, so they check the
//!   tailoring of the breaks, not ICU's own breaks.
//! - The `std::unique_ptr` results of SecureBox are owned values.
//!
//! ## Tests not ported
//!
//! The C++ tests whose expected values are known answers of the real primitives
//! are not ported, because this crate has no real AES-GCM, P-256 or HKDF:
//! `securebox_unittest.cc`: `SecureBoxTest.ShouldDecryptTestVectors` and
//! `ShouldDecryptTestVectorsInSymmetricMode`; and
//! `trusted_vault_crypto_unittest.cc`: `TrustedVaultCrypto.ShouldUnwrapKnownWireFormatProductKey`
//! and `ShouldWrapProductKeyInKnownWireFormat`, which open the wrapped key with
//! an independent AES-GCM.
//!
//! The other C++ tests are ported, with the same inputs and expected values.
//! The crypto tests run on the fake of `test_support`, which checks the format
//! and the logic, not the primitives.

pub mod activation_decision;
pub mod autocomplete_scheme_classifier;
pub mod common_features;
pub mod constants;
pub mod domain_state_handler;
pub mod enrollment_handler;
pub mod history_match;
pub mod leveldb_proto_feature_list;
pub mod load_policy;
pub mod memory_mapped_ruleset;
pub mod omnibox_event_global_tracker;
pub mod proto_time_conversion;
pub mod ruleset_config;
pub mod securebox;
pub mod shared_proto_database_client_list;
pub mod subresource_filter_constants;
pub mod tailored_word_break_iterator;
pub mod trusted_vault_connection;
pub mod trusted_vault_crypto;

#[cfg(test)]
mod test_support;
