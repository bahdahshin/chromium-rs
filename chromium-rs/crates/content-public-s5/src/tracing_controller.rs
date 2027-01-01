// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/tracing_controller.h`.
//!
//! The tracing controller enables and disables tracing in all processes, and
//! collects the trace data. Only the browser UI thread may call it, and its
//! callbacks run on that thread. The implementation is in `content/browser`,
//! which is not in this slice.
//!
//! Differences from the C++:
//!
//! - `base::trace_event::TraceConfig` is the associated type `TraceConfig`.
//! - `scoped_refptr<TraceDataEndpoint>` is `Rc<dyn TraceDataEndpoint>`, which
//!   is only used on the UI thread.
//! - The trace data and the category names are bytes, as the C++ strings may
//!   hold any bytes: `Vec<u8>` and `&[u8]`.
//! - `StartTracing` has the default `privacy_filtering_enabled = false` of the
//!   C++ as an ordinary argument: callers pass `false` for the default.
//! - `GetInstance()` is an associated function, `get_instance`.

use content_public_s1::browser_task_traits::TaskPriority;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

/// `TracingController::TraceDataEndpoint`: receives the trace data. All methods
/// are called on the UI thread. `received_trace_final_contents` is called
/// exactly once, and no method is called after it.
pub trait TraceDataEndpoint {
    /// `ReceiveTraceChunk`: receives a chunk of trace data, in the format
    /// selected when tracing was started.
    fn receive_trace_chunk(&self, chunk: Vec<u8>);

    /// `ReceivedTraceFinalContents`: all the trace data has been received.
    fn received_trace_final_contents(&self);
}

/// `TracingController::CompletionCallback`: receives the trace data as a
/// string, when it is complete.
pub type CompletionCallback = Box<dyn FnOnce(Vec<u8>)>;

/// `TracingController::GetCategoriesDoneCallback`.
pub type GetCategoriesDoneCallback = Box<dyn FnOnce(&BTreeSet<Vec<u8>>)>;

/// `TracingController::GetTrackEventDescriptorDoneCallback`: receives the
/// serialized `perfetto.protos.TrackEventDescriptor`.
pub type GetTrackEventDescriptorDoneCallback = Box<dyn FnOnce(Vec<u8>)>;

/// `TracingController::StartTracingDoneCallback`: all child processes have
/// acknowledged the start.
pub type StartTracingDoneCallback = Box<dyn FnOnce()>;

/// `TracingController::GetTraceBufferUsageCallback`: the maximum fraction of
/// the trace buffers that are full, and the number of the buffer's events.
pub type GetTraceBufferUsageCallback = Box<dyn FnOnce(f32, usize)>;

/// `content::TracingController`.
pub trait TracingController {
    /// `base::trace_event::TraceConfig`: what kind of tracing is enabled.
    type TraceConfig;

    /// `TracingController::GetInstance()`: the single instance.
    fn get_instance() -> &'static Self
    where
        Self: Sized;

    /// `CreateStringEndpoint`: an endpoint that gives the trace data as a
    /// string to `callback`.
    fn create_string_endpoint(callback: CompletionCallback) -> Rc<dyn TraceDataEndpoint>
    where
        Self: Sized;

    /// `CreateFileEndpoint`: an endpoint that writes the trace data to
    /// `file_path`, and calls `callback` when it is done. The file is written
    /// with `write_priority`. The C++ default is `BEST_EFFORT`: callers pass
    /// that value for the default.
    fn create_file_endpoint(
        file_path: &Path,
        callback: Box<dyn FnOnce()>,
        write_priority: TaskPriority,
    ) -> Rc<dyn TraceDataEndpoint>
    where
        Self: Sized;

    /// `GetCategories`: gets the category groups. They can change as new code
    /// paths are reached. Returns whether the request was made.
    fn get_categories(&self, callback: GetCategoriesDoneCallback) -> bool;

    /// `GetTrackEventDescriptor`: the descriptor of all tracing categories.
    fn get_track_event_descriptor(&self, callback: GetTrackEventDescriptorDoneCallback) -> bool;

    /// `StartTracing`: starts tracing on all processes, as `trace_config` says.
    /// `privacy_filtering_enabled` is false by default in C++.
    fn start_tracing(
        &self,
        trace_config: &Self::TraceConfig,
        callback: StartTracingDoneCallback,
        privacy_filtering_enabled: bool,
    ) -> bool {
        self.start_tracing_impl(trace_config, callback, privacy_filtering_enabled)
    }

    /// `StartTracingImpl`: the implementation of [`TracingController::start_tracing`].
    fn start_tracing_impl(
        &self,
        trace_config: &Self::TraceConfig,
        callback: StartTracingDoneCallback,
        privacy_filtering_enabled: bool,
    ) -> bool;

    /// `StopTracing(endpoint)`: stops tracing on all processes. When
    /// `trace_data_endpoint` is `Some`, it receives the trace data. `None` is
    /// allowed, as in the C++.
    fn stop_tracing(&self, trace_data_endpoint: Option<Rc<dyn TraceDataEndpoint>>) -> bool;

    /// `StopTracing(endpoint, agent_label)`. `agent_label` filters the converted
    /// JSON, so a non-empty label with a protobuf trace fails. `None` for
    /// `trace_data_endpoint` is allowed, as in [`TracingController::stop_tracing`].
    fn stop_tracing_with_agent_label(
        &self,
        trace_data_endpoint: Option<Rc<dyn TraceDataEndpoint>>,
        agent_label: &[u8],
    ) -> bool;

    /// `GetTraceBufferUsage`: the maximum trace buffer usage over all processes.
    fn get_trace_buffer_usage(&self, callback: GetTraceBufferUsageCallback) -> bool;

    /// `IsTracing`: whether the tracing system is tracing.
    fn is_tracing(&self) -> bool;
}
