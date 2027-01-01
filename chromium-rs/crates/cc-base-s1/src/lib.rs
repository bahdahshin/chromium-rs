// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `cc/base`, and of the small `cc`
//! files that they share a slice with: `cc/metrics`, `cc/layers`, `cc/paint`
//! and `cc/trees`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `cc/base/completion_event.h`: [`completion_event`]
//! - `cc/base/devtools_instrumentation.h` and `.cc`: [`devtools_instrumentation`]
//! - `cc/base/list_container_helper.h` and `.cc`: [`list_container_helper`]
//! - `cc/base/protected_sequence_synchronizer.h`: [`protected_sequence_synchronizer`]
//! - `cc/base/switches.h` and `.cc`: [`switches`]
//! - `cc/base/synced_property.h`: [`synced_property`]
//! - `cc/metrics/begin_main_frame_metrics.h` and `.cc`: [`begin_main_frame_metrics`]
//! - `cc/layers/deadline_policy.h` and `.cc`: [`deadline_policy`]
//! - `cc/paint/element_id.h` and `.cc`: [`element_id`]
//! - `cc/trees/task_runner_provider.h` and `.cc`: [`task_runner_provider`]
//!
//! ## Not ported
//!
//! - `kStrictLayerPropertyChangeChecking` in `cc/base/switches.h`. The header
//!   declares it, but no file of the source tree defines it, so its string is
//!   not known. It is the only row marked `missing` in this crate.
//! - Trace events. `TRACE_EVENT_*`, the perfetto flows and the traced values
//!   are not ported. Functions and scopes that only emit trace events keep their
//!   arguments and do nothing. In `devtools_instrumentation` this is everything
//!   except the image decode histograms. `BeginMainThreadFrameData` and
//!   `NeedsBeginFrameData` build the trace arguments as a `Value`, and nothing
//!   reads them. `ElementId::AddToTracedValue` only adds a trace argument.
//! - The definition of `TRACE_DISABLED_BY_DEFAULT` is not in the source tree.
//!   `base/trace_event/builtin_categories.h` documents that it adds the prefix
//!   `disabled-by-default-`, and the category strings in
//!   `devtools_instrumentation::internal::CategoryName` use that prefix.
//! - The `base::ScopedAllowBaseSyncPrimitivesOutsideBlockingScope` calls in
//!   `CompletionEvent`. They only lift a check of the C++ thread restrictions,
//!   which Rust does not have.
//!
//! ## Tests not ported
//!
//! None of the files of this slice has a C++ unit test in the source tree. The
//! tests of this crate are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `DCHECK_IS_ON()` is `cfg!(debug_assertions)`, and `DCHECK` is
//!   `debug_assert!`. Where the C++ keeps state only for DCHECKs, the Rust keeps
//!   that state in every build, and the checks depend on the build.
//! - `CHECK` is `assert!`, and the functions that can fail that way say so in
//!   their `# Panics` section.
//! - [`completion_event::CompletionEvent`] is a `Mutex` and a `Condvar`. Its
//!   automatic and manual reset policies follow `base::WaitableEvent`, where
//!   `is_signaled` resets an automatic event.
//! - [`list_container_helper`]: the blocks are `Vec<u8>`, and an element is a
//!   byte slice of the element size. The alignment is kept and reported, but
//!   the blocks are not aligned to it. Iterators hold a block index and a byte
//!   offset, and the functions that move or read them take the container. The
//!   forward iterator is named `ListIterator`, so that it does not shadow the
//!   standard `Iterator` trait. The C++ constructor is private, and the port
//!   makes it public, so that a `ListContainer` port in another crate can use
//!   it. Where the C++ would write past the last block, `allocate` returns
//!   `None`, and the DCHECK becomes a `debug_assert!`.
//! - [`deadline_policy`]: the C++ nested `DeadlinePolicy::Type` is
//!   `DeadlinePolicyType`. `ToString` is the `Display` implementation.
//! - [`element_id`]: `LayerIdToElementIdForTesting` computes the difference in
//!   64 bits. `ElementIdHash` returns the id itself, as the usual C++ `std::hash`
//!   does for integers.
//! - [`devtools_instrumentation`]: `ScopedImageDecodeTask` takes the
//!   `chromium_base::metrics::Histograms` that receives its samples as its first
//!   argument, because there is no global histogram registry. Samples are
//!   microseconds. The bucket limits are kept in the struct but not sent, since
//!   `Histograms` keeps only the samples. The start time is an `Instant`, not a
//!   `TimeTicks`.
//! - [`synced_property`]: `SyncedProperty` is a plain struct and not a
//!   `RefCounted` one. The owner decides how to share it. The group of values
//!   and deltas is the trait `PropertyGroup`.
//! - [`protected_sequence_synchronizer`]: Rust has no specialization, so the
//!   forms for `std::unique_ptr<T>` are the `...Unique` types, which return
//!   `Option<&T>` and `Option<Box<T>>`.
//! - [`task_runner_provider`]: the runners are `Arc<dyn SingleThreadTaskRunner>`
//!   and may be missing, as the C++ pointers may be null. `Create` returns a
//!   `Box`. The impl-thread override and the main-thread-blocked flag are
//!   atomics, so that the provider can be shared between threads.
//! - [`begin_main_frame_metrics`]: the enumerators that are aliases in C++ are
//!   associated constants. `BeginMainFrameReasons` is a `u64` with one bit per
//!   reason.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod begin_main_frame_metrics;
pub mod completion_event;
pub mod deadline_policy;
pub mod devtools_instrumentation;
pub mod element_id;
pub mod list_container_helper;
pub mod protected_sequence_synchronizer;
pub mod switches;
pub mod synced_property;
pub mod task_runner_provider;
