// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `components/sync` that the engine and model use:
//! `base/`, `engine/` (commit and get-updates types, bookmark update
//! preprocessing, the sync cycle snapshot, the server connection manager and
//! the `Syncer` error mapping), and `model/sync_data`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/base/progress_marker_map.{h,cc}`
//! - `components/sync/base/unique_position.{h,cc}`
//! - `components/sync/engine/bookmark_update_preprocessing.{h,cc}`
//! - `components/sync/engine/commit_and_get_updates_types.{h,cc}`
//! - `components/sync/engine/cycle/sync_cycle_snapshot.{h,cc}`
//! - `components/sync/engine/data_type_activation_response.{h,cc}`
//! - `components/sync/engine/data_type_processor.h`
//! - `components/sync/engine/net/server_connection_manager.{h,cc}`
//! - `components/sync/engine/syncer.{h,cc}`, partly (see below)
//! - `components/sync/model/sync_data.{h,cc}`
//!
//! ## Not ported
//!
//! - `Syncer::NormalSyncShare`, `ConfigureSyncShare`, `PollSyncShare`,
//!   `DownloadAndApplyUpdates`, `BuildAndPostCommits`, `HandleCycleBegin`,
//!   `HandleCycleEnd` and `GetInvalidationInfo`. They run on `SyncCycle`,
//!   `GetUpdatesProcessor`, `NudgeTracker` and the commit processors. Their
//!   sources (`sync_cycle.cc`, `get_updates_processor.cc`, `commit.cc`, and
//!   related files) are in no slice, so no crate can provide them yet.
//! - `SyncCycleSnapshot::ToValue` relies on the ICU time formatter in C++. The
//!   port takes it as the `SnapshotTextFormatter` trait.
//!
//! ## Tests not ported
//!
//! - `components/sync/engine/syncer_unittest.cc`, all 37 `TEST_P`/`TEST_F`
//!   cases of `SyncerTest`. Each drives `SyncCycle` and the commit and
//!   get-updates processors through `SyncerTestBase`, which is not ported (see
//!   above). A test of `Syncer` alone would not check the same behavior.
//!
//! ## Differences from the C++
//!
//! - Byte strings that C++ keeps in `std::string` are `Vec<u8>` here (digests,
//!   bag of chips, progress markers, specifics hash, compressed positions).
//!   Text is `String`.
//! - Traits replace classes that have no crate yet: `ObsoletePrimitives`
//!   (SHA-1, passed in as `&dyn`), `Decompressor` (the gzip paths), `Clock`,
//!   `Histograms`, `FeatureList`, `SnapshotTextFormatter`, `PostBufferTransport`
//!   and `DataTypeProcessor` (with associated types for the commit queue and
//!   request/response lists).
//! - `UniquePosition::generate_suffix` and `from_unhashed`-style helpers take
//!   the SHA-1 primitives as a parameter. `Histograms` is a parameter where C++
//!   uses the global `UmaHistogram*` functions.
//! - `CHECK` becomes `assert!`, which panics. Invalid data from the caller is
//!   never fed to a `CHECK`: invalid unique positions fall back to an empty
//!   position.
//! - The gzip branch of `UniquePosition::from_proto` needs zlib, which the
//!   repository does not have. The tests use a fake inflate for that branch, so
//!   the ToString of gzip-form positions shows `INVALID` where C++ would show the
//!   decoded value.
//! - The `DCHECK` that `Compress` input is valid bytes is not ported. The
//!   `debug_assert!` on `is_valid_compressed` output mirrors the C++ `DCHECK`.
//! - `ServerConnectionListener::OnServerConnectionEvent` takes `&self`, so the
//!   listener can keep its state behind interior mutability.
//! - `SequenceChecker` checks are not ported. Ownership in Rust prevents the
//!   cross-thread use they catch.
//! - Memory estimates come from `Vec` capacity plus a small-string-optimization
//!   rule copied from `components-sync-s1`, not from `trace_event`.
//! - The pretty-printed JSON of `SyncCycleSnapshot::to_string_pretty` and of
//!   `SyncData::to_string_debug` follows the code of `JSONWriter` in
//!   `base/json/json_writer.cc`: one member per line with a 3-space indent, an
//!   empty dictionary as a line break and an indent before its brace, lists as
//!   `[ a, b ]`, and a line break after the JSON text. No test compares
//!   this text with output of the C++ build.
//! - `DeprecatedLeftEmpty` is not in `BookmarkGuidSource`, because the C++
//!   keeps it only as a deprecated value.
//! - `SyncerErrorValueForUma` leaves out the deprecated values, as the C++
//!   comments them out.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod base;
pub mod engine;
pub mod model;
pub mod pretty_json;
