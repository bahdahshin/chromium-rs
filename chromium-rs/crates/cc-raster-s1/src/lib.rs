// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `cc/raster`, and of the small files of `cc` that
//! were in the same slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `cc/raster/lcd_text_disallowed_reason.h` and `.cc`
//! - `cc/raster/task.h` and `.cc`
//! - `cc/raster/task_category.h` (in [`task_category`])
//! - `cc/raster/task_graph_runner.h`
//! - `cc/raster/task_graph_work_queue.h` and `.cc`
//! - `cc/raster/single_thread_task_graph_runner.h` and `.cc`
//! - `cc/layers/video_frame_provider.h`
//! - `cc/resources/memory_history.h` and `.cc`
//! - `cc/animation/animation_id_provider.h` and `.cc`
//! - `cc/metrics/scroll_jank_v4_result.h`
//! - `cc/benchmarks/micro_benchmark_impl.h` and `.cc`
//! - `cc/input/scroll_utils.h` and `.cc`
//! - `cc/debug/layer_tree_debug_state.h` and `.cc`
//! - `cc/paint/skottie_resource_metadata.h` and `.cc`
//! - `cc/mojom/layer_tree_debug_state_mojom_traits.h`
//! - `cc/trees/low_latency_decider.h` and `.cc`
//!
//! ## Not ported
//!
//! - `cc/raster/task_graph_work_queue`'s trace events, and the tracing of
//!   `SingleThreadTaskGraphRunner`: tracing is left out.
//! - `SingleThreadTaskGraphRunner::declare_only_used_while_idle()`: a hint that
//!   C++ uses to save work, with no effect here.
//! - `kMaxOverlapBetweenPages` on macOS (40): only the other systems are ported.
//! - `base::FilePath` on Windows: the type keeps POSIX paths as text.
//! - `base::DefaultTickClock` as a singleton. Each [`low_latency_decider::LowLatencyDecider`]
//!   holds its own clock value.
//! - `cc::mojom::LayerTreeDebugStateDataView` and `mojo::StructTraits`: the
//!   generated code is not in `chromium-mojom`. The data view is the trait
//!   [`layer_tree_debug_state_mojom_traits::LayerTreeDebugStateDataView`].
//! - `media::VideoFrame`: [`video_frame_provider::VideoFrameProvider`] takes it as
//!   an associated type `Frame`, so that the media crates are not a dependency.
//!
//! ## Tests not ported
//!
//! No test is left out. The tests of
//! `cc/raster/task_graph_work_queue_unittest.cc` are in
//! [`task_graph_work_queue`], and the tests of
//! `cc/paint/skottie_resource_metadata_unittest.cc` are in
//! [`skottie_resource_metadata`]. The tests of
//! `cc/raster/single_thread_task_graph_runner_unittest.cc` are in
//! [`single_thread_task_graph_runner`]: they are the typed tests of
//! `cc/test/task_graph_runner_test_template.h`, `Basic`, `Dependencies`,
//! `ExternalDependency`, `Categories` and `Priority`, written for this runner.
//! Their fixture is the `Fixture` in that module.
//!
//! ## Differences from the C++
//!
//! - Tasks are `Arc<dyn Task>`, because the worker thread runs them. The virtual
//!   `RunOnWorkerThread` is the trait method. The base data is [`task::TaskBase`].
//! - The task state is a `Mutex`. The lock of the work queue is held whenever the
//!   state changes, as in C++.
//! - `TaskGraph::Node` and `TaskGraph::Edge` are [`task::TaskGraphNode`] and
//!   [`task::TaskGraphEdge`].
//! - The raw pointers from the ready queues to the task namespaces are
//!   [`task_graph_runner::NamespaceToken`]s, looked up in the map of namespaces.
//! - The heaps of `std::make_heap`, `std::push_heap` and `std::pop_heap` are the
//!   libstdc++ algorithms, so the order of equal elements is the same as with
//!   that library.
//! - The trace id of a task comes from a process-wide counter. It is not the id
//!   of `base::trace_event`.
//! - Integer arithmetic in [`scroll_utils`] wraps on overflow.
//! - The runner's `Start` takes a thread name and an optional stack size, not
//!   `SimpleThread::Options`. `Shutdown` takes `&mut self`.
//! - `base::RingBuffer`, the part used by the memory history, is in
//!   [`memory_history`].
//! - `base::PersistentHash` is written out in [`skottie_resource_metadata`].
//! - `cc::LowLatencyDeadlineState`'s atomic is an `AtomicI64`, with relaxed ordering.
//! - Tests use `Mutex` where the C++ tests use a `base::Lock`.

pub mod animation_id_provider;
pub mod file_path;
pub mod layer_tree_debug_state;
pub mod layer_tree_debug_state_mojom_traits;
pub mod lcd_text_disallowed_reason;
pub mod low_latency_decider;
pub mod memory_history;
pub mod micro_benchmark_impl;
pub mod scroll_jank_v4_result;
pub mod scroll_utils;
pub mod single_thread_task_graph_runner;
pub mod skottie_resource_metadata;
pub mod task;
pub mod task_category;
pub mod task_graph_runner;
pub mod task_graph_work_queue;
pub mod video_frame_provider;

mod heap;
