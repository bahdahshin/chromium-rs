// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the memory instrumentation graph and conversion code in
//! `services/resource_coordinator/memory_instrumentation`.
//!
//! ## C++ files covered
//!
//! - `graph.h`, `graph.cc`: [`graph`]. The dump graph arena, its processes,
//!   nodes and edges, and the pre-order and post-order walks.
//! - `global_dump_graph_converter.h`, `global_dump_graph_converter.cc`:
//!   [`global_dump_graph_converter`]. Copies the Perfetto global node graph
//!   into a [`graph::GlobalDumpGraph`].
//! - `memory_dump_map_converter.h`, `memory_dump_map_converter.cc`:
//!   [`memory_dump_map_converter`]. Converts per-process dumps to the Perfetto
//!   raw memory node map.
//! - `aggregate_metrics_processor.h`, `aggregate_metrics_processor.cc`:
//!   [`aggregate_metrics_processor`]. The computation of the resident native
//!   code size. The trace event and the file write are not included.
//! - `switches.h`, `switches.cc`: [`switches`].
//! - `queued_request.h`, `queued_request.cc`: [`queued_request`]. Only the
//!   request arguments, the pending response key, and the rules for the map
//!   option and the OS dump flags. See "Not ported".
//!
//! ## Not ported
//!
//! - `chrome_graph_processor.h`, `chrome_graph_processor.cc`: a thin wrapper.
//!   It calls the Perfetto `GraphProcessor` to remove weak nodes, to compute
//!   shared footprints, to add overheads, and to calculate sizes. Those
//!   algorithms are not in this slice, so the file is not ported.
//! - `coordinator_impl.h`, `coordinator_impl.cc`: the Mojo coordinator. It
//!   holds receivers, remotes for each client process, the dump request
//!   queue, timeouts, and the tracing observer. All of that is Mojo and
//!   Chromium runtime, so it is not ported.
//! - `queued_request_dispatcher.h`, `queued_request_dispatcher.cc`: sends the
//!   dump requests to the clients through Mojo, handles their replies and
//!   timeouts, and combines the Chrome and OS dumps. The file is driven by
//!   Mojo callbacks and posted tasks, and works on `ProcessMemoryDump` and
//!   `mojom::RawOSMemDump`, so it is not ported.
//! - `queued_request.h`, the `QueuedRequest` struct: it holds the outcome
//!   callback, the responses (`ProcessMemoryDump` and mojom pointers) and the
//!   start time. Only the parts listed above are ported.
//! - `aggregate_metrics_processor.cc`: the `TRACE_EVENT_INSTANT1` call. The
//!   caller can emit the value. The Android code-ordering anchors and the
//!   `IsOrderingSane()` flag are read by the caller and passed in.
//! - `aggregate_metrics_processor.cc`: the write of the resident pages to
//!   `/data/local/tmp/chrome/native-library-resident-pages.txt`. The caller
//!   gets the page list through a callback, and does the file write.
//!
//! ## Tests not ported
//!
//! - `chrome_graph_processor_unittest.cc`: 2 tests. They check the output of
//!   the Perfetto `GraphProcessor`, and that is not ported.
//! - `coordinator_impl_unittest.cc`: 15 tests. They drive the Mojo
//!   coordinator, and that is not ported.
//!
//! The 12 tests of `graph_unittest.cc`, `global_dump_graph_converter_unittest.cc`
//! and `memory_dump_map_converter_unittest.cc` are ported with the same inputs
//! and expected values. The other tests in this crate were written from the C++
//! code. There are none for `aggregate_metrics_processor.cc` or
//! `queued_request.cc` in C++.
//!
//! ## Differences from the C++
//!
//! - Nodes, edges and processes are arena entries, and refer to each other by
//!   index. An index is only valid for the graph that made it. Nodes and
//!   edges are never removed, so an index from that graph is always valid.
//! - The Perfetto graph types and `ProcessMemoryDump` are not in this crate.
//!   [`global_dump_graph_converter::InputGraph`] and
//!   [`memory_dump_map_converter::ProcessMemoryDump`] are plain-data copies of
//!   the parts that the conversion reads. Input indices are checked and
//!   return an error. A `std::map::at` failure in C++ becomes
//!   `ConvertError::EdgeEndpointNotCopied`.
//! - The C++ `Node::Entry` is a struct with a type tag. Here it is an enum,
//!   and the accessors return the same values as the C++ fields do for the
//!   other kind: 0 or "" or `Objects`.
//! - A null pointer in C++ is an `Option` here. A null process or dump is
//!   skipped, and gets no output, as in C++.
//! - `DCHECK`s are not checked, and nothing panics. The post-order walk does
//!   not check for a cycle. When it finds one, the C++ release code keeps
//!   going, and so does this port.
//! - `CreateGraphForProcess` for a pid that already has a graph returns the
//!   existing graph. The C++ code also builds a graph that it then throws
//!   away, and that graph is not visible. The Rust code does not build it.
//! - `uint64_t` sums of sub sizes wrap, as in C++.
//! - The `MemoryAllocatorDumpGuid` is a `u64`. An empty guid is 0.
//! - `ProcessMemoryDump` edges are a `Vec` in the order the C++ map iterates
//!   them. The C++ key of that map is not used by the conversion, so it is not
//!   copied.
//! - `AggregateMetrics` page size is a `NonZeroUsize`. In C++ a page size of 0
//!   divides by zero.
//! - `ComputeGlobalNativeCodeResidentMemoryKb` takes `None` for the anchors
//!   when the build does not support code ordering. That is the `#else` branch
//!   of the C++ file. It returns the default metrics and does nothing else.

pub mod aggregate_metrics_processor;
pub mod global_dump_graph_converter;
pub mod graph;
pub mod memory_dump_map_converter;
pub mod queued_request;
pub mod switches;
