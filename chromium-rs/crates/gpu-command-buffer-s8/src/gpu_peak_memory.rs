// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/gpu_peak_memory.h`: the source of a memory
//! allocation that is reported to the peak memory monitor.

/// `gpu::GpuPeakMemoryAllocationSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GpuPeakMemoryAllocationSource {
    #[default]
    Unknown,
    CommandBuffer,
    SharedContextState,
    SharedImageStub,
    Skia,
    WebNn,
}

/// `GetAllocationSourceName`: the name of a source, as used in tracing.
pub fn get_allocation_source_name(source: GpuPeakMemoryAllocationSource) -> &'static str {
    match source {
        GpuPeakMemoryAllocationSource::Unknown => "Unknown",
        GpuPeakMemoryAllocationSource::CommandBuffer => "CommandBuffer",
        GpuPeakMemoryAllocationSource::SharedContextState => "SharedContextState",
        GpuPeakMemoryAllocationSource::SharedImageStub => "SharedImageStub",
        GpuPeakMemoryAllocationSource::Skia => "Skia",
        GpuPeakMemoryAllocationSource::WebNn => "WebNN",
    }
}
