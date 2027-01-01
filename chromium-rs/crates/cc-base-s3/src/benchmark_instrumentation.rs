// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/benchmarks/benchmark_instrumentation.h` and `.cc`.
//!
//! Every function here emits a trace event, and this crate has no tracing
//! backend. The names and constants are kept. The trace events are not
//! written, so `ScopedBeginFrameTask` does nothing and
//! `issue_impl_thread_rendering_stats_event` is not ported.

/// `benchmark_instrumentation::internal::Category()`.
pub const CATEGORY: &str = "cc,benchmark";

/// `benchmark_instrumentation::internal::kBeginFrameId`.
pub const BEGIN_FRAME_ID: &str = "begin_frame_id";

/// `kSendBeginFrame`.
pub const SEND_BEGIN_FRAME: &str = "ProxyImpl::ScheduledActionSendBeginMainFrame";

/// `kDoBeginFrame`.
pub const DO_BEGIN_FRAME: &str = "ProxyMain::BeginMainFrame";

/// `ScopedBeginFrameTask`: the trace span of one begin frame. This has no
/// effect, because the trace events are not written.
#[derive(Debug)]
pub struct ScopedBeginFrameTask {
    _private: (),
}

impl ScopedBeginFrameTask {
    /// Begins the span `event_name` for `begin_frame_id`. Nothing is traced.
    pub fn new(_event_name: &'static str, _begin_frame_id: u32) -> Self {
        Self { _private: () }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_task_is_inert() {
        let _task = ScopedBeginFrameTask::new(SEND_BEGIN_FRAME, 7);
        assert_eq!(CATEGORY, "cc,benchmark");
        assert_eq!(BEGIN_FRAME_ID, "begin_frame_id");
        assert_eq!(DO_BEGIN_FRAME, "ProxyMain::BeginMainFrame");
    }
}
