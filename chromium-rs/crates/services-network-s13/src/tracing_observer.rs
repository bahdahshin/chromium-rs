// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/resource_coordinator/public/cpp/memory_instrumentation/
//! tracing_observer.h` and `.cc`.
//!
//! The data source is a [`DataSourceBase`] of `services-tracing-s2`. The
//! Perfetto registration, the `base::trace_event::MemoryDumpManager` and the
//! `TraceConfig` class of base are not in the tree. They are the trait
//! [`MemoryDumpBackend`], which the caller supplies. The trace writes of the
//! C++ `DataSourceProxy::Trace` are reduced to whether a session is active.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::resource_coordinator::public::mojom::memory_instrumentation::memory_instrumentation::{
    OSMemDump, VmRegion,
};
use services_on_device_model_s5::trace_event::{
    MemoryDumpLevelOfDetail, MemoryDumpRequestArgs, ProcessMemoryDump,
};
use services_tracing_s1::perfetto_data_source_names::MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME;
use services_tracing_s2::chrome_trace_config::{
    MemoryDumpConfig, MemoryDumpLevelOfDetail as ConfigLevelOfDetail,
};
use services_tracing_s2::perfetto_model::DataSourceConfig;
use services_tracing_s2::perfetto_traced_process::{
    DataSourceBase, DataSourceState, OnceClosure, RepeatingClosure,
};

/// What `TracingObserver` takes from the rest of the process.
pub trait MemoryDumpBackend {
    /// `TraceConfig(trace_config_json).memory_dump_config()`. The C++ TraceConfig
    /// reads an invalid string as the default config, and so does the caller.
    fn memory_dump_config_of(&self, trace_config_json: &str) -> MemoryDumpConfig;

    /// `MemoryDumpManager::IsInitialized()`.
    fn is_initialized(&self) -> bool;

    /// `MemoryDumpManager::SetupForTracing(config)`.
    fn setup_for_tracing(&self, memory_dump_config: &MemoryDumpConfig);

    /// `MemoryDumpManager::TeardownForTracing()`.
    fn teardown_for_tracing(&self);

    /// Whether `DataSourceProxy::Trace` would run its lambda: a tracing session
    /// that uses this data source is active.
    fn is_tracing_session_active(&self) -> bool;

    /// `ctx.Flush()` inside `DataSourceProxy::Trace`. Does nothing when no
    /// session is active.
    fn flush_trace_context(&self);
}

/// `memory_instrumentation::TracingObserver`.
pub struct TracingObserver {
    data_source: DataSourceState,
    backend: Rc<dyn MemoryDumpBackend>,
    /// `memory_dump_config_`, set while a session is active.
    memory_dump_config: RefCell<Option<MemoryDumpConfig>>,
}

impl TracingObserver {
    /// The constructor. The C++ registers the data source with Perfetto here,
    /// which is done by the caller, since Perfetto is not in the tree.
    pub fn new(backend: Rc<dyn MemoryDumpBackend>) -> Self {
        Self {
            data_source: DataSourceState::new(MEMORY_INSTRUMENTATION_DATA_SOURCE_NAME),
            backend,
            memory_dump_config: RefCell::new(None),
        }
    }

    /// `ShouldAddToTrace()`: true when a session is active and the dump's level
    /// of detail is allowed by it.
    pub fn should_add_to_trace(&self, args: &MemoryDumpRequestArgs) -> bool {
        // Early out, so that a dump is not serialized when tracing is off.
        if !self.is_memory_infra_tracing_enabled() {
            return false;
        }
        // A dump that is too detailed is not added, to avoid including PII.
        self.is_dump_mode_allowed(args.level_of_detail)
    }

    /// `AddChromeDumpToTraceIfEnabled()`. The base class adds nothing, so this
    /// returns false. The C++ virtual method can be overridden, and the
    /// parameters are the ones that an override receives.
    pub fn add_chrome_dump_to_trace_if_enabled(
        &self,
        _args: &MemoryDumpRequestArgs,
        _pid: &ProcessId,
        _process_dump: Option<&ProcessMemoryDump>,
        _timestamp: TimeTicks,
    ) -> bool {
        false
    }

    /// `AddOsDumpToTraceIfEnabled()`. The base class adds nothing, so this
    /// returns false. The parameters are the ones that an override receives.
    pub fn add_os_dump_to_trace_if_enabled(
        &self,
        _args: &MemoryDumpRequestArgs,
        _pid: &ProcessId,
        _os_dump: &OSMemDump,
        _memory_maps: &[VmRegion],
        _timestamp: TimeTicks,
    ) -> bool {
        false
    }

    /// `ApplyPathFiltering()`: the base name of `file` when argument filtering
    /// is enabled, else `file`. The base name is `FilePath::BaseName()` on
    /// POSIX: trailing separators are removed, but a path that is only
    /// separators stays as it is.
    pub fn apply_path_filtering(file: &str, is_argument_filtering_enabled: bool) -> String {
        if !is_argument_filtering_enabled {
            return file.to_owned();
        }
        // `StripTrailingSeparatorsInternal()` with a start of 1, since there
        // is no drive letter. The leading separator is kept when it is alone.
        let bytes = file.as_bytes();
        let start = 1;
        let mut end = bytes.len();
        let mut last_stripped = None;
        let mut pos = bytes.len();
        while pos > start && bytes[pos - 1] == b'/' {
            if pos != start + 1 || last_stripped == Some(start + 2) || bytes[start - 1] != b'/' {
                end = pos - 1;
                last_stripped = Some(pos);
            }
            pos -= 1;
        }
        let stripped = &file[..end];
        // Everything after the last separator, unless the separator is the
        // last character.
        match stripped.rfind('/') {
            Some(index) if index + 1 < stripped.len() => stripped[index + 1..].to_owned(),
            _ => stripped.to_owned(),
        }
    }

    /// `IsDumpModeAllowed()`: false when no session is active.
    fn is_dump_mode_allowed(&self, dump_mode: MemoryDumpLevelOfDetail) -> bool {
        let dump_mode = match dump_mode {
            MemoryDumpLevelOfDetail::Background => ConfigLevelOfDetail::Background,
            MemoryDumpLevelOfDetail::Light => ConfigLevelOfDetail::Light,
            MemoryDumpLevelOfDetail::Detailed => ConfigLevelOfDetail::Detailed,
        };
        self.memory_dump_config
            .borrow()
            .as_ref()
            .is_some_and(|config| config.allowed_dump_modes.contains(&dump_mode))
    }

    /// `IsMemoryInfraTracingEnabled()`.
    fn is_memory_infra_tracing_enabled(&self) -> bool {
        self.backend.is_tracing_session_active()
    }
}

impl DataSourceBase for TracingObserver {
    fn state(&self) -> &DataSourceState {
        &self.data_source
    }

    fn state_mut(&mut self) -> &mut DataSourceState {
        &mut self.data_source
    }

    fn start_tracing_impl(&mut self, data_source_config: &DataSourceConfig) {
        let trace_config_json = data_source_config
            .chrome_config
            .as_ref()
            .and_then(|chrome_config| chrome_config.trace_config.as_deref())
            .unwrap_or("");
        let memory_dump_config = self.backend.memory_dump_config_of(trace_config_json);
        // The copy is stored under the lock, then the manager is set up.
        *self.memory_dump_config.borrow_mut() = Some(memory_dump_config.clone());
        if self.backend.is_initialized() {
            self.backend.setup_for_tracing(&memory_dump_config);
        }
    }

    fn stop_tracing_impl(&mut self, stop_complete_callback: Option<OnceClosure>) {
        self.backend.teardown_for_tracing();
        self.memory_dump_config.borrow_mut().take();
        if let Some(callback) = stop_complete_callback {
            callback();
        }
    }

    fn flush(&mut self, flush_complete_callback: Option<RepeatingClosure>) {
        self.backend.flush_trace_context();
        if let Some(callback) = flush_complete_callback {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_path_filtering_keeps_only_the_base_name_when_enabled() {
        assert_eq!(
            TracingObserver::apply_path_filtering("a/b/c.txt", true),
            "c.txt"
        );
        assert_eq!(TracingObserver::apply_path_filtering("a/b/", true), "b");
        assert_eq!(
            TracingObserver::apply_path_filtering("c.txt", true),
            "c.txt"
        );
        assert_eq!(
            TracingObserver::apply_path_filtering("a/b/c.txt", false),
            "a/b/c.txt"
        );
        // `FilePath::BaseName()` keeps a path that is only separators.
        assert_eq!(TracingObserver::apply_path_filtering("/", true), "/");
        assert_eq!(TracingObserver::apply_path_filtering("//", true), "//");
        assert_eq!(TracingObserver::apply_path_filtering("a//", true), "a");
        assert_eq!(TracingObserver::apply_path_filtering("/a", true), "a");
        assert_eq!(TracingObserver::apply_path_filtering("", true), "");
    }
}
