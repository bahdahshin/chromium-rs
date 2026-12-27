// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/engine`,
//! `components/sync/protocol` and `components/policy/core/common` in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/engine/commit_contribution.h`: [`engine::commit_contribution`].
//! - `components/sync/engine/commit_contribution_impl.h` and `.cc`:
//!   [`engine::commit_contribution_impl`].
//! - `components/sync/engine/commit_queue.h`: [`engine::commit_queue`].
//! - `components/sync/engine/sync_cycle_event.h` and `.cc`:
//!   [`engine::sync_cycle_event`].
//! - `components/sync/engine/data_type_connector_proxy.h` and `.cc`:
//!   [`engine::data_type_connector_proxy`].
//! - `components/sync/engine/debug_info_event_listener.h` and `.cc`:
//!   [`engine::debug_info_event_listener`].
//! - `components/sync/engine/sync_status_tracker.h` and `.cc`:
//!   [`engine::sync_status_tracker`].
//!
//! ## Not ported
//!
//! - `components/sync/protocol/proto_memory_estimations.h` and `.cc`: the memory
//!   estimator is already in `components-sync-s5` (`src/proto_memory_estimations.rs`).
//!   This crate does not repeat it; `PORTED.tsv` marks those rows as missing here.
//! - `components/policy/core/common/policy_map.h` and `policy_map.cc` are in no
//!   slice, so `SchemaMap::FilterBundle` takes a [`schema_map::PolicyMapFilter`]
//!   trait that stands in for `PolicyMap`.
//! - The `DLOG`, `DVLOG` and `LOG` lines of `commit_contribution_impl.cc` and
//!   `debug_info_event_listener.cc`: logging is not ported.
//! - The sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`) of the sync status
//!   tracker and the debug info listener: they are used from one thread.
//!
//! ## Tests not ported
//!
//! The other C++ tests are ported into `#[cfg(test)]` modules with the same
//! inputs and expected values, except for the parts named here. Not ported, in
//! `schema_map_unittest.cc`:
//!
//! - `LegacyComponents` and `FilterBundleInvalidatesPolicies`: they build bundles
//!   of real `PolicyMap` entries, and `policy_map.cc` is in no slice. The
//!   behaviour that they check, which is that unknown policies of a known
//!   component are dropped or marked invalid, is covered by
//!   `filter_bundle_drops_or_marks_invalid_policies`, with a fake policy map
//!   and different inputs.
//! - `FilterBundle`: ported as `filter_bundle_keeps_valid_values_and_drops_the_rest`
//!   with the values of the C++ test. The C++ also compares the messages and the
//!   conflicts that `PolicyMap` keeps (`AddMessage`, `AddConflictingPolicy`,
//!   merges of bundles), which the fake map does not hold, so they are not
//!   checked.
//!
//! ## Differences from the C++
//!
//! - The histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   given to [`engine::commit_contribution_impl::CommitContributionImpl::new`],
//!   in place of the global UMA functions.
//! - Generated entity ids are random version 4 UUIDs from `SystemRandom`, which
//!   is not a cryptographic generator. Ids are not secrets.
//! - `CommitContributionImpl` keeps its response callbacks as boxed `FnOnce`.
//!   Running or resetting them takes them out of the struct, as `std::move` and
//!   `Reset` do in C++.
//! - A commit response with fewer entries than the commit is treated as invalid,
//!   and its contribution fails with a protocol violation.
//! - `DataTypeConnectorProxy` posts to a [`chromium_base::task::RemotePoster`]
//!   instead of a `SequencedTaskRunner`, and holds the connector behind a
//!   `Mutex`, so that the connector can be called from another thread.
//! - `DebugInfoEventListener` keeps its state in a `RefCell`, because the
//!   observer traits take `&self`.
//! - `SyncStatusTracker` calls its callback with `&SyncStatus` in place of a
//!   `RepeatingCallback`. Sums of counters saturate instead of overflowing.
//! - `SchemaRegistry` is shared through `Rc` and `Weak`, and observers are held
//!   as `Weak<dyn ...>`. Notification runs over a snapshot of the observer list.
//! - `SchemaRegistry::new` assumes that `ENABLE_EXTENSIONS_CORE` is set, so the
//!   extension domains are not ready at the start. The C++
//!   `#if !BUILDFLAG(ENABLE_EXTENSIONS_CORE)` block is left out. The build flag
//!   is not in the source tree, so this is not checked.
//! - When two tracked registries publish the same component, the combined
//!   registry takes the one of the registry that was tracked last. The C++
//!   order of its `std::set` of pointers is not defined.
//! - `CombinedSchemaRegistry::unregister_component` of a component that is not
//!   registered, and the shutdown of a registry that is not tracked, panic, as
//!   the C++ `NOTREACHED()` does.
//! - `PopulateCommitProto` panics when a client tag hash is not UTF-8. The
//!   protocol field is a Rust `String` here, while the C++ stores the bytes.

pub mod engine;

pub mod schema_map;
pub mod schema_registry;
