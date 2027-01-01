// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of this slice.
//!
//! Files ported, each with its own module:
//!
//! - `components/url_pattern_index/closed_hash_map.h`: [`closed_hash_map`].
//! - `components/url_pattern_index/fuzzy_pattern_matching.h` and `.cc`:
//!   [`fuzzy_pattern_matching`].
//! - `components/url_pattern_index/ngram_extractor.h`: [`ngram_extractor`].
//! - `components/url_pattern_index/string_splitter.h`: [`string_splitter`].
//! - `components/url_pattern_index/uint64_hasher.h`: [`uint64_hasher`].
//! - `components/speech/chunked_byte_buffer.h` and `.cc`: [`chunked_byte_buffer`].
//! - `components/speech/endpointer/endpointer.h` and `.cc`: [`endpointer`].
//! - `components/performance_manager/freezing/frozen_data.h` and `.cc`:
//!   [`frozen_data`].
//! - `components/performance_manager/graph/node_attached_data_storage.h` and
//!   `.cc`: [`node_attached_data_storage`].
//! - `components/performance_manager/public/freezing/cannot_freeze_reason.h`,
//!   with `CannotFreezeReasonToString` from `cannot_freeze_reason.cc`:
//!   [`cannot_freeze_reason`].
//! - `components/performance_manager/public/priority/priority.h`: [`priority`].
//!   `base::Process::Priority` is defined in that module, as no crate has it.
//! - `components/performance_manager/public/priority/max_vote_aggregator.h`:
//!   [`max_vote_aggregator`].
//! - `components/performance_manager/public/resource_attribution/cpu_measurement_delegate.h`:
//!   [`cpu_measurement_delegate`]. `base::ProcessUsageError` is defined in that
//!   module, as no crate has it.
//! - `components/history_clusters/core/history_clusters_util.h` and `.cc`:
//!   [`history_clusters_util`], except the functions listed below.
//!
//! ## State
//!
//! This crate has not been accepted, because two URL functions and four tests
//! of the history clusters, and the default CPU measurement, are not ported.
//!
//! ## Not ported
//!
//! - `CPUMeasurementDelegate::Factory::SetDelegateFactoryForTesting` and
//!   `CPUMeasurementDelegate::Factory::GetDefaultFactory`: they need the
//!   resource attribution `QueryScheduler` (364 and 174 lines), the
//!   `CPUMeasurementMonitor` (946 lines) and `base::ProcessMetrics`, which are
//!   not ported.
//! - `ComputeURLForDeduping` and `ComputeURLForDisplay`: they need the URL
//!   formatter environment (`UrlEnv`, the IDN spoof checker and UIDNA) and a
//!   `UrlFunctions` implementation for `GURL::ReplaceComponents`. Neither is a
//!   dependency of this crate.
//! - `IsTransitionUserVisible`: it needs `ui::PageTransition` from
//!   `ui-base-s1`, which is not a dependency of this crate.
//!
//! ## Tests not ported
//!
//! - `history_clusters_util_unittest.cc`, `ComputeURLForDeduping`: the function
//!   is not ported (see above).
//! - `history_clusters_util_unittest.cc`, `FilterClustersMatchingQuery`,
//!   `PromoteMatchingVisitsAboveNonMatchingVisits` and
//!   `SortClustersWithinBatchForQuery`: these match query words against the
//!   text of the URL, so they need a `GURL` with a spec. Constructing a `GURL`
//!   needs a `UrlFunctions` implementation, which is not a dependency of this
//!   crate.
//!
//! All other tests of the ported files are ported: `closed_hash_map_unittest.cc`,
//! `fuzzy_pattern_matching_unittest.cc`, `ngram_extractor_unittest.cc`,
//! `string_splitter_unittest.cc`, `chunked_byte_buffer_unittest.cc`,
//! `endpointer_unittest.cc`, and in `history_clusters_util.rs` the tests
//! `CullVisitsThatShouldBeHidden`, `CoalesceRelatedSearches` (both),
//! `SortClusters` and the four `IsShownVisitCandidate` tests. The
//! `priority`, `max_vote_aggregator` and `cpu_measurement_delegate` modules
//! have their own unit tests, which are not C++ ports.
//!
//! ## Differences from the C++
//!
//! - Texts are byte slices (`&[u8]`). A `char` of the C++ is a `u8`, and a byte
//!   of 0x80 or more is zero-extended when it is put into an N-gram. The C++
//!   sign-extends such a byte on platforms where `char` is signed; the Rust
//!   port does not depend on the platform.
//! - `find_fuzzy` returns `None` where C++ returns `std::string_view::npos`.
//! - `CreateNGramExtractor` takes the case policy as a value, not as a template
//!   argument.
//! - `KeyHasher` returns `u64`. `StdKeyHasher` uses the standard library hasher,
//!   so its hash values differ from `std::hash`; the table layout is the same.
//! - `CHECK` is an `assert!` with a `# Panics` note. `DCHECK` is a
//!   `debug_assert!`.
//! - `ClosedHashMap::operator[]` is `get_or_insert_default`, which takes the key
//!   by reference.
//! - `ChunkedByteBuffer` does not reserve the content length that a header
//!   announces: a length in the data never decides how much memory is used.
//! - `Endpointer::process_audio` returns without processing when the frame size
//!   is zero, which happens only for a sample rate below 50 Hz. The C++ loops
//!   forever in that case. `Status` values are returned as a tuple
//!   `(EpStatus, i64)` instead of through an out parameter.
//! - `NodeAttachedDataStorage` keys are `TypeId`s, which are the keys of
//!   `NodeAttachedData::get_key` in components-domain-reliability-s2. The C++
//!   keys are pointers.
//! - Frame counts of `FrozenData` wrap on overflow, as the unsigned C++ counts
//!   do. `LifecycleState` is written in `frozen_data`, since the mojom enum has
//!   no crate.
//! - `CannotFreezeReasonSet` is a small bit set with the operations used here,
//!   not `base::EnumSet`.
//! - The endpointer tests use an XorShift128+ generator written in the test
//!   code, as `base::test::InsecureRandomGenerator` has no crate.
//! - `MaxVoteAggregator` replaces `base::IntrusiveHeap` with an ordered set of
//!   the votes, and `base::ReentrantObserverList` with
//!   `chromium_base::observers::ObserverList`. Observers are `Rc`s that the list
//!   holds weakly. The aggregator is used through an `Rc`, and
//!   `get_voting_channel` takes `&Rc<Self>`.
//! - The history clusters functions take the config as a parameter where C++
//!   reads `GetConfig()`. `to_lower` is Rust's Unicode lowercase mapping, as in
//!   `query_parser`, not ICU's `base::i18n::ToLower`.
//! - The history clusters fixtures use a fixed time instead of `Time::Now()`,
//!   and leave the URLs unset where no test reads them.

pub mod cannot_freeze_reason;
pub mod chunked_byte_buffer;
pub mod closed_hash_map;
pub mod cpu_measurement_delegate;
pub mod endpointer;
pub mod frozen_data;
pub mod fuzzy_pattern_matching;
pub mod history_clusters_util;
pub mod max_vote_aggregator;
pub mod ngram_extractor;
pub mod node_attached_data_storage;
pub mod priority;
pub mod string_splitter;
pub mod uint64_hasher;
