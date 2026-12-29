// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the sync point and task graph files of Chromium's
//! `gpu/command_buffer/service`, and of the IndexedDB backing store interface.
//!
//! C++ files covered:
//! - `gpu/command_buffer/service/sync_point_manager.h` and `.cc`, in
//!   [`sync_point_manager`]. Complete, with the functions and types of both
//!   files.
//! - `gpu/command_buffer/service/task_graph.h` and `.cc`, in [`task_graph`].
//!   Complete, with the functions and types of both files.
//! - `content/browser/indexed_db/instance/backing_store.h`, in
//!   [`backing_store`]. The interface only: its `.cc` is in no slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//! - `content/browser/indexed_db/instance/backing_store.cc`: it is in no slice.
//!   The header is ported as traits in [`backing_store`]. The blink types that
//!   the header uses have no crate, so they are the associated types of
//!   [`backing_store::Types`].
//!
//! ## Tests not ported
//! - `gpu/command_buffer/service/sync_point_manager_unittest.cc`: all 17
//!   `TEST_P`s are ported. Each one that runs with both values of the feature
//!   flag is two `#[test]` functions, so there are 27 tests.
//! - `gpu/command_buffer/service/task_graph_unittest.cc`: all 10 `TEST_F`s of
//!   `TaskGraphTest` are ported. The fixture runs on a fake mock clock and
//!   task runner in the test module of [`task_graph`].
//! - `content/browser/indexed_db/instance/backing_store_unittest.cc`: all 14
//!   tests (`BackingStoreTest`, `BackingStoreTestWithExternalObjects` and
//!   `BackingStoreMigrationTest`) are not ported. Each one runs through the
//!   fixture `BackingStoreTestBase` (or `BackingStoreWithExternalObjectsTestBase`),
//!   whose implementation is `content/browser/indexed_db/instance/backing_store_test_base.cc`,
//!   which is in no slice. That fixture creates a `BucketContext` and a LevelDB or
//!   SQLite backing store. Those are implemented in other slices that have no
//!   crate (`sqlite/backing_store_impl.cc`, `backing_store_util.cc`, and the
//!   LevelDB store), so this slice has only the interface in [`backing_store`].
//!
//! ## Differences from the C++
//! - The sync point objects are `Arc`s. The manager is created with
//!   [`sync_point_manager::SyncPointManager::new`], which returns an `Arc`, and
//!   the order data and client states point back to it with a `Weak`.
//! - `features::IsSyncPointGraphValidationEnabled()` is read by the caller and
//!   passed to `SyncPointManager::new`.
//! - UMA histograms go to the `FenceSyncHistograms` trait. The default records
//!   nothing. The C++ `GPU.FenceSyncRelease.GraphValidation.ForceReleaseNamespace`
//!   also passes the number of namespaces as the histogram boundary. The trait
//!   takes only the sample.
//! - `SetSuppressFatalLogForTesting` takes `&self` and is an atomic flag.
//! - The task graph is a `Mutex` around `task_graph::GraphState`, which is what
//!   `lock_` guards. The methods that need the lock are reached through the
//!   guard from `TaskGraph::lock`.
//! - Tasks are closures that take a `FenceSyncReleaseDelegate` when they run.
//!   `Sequence::begin_task` copies the delegate with the release of the task,
//!   which is what the C++ `release_delegate_` holds at that time.
//! - Time comes from a `TaskGraphClock`, in place of `base::TimeTicks::Now()`.
//!   The validation timer is a `RetainingOneShotTimerHolder`.
//! - The concurrency time of a running sequence is kept in the
//!   `ConcurrencyTracker` while the sequence runs. The C++ keeps it in the
//!   sequence. Nothing reads it outside that time.
//! - `Sequence::last_task_concurrency_ratio` is an accessor for the subclasses
//!   that read the C++ member. The C++ header of this slice has no accessor.
//! - `OnFrontTaskUnblocked` is a method with the empty body of the C++ base
//!   class. The C++ subclasses that override it are not in this crate.
//! - `ScopedSyncPointClientState` holds a `Weak` of the graph, so it does not
//!   keep the graph alive. A reset after the graph is gone does nothing.
//! - Move assignment of `ScopedSyncPointClientState` resets the object it
//!   replaces, so the sync point client state that it held is destroyed.
//! - `DestroySequence` and `CreateSyncPointClientState` on an unknown sequence
//!   return `false` and `None`, and do nothing else.
//! - `base::ThreadChecker` checks, tracing, `DVLOG` and `LOG` messages are left
//!   out. `LOG(ERROR)` for a wait without a release, and for a circular wait,
//!   is left out. `DCHECK` and `LOG(DFATAL)` become `debug_assert!`, and `CHECK`
//!   becomes `assert!` with a `# Panics` note.

pub mod backing_store;
pub mod sync_point_manager;
pub mod task_graph;
