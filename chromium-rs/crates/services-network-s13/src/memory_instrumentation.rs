// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/resource_coordinator/public/cpp/memory_instrumentation/
//! memory_instrumentation.h` and `.cc`.
//!
//! The C++ singleton is process-wide, and it is shared by threads through an
//! atomic pointer. Here it is per thread, and the coordinator is a
//! `mojo::Remote` that is used on that thread. The C++ `SharedRemote` can be
//! called from any thread, so this is a difference.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::mojo::public::mojom::base::process_id::ProcessId;
use chromium_mojom::services::resource_coordinator::public::mojom::memory_instrumentation::memory_instrumentation as wire;
use services_on_device_model_s5::global_memory_dump::GlobalMemoryDump;
use services_on_device_model_s5::trace_event::{
    MemoryDumpDeterminism, MemoryDumpLevelOfDetail, MemoryDumpType,
};

/// `MemoryInstrumentation::RequestGlobalDumpCallback`.
pub type RequestGlobalDumpCallback =
    Box<dyn FnOnce(wire::RequestOutcome, Option<GlobalMemoryDump>)>;

/// `MemoryInstrumentation::RequestGlobalMemoryDumpAndAppendToTraceCallback`.
pub type RequestGlobalMemoryDumpAndAppendToTraceCallback =
    Box<dyn FnOnce(wire::RequestOutcome, u64)>;

/// `memory_instrumentation::MemoryInstrumentation`.
pub struct MemoryInstrumentation {
    coordinator: Remote<dyn wire::Coordinator>,
    /// Only the browser process is allowed to request memory dumps.
    is_browser_process: bool,
}

thread_local! {
    /// `g_instance`. It holds the instance that `create_instance` makes, until
    /// `destroy_instance` clears it.
    static INSTANCE: RefCell<Option<Rc<MemoryInstrumentation>>> = const { RefCell::new(None) };
}

impl MemoryInstrumentation {
    /// `CreateInstance()`. The C++ DCHECKs that no instance exists yet, which
    /// is `debug_assert!` here.
    pub fn create_instance(
        coordinator: PendingRemote<dyn wire::Coordinator>,
        is_browser_process: bool,
    ) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            debug_assert!(instance.is_none(), "the instance is created once");
            *instance = Some(Rc::new(Self::new(coordinator, is_browser_process)));
        });
    }

    /// `GetInstance()`. `None` before `create_instance` on this thread.
    pub fn get_instance() -> Option<Rc<Self>> {
        INSTANCE.with(|instance| instance.borrow().clone())
    }

    /// `~MemoryInstrumentation()`: clears `g_instance`, as the C++ destructor
    /// does, and drops the instance. The C++ instance is never deleted in
    /// production, so this runs only where the instance is destroyed on
    /// purpose. A clone that `get_instance` returned keeps it alive until it
    /// is dropped.
    pub fn destroy_instance() {
        let previous = INSTANCE.with(|instance| instance.borrow_mut().take());
        drop(previous);
    }

    fn new(coordinator: PendingRemote<dyn wire::Coordinator>, is_browser_process: bool) -> Self {
        Self {
            coordinator: coordinator.bind(),
            is_browser_process,
        }
    }

    /// `GetCoordinator()`: the coordinator interface, for calls from this
    /// thread.
    pub fn get_coordinator(&self) -> &Remote<dyn wire::Coordinator> {
        &self.coordinator
    }

    /// `RequestGlobalDump()`. The C++ CHECKs that this is the browser process.
    ///
    /// # Panics
    ///
    /// If this is not the browser process.
    pub fn request_global_dump(
        &self,
        allocator_dump_names: Vec<String>,
        callback: RequestGlobalDumpCallback,
    ) {
        assert!(
            self.is_browser_process,
            "only the browser process requests dumps"
        );
        self.coordinator.call(move |coordinator| {
            coordinator.request_global_memory_dump(
                MemoryDumpType::SummaryOnly.to_mojom(),
                MemoryDumpLevelOfDetail::Background.to_mojom(),
                MemoryDumpDeterminism::None.to_mojom(),
                allocator_dump_names,
                wrap_global_memory_dump(callback),
            )
        });
    }

    /// `RequestPrivateMemoryFootprint()`. A null `pid` asks for all processes.
    ///
    /// # Panics
    ///
    /// If this is not the browser process.
    pub fn request_private_memory_footprint(
        &self,
        pid: ProcessId,
        callback: RequestGlobalDumpCallback,
    ) {
        assert!(
            self.is_browser_process,
            "only the browser process requests dumps"
        );
        self.coordinator.call(move |coordinator| {
            coordinator.request_private_memory_footprint(pid, wrap_global_memory_dump(callback))
        });
    }

    /// `RequestGlobalDumpForPid()`.
    ///
    /// # Panics
    ///
    /// If this is not the browser process.
    pub fn request_global_dump_for_pid(
        &self,
        pid: ProcessId,
        allocator_dump_names: Vec<String>,
        callback: RequestGlobalDumpCallback,
    ) {
        assert!(
            self.is_browser_process,
            "only the browser process requests dumps"
        );
        self.coordinator.call(move |coordinator| {
            coordinator.request_global_memory_dump_for_pid(
                pid,
                allocator_dump_names,
                wrap_global_memory_dump(callback),
            )
        });
    }

    /// `RequestGlobalDumpAndAppendToTrace()`.
    ///
    /// # Panics
    ///
    /// If this is not the browser process.
    pub fn request_global_dump_and_append_to_trace(
        &self,
        dump_type: MemoryDumpType,
        level_of_detail: MemoryDumpLevelOfDetail,
        determinism: MemoryDumpDeterminism,
        callback: RequestGlobalMemoryDumpAndAppendToTraceCallback,
    ) {
        assert!(
            self.is_browser_process,
            "only the browser process requests dumps"
        );
        self.coordinator.call(move |coordinator| {
            coordinator.request_global_memory_dump_and_append_to_trace(
                dump_type.to_mojom(),
                level_of_detail.to_mojom(),
                determinism.to_mojom(),
                callback,
            )
        });
    }
}

/// `WrapGlobalMemoryDump()`: converts the mojom dump with
/// `GlobalMemoryDump::MoveFrom` before the callback runs.
fn wrap_global_memory_dump(
    callback: RequestGlobalDumpCallback,
) -> Box<dyn FnOnce(wire::RequestOutcome, Option<wire::GlobalMemoryDump>)> {
    Box::new(move |outcome, dump| callback(outcome, GlobalMemoryDump::move_from(dump)))
}
