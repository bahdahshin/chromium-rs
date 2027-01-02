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
//!   [`history_clusters_util`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `CPUMeasurementDelegate::Factory::GetDefaultFactory`: defined in
//!   `cpu_measurement_delegate.cc`, which is not in this slice. Its production
//!   factory creates delegates that read the CPU time of a process with
//!   `base::ProcessMetrics`, a platform call that no crate provides and that
//!   `std` does not offer. Marked `missing` in PORTED.tsv.
//! - `CPUMeasurementDelegate::Factory::SetDelegateFactoryForTesting` is
//!   [`cpu_measurement_delegate::set_delegate_factory_for_testing`]. The graph's
//!   query scheduler and its CPU monitor are traits, and the default factory is
//!   a parameter, since `GetDefaultFactory` is not ported.
//!
//! ## Tests not ported
//!
//! All tests of the C++ unit tests of the ported files are ported, with the
//! same inputs and expected values: `closed_hash_map_unittest.cc`,
//! `fuzzy_pattern_matching_unittest.cc`, `ngram_extractor_unittest.cc`,
//! `string_splitter_unittest.cc`, `chunked_byte_buffer_unittest.cc`,
//! `endpointer_unittest.cc`, `priority_unittest.cc` (in [`priority`]),
//! `max_vote_aggregator_unittest.cc` (in [`max_vote_aggregator`], with a fake
//! of `voting::test::DummyVoteObserver`), and the 12 tests of
//! `history_clusters_util_unittest.cc`.
//!
//! The history clusters tests that match query words against URLs use a fake
//! formatter environment: an IDN conversion that accepts ASCII hosts only, an
//! IDN spoof checker that flags nothing and has no top domains, a UIDNA that
//! converts no label, and a public suffix list of `com`, `org`, `uk`, `co.uk`
//! and `appspot.com`. The URLs of the tests are ASCII, so the results are those
//! of the C++ for them. One test of `is_transition_user_visible` was written
//! here, since the C++ has no test for it.
//!
//! The `cpu_measurement_delegate` module has its own unit tests, which are not
//! C++ ports.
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
//! - `Endpointer::process_audio` processes no block when the frame size is
//!   zero, which happens only for a sample rate below 50 Hz. `Status` values
//!   are returned as a tuple `(EpStatus, i64)` instead of through an out
//!   parameter.
//! - `NodeAttachedDataStorage` keys are `TypeId`s, which are the keys of
//!   `NodeAttachedData::get_key` in components-domain-reliability-s2. The C++
//!   keys are pointers.
//! - Frame counts of `FrozenData` wrap on overflow, as the unsigned C++ counts
//!   do. `LifecycleState` is written in `frozen_data`, since the mojom enum has
//!   no crate.
//! - `CannotFreezeReasonSet` is a small bit set with the operations used here,
//!   not `base::EnumSet`.
//! - `MaxVoteAggregatorTest.LotsOfVoters` changes the vote of voter 1234 instead
//!   of a random voter, since the C++ choice of voter does not change the
//!   expected values.
//! - The endpointer tests use an XorShift128+ generator written in the test
//!   code, as `base::test::InsecureRandomGenerator` has no crate.
//! - The `ReentrantVoteOnSameContext` test catches the panic of the `CHECK`
//!   with `catch_unwind` instead of a death test. The channels and the fixture
//!   are leaked afterwards, because the aggregator is left in the middle of a
//!   notification.
//! - `MaxVoteAggregator` replaces `base::IntrusiveHeap` with an ordered set of
//!   the votes, and `base::ReentrantObserverList` with
//!   `chromium_base::observers::ObserverList`. Observers are `Rc`s that the list
//!   holds weakly. The aggregator is used through an `Rc`, and
//!   `get_voting_channel` takes `&Rc<Self>`.
//! - `compute_url_for_deduping` and `compute_url_for_display` take the
//!   formatter environment (`FormatterEnv`) as a parameter, where the C++ reads
//!   the IDN spoof checker, UIDNA and the URL environment from globals.
//! - `is_transition_user_visible` takes the raw `int32_t` transition and panics
//!   if its core type is unknown, as the C++ `PageTransitionFromInt` `CHECK`s.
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
