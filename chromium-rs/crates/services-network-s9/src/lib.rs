// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ slice of `services/network` used for CORS origin
//! access, Mojo data pipe adapters, the shared dictionary cache, copy-or-move
//! hooks and trust tokens.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/network/public/cpp/cors/origin_access_entry.{h,cc}`
//! - `services/network/public/cpp/cors/origin_access_list.{h,cc}`
//! - `services/network/public/cpp/net_adapters.{h,cc}`
//! - `services/network/public/cpp/source_stream_to_data_pipe.{h,cc}`
//! - `services/network/shared_dictionary/shared_dictionary_cache.{h,cc}`
//! - `services/network/trust_tokens/trust_token_persister.h`
//! - `services/network/trust_tokens/in_memory_trust_token_persister.{h,cc}`
//! - `services/network/trust_tokens/trust_token_store.{h,cc}`
//! - `storage/browser/file_system/copy_or_move_hook_delegate.{h,cc}`
//!
//! ## Not ported
//!
//! - `services/network/trust_tokens/sqlite_trust_token_persister.{h,cc}`: the
//!   `SqliteTrustTokenPersister` class. Its implementation file is in no slice,
//!   so the two SQLite instantiations of the persister tests are not ported.
//!
//! ## Tests not ported
//!
//! - `trust_token_persister_unittest.cc`: the `NoDatabaseSqliteTrustTokenPersisterFactory`
//!   and `EndToEndSqliteTrustTokenPersisterFactory` instantiations run the
//!   tests on `SqliteTrustTokenPersister`, which is not in any slice. The
//!   `InMemoryTrustTokenPersisterFactory` instantiation is ported in
//!   `trust_token_persister_tests.rs`, with all 19 typed tests. The proto
//!   `EqualsProto` checks are replaced by `==` on the generated proto types.
//!
//! The other C++ tests of these files are ported: 10 in
//! `origin_access_entry_unittest.cc`, 10 in `origin_access_list_unittest.cc`,
//! 7 in `net_adapters_unittest.cc`, 6 in `source_stream_to_data_pipe_unittest.cc`
//! (five parameterized tests, each of which runs over its six parameter sets in
//! one function, and one plain test), and 32 in `trust_token_store_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - Unit tests use a subset of the public suffix list: `com`, `appspot.com`
//!   and `*.compute.amazonaws.com`. The real list is not in the source tree.
//! - `OriginAccessEntry::matches_origin` returns `DoesNotMatchOrigin` for an
//!   origin host that is not valid UTF-8. The C++ compares the bytes. For an
//!   entry with an empty host, which matches every host, the C++ returns
//!   `kMatchesOrigin` where this port returns `kDoesNotMatchOrigin`. Canonical
//!   origin hosts are ASCII, so no real origin differs.
//! - Origins from `url::Origin` have no nonce, so the mojom conversion sets
//!   `nonce_if_opaque` to `None`. The nonce accessor is private in the Rust
//!   `url` port.
//! - Registry lookups take the URL, IDNA and public suffix dependencies in a
//!   `CorsDeps` value instead of process globals.
//! - The trust token store reads time from a `TrustTokenClock` trait instead
//!   of `base::Time::Now()`. `SystemClock` is the default and `TestClock` is
//!   used in tests.
//! - Trust token and key matchers take `&[u8]`, because trust token keys are
//!   binary and not UTF-8 strings.
//! - The shared dictionary cache has its own LRU cache, because the one in
//!   `net-http-s3` is private to that crate.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` in the copy-or-move hook delegate is
//!   not ported. Rust does not need the sequence check to be safe.
//! - Mutating methods take `&mut self`. The C++ interfaces are sequence-bound
//!   and use `std::unique_ptr` callbacks, which are plain values here.
//! - `CHECK` failures in C++ become panics, documented under `# Panics` on
//!   the functions that have them.
//! - The data pipe is a set of traits, `DataPipeProducerHandle` and
//!   `DataPipeConsumerHandle`, which the caller implements. Their two-phase
//!   operations copy bytes: `begin_write_data` gives a size, not a span of the
//!   pipe's memory, and `end_write_data` takes the bytes that are committed.
//!   The `mojo::SimpleWatcher` is the `SimpleWatcher` trait. Its owner calls
//!   `SourceStreamToDataPipe::on_data_pipe_writable` when the watcher fires.
//! - `NetToMojoIOBuffer::span` is empty, since a borrowed slice cannot be
//!   returned from the buffer that a write shares. Net code writes with
//!   `IOBuffer::fill`. `MojoToNetIOBuffer` keeps a copy of the bytes it reads.
//!   `StagingBuffer::bytes` and the `bytes` methods of the pending buffers give
//!   copies of their bytes. The `begin` and `end` of the C++ pending buffers,
//!   which make them ranges, are not ported.
//! - `NetToMojoIOBuffer::new` with an offset past the end of the write gives an
//!   empty view. The C++ `subspan` has a check for that offset, which this port
//!   does not have.
//! - `MojoToNetPendingBuffer::size` gives `u32::MAX` for data longer than that.
//!   The C++ constructor has a `CHECK_LE` for that length, which this port does
//!   not have.
//! - `begin_write` takes the `FeatureList` that it reads
//!   `STAGE_NET_TO_MOJO_BUFFER` from, and not a global. Given `None` for the
//!   handle, it returns `FailedPrecondition`.
//! - `SourceStreamToDataPipe` has no branch for an unexpected result of
//!   `BeginWrite`. `MojoResult` has three variants, and each one has a branch.
//! - `SourceStreamToDataPipe` requires that the completion callback of the
//!   source does not run inside `read`. The `SourceStream` contract returns the
//!   result of a synchronous read and does not call the callback. If the
//!   callback did run inside `read`, the source would be missing while the
//!   copy checks `may_have_more_bytes`, and the copy would end early.
//! - `CompleteRead` on a `MojoToNetPendingBuffer` whose pipe was released does
//!   nothing.
//! - `SourceStreamToDataPipe::transferred_bytes` is a `u64`, not a
//!   `base::ByteSize`.
//! - The `MockSourceStream` of `net/filter/mock_source_stream` is in no slice.
//!   Its read logic is in `source_stream_to_data_pipe_tests.rs`, as a test helper.

// `Origin` and `SuitableTrustTokenOrigin` hold a `Cell` for the nonce cache. Their
// `Ord` compares serialized origins and never reads the cell, so they are sound
// as `BTreeMap` keys, as the C++ `std::map` keys are.
#![allow(clippy::mutable_key_type)]

pub mod copy_or_move_hook_delegate;
pub mod in_memory_trust_token_persister;
pub mod net_adapters;
pub mod origin_access_entry;
pub mod origin_access_list;
pub mod shared_dictionary_cache;
pub mod source_stream_to_data_pipe;
pub mod trust_token_persister;
pub mod trust_token_store;

#[cfg(test)]
mod net_adapters_tests;
#[cfg(test)]
mod source_stream_to_data_pipe_tests;
#[cfg(test)]
mod trust_token_persister_tests;
#[cfg(test)]
mod trust_token_store_tests;

#[cfg(test)]
pub(crate) mod test_util {
    use net_base_s1::registry_controlled_domain::RuleList;
    use third_party_api::icu::Idna;
    use url_parse_s1::Url;

    use crate::origin_access_entry::CorsDeps;

    /// IDNA for hosts that are already ASCII: the mapping leaves them as they are.
    pub(crate) struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    /// A public suffix list with the rules that the tests use. The real list is
    /// not in the source tree: `com` is public, and `appspot.com` and the
    /// wildcard `*.compute.amazonaws.com` are private.
    pub(crate) fn suffix_rules() -> RuleList {
        RuleList::new(&["com"], &["appspot.com", "*.compute.amazonaws.com"])
    }

    /// Calls `f` with the dependencies of the tests.
    pub(crate) fn with_deps<R>(f: impl FnOnce(&CorsDeps<'_, Url<'_>>) -> R) -> R {
        let url = Url::default();
        let idna = NoIdna;
        let suffixes = suffix_rules();
        f(&CorsDeps {
            url: &url,
            idna: &idna,
            suffixes: &suffixes,
        })
    }
}
