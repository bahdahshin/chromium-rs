// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files of Chromium's `chrome/browser`:
//!
//! - `contextual_cueing/features.{h,cc}`: [`contextual_cueing_features`]
//! - `devtools/devtools_file_system_indexer.{h,cc}`: [`devtools_file_system_indexer`]
//! - `dictation/metrics.{h,cc}`: [`dictation_metrics`]
//! - `glic/experimental_triggering/glic_experimental_triggering_types.h`:
//!   [`glic_experimental_triggering_types`]
//! - `glic/glic_enums.{h,cc}`: [`glic_enums`]
//! - `glic/public/glic_api_metrics.{h,cc}`: [`glic_api_metrics`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The Android-only constants `kGlicCapabilityBackgroundActuation` and
//!   `kGlicCapabilityBackgroundOptIn` (`#if BUILDFLAG(IS_ANDROID)`).
//! - `DevToolsFileSystemIndexer`'s instance count (`g_instance_count`). Each
//!   indexer owns its trigram index, so no count is needed.
//!
//! ## Tests not ported
//!
//! - `DevToolsFileSystemIndexerTest.BasicUsage` (`devtools_file_system_indexer_unittest.cc`).
//!   It indexes `chrome/test/data/devtools/indexer`, which has only
//!   `hello_world.c` in the source tree. `hello_world.html` and `hello_world.js`
//!   are not here, so the test expects three results that cannot be produced.
//!   The Rust test `basic_usage_on_the_test_data_that_is_here` runs the same
//!   calls on `hello_world.c`, with the file content copied from the tree, and
//!   checks the result for that file only.
//!
//! ## Differences from the C++
//!
//! - Callbacks must be `Send`, because they run on the UI thread after the
//!   background sequence has posted them there. The UI thread is the thread that
//!   creates the [`devtools_file_system_indexer::DevToolsFileSystemIndexer`]. It
//!   runs the callbacks through the [`chromium_base::task::RemotePoster`] that it
//!   passes in.
//! - The background sequence is one thread for the process, with a
//!   [`chromium_base::task::TaskQueue`]. The trigram index belongs to each
//!   indexer, not to the process. Two indexers do not see each other's files.
//! - File names are kept as bytes (`Vec<u8>`), and sorted by their bytes, as in
//!   C++. The search callback receives `Vec<Vec<u8>>`.
//! - `FileEnumerator` and `base::File` are traits, [`devtools_file_system_indexer::IndexFileSystem`].
//!   [`devtools_file_system_indexer::RealFileSystem`] uses `std::fs`.
//! - The histograms and user actions are thread-local, and are read with
//!   `histograms()` and `user_actions()`, as in the other ports of `metrics`.
//! - `mojom::GlicRequestEvent` of `glic.mojom` is not generated in
//!   `chromium-mojom`. Its four values are ported as
//!   [`glic_api_metrics::GlicRequestEvent`].
//! - `optimization_guide::proto::Actions` and `ActionsResult` are not in
//!   `chromium-proto`. The types that hold them are generic over them.
//! - `ToString` is `GlicHostApiRequestId::as_str`, `TaskUpdate::IsTerminalState`
//!   is `TaskUpdate::is_terminal_state`, and `operator<<` is the `Display` impl.
//! - A `base::UmaHistogramTimes` sample is in milliseconds.
//! - The indexer reads file times from the file system and does not read the
//!   wall clock.
//! - `FilePath::IsParent` is `child != parent && child.starts_with(parent)`,
//!   which compares whole components. The C++ code skips a leading `./` of the
//!   parent, so `./a` is a parent of `a/b` there; here it is not.

pub mod contextual_cueing_features;
pub mod devtools_file_system_indexer;
pub mod dictation_metrics;
pub mod glic_api_metrics;
pub mod glic_enums;
pub mod glic_experimental_triggering_types;
