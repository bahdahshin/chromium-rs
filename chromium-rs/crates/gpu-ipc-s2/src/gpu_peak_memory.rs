// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/gpu_peak_memory.h`.

/// `gpu::GpuPeakMemoryAllocationSource`. `WEBNN` is the last entry, which the
/// C++ names `GPU_PEAK_MEMORY_ALLOCATION_SOURCE_MAX`.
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

/// `gpu::GpuPeakMemoryAllocationSource` value of `GPU_PEAK_MEMORY_ALLOCATION_SOURCE_MAX`.
pub const GPU_PEAK_MEMORY_ALLOCATION_SOURCE_MAX: GpuPeakMemoryAllocationSource =
    GpuPeakMemoryAllocationSource::WebNn;

/// `gpu::GetAllocationSourceName`.
pub const fn get_allocation_source_name(source: GpuPeakMemoryAllocationSource) -> &'static str {
    match source {
        GpuPeakMemoryAllocationSource::Unknown => "Unknown",
        GpuPeakMemoryAllocationSource::CommandBuffer => "CommandBuffer",
        GpuPeakMemoryAllocationSource::SharedContextState => "SharedContextState",
        GpuPeakMemoryAllocationSource::SharedImageStub => "SharedImageStub",
        GpuPeakMemoryAllocationSource::Skia => "Skia",
        GpuPeakMemoryAllocationSource::WebNn => "WebNN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_all_sources() {
        assert_eq!(
            get_allocation_source_name(GpuPeakMemoryAllocationSource::Unknown),
            "Unknown"
        );
        assert_eq!(
            get_allocation_source_name(GpuPeakMemoryAllocationSource::CommandBuffer),
            "CommandBuffer"
        );
        assert_eq!(
            get_allocation_source_name(GpuPeakMemoryAllocationSource::SharedContextState),
            "SharedContextState"
        );
        assert_eq!(
            get_allocation_source_name(GpuPeakMemoryAllocationSource::SharedImageStub),
            "SharedImageStub"
        );
        assert_eq!(
            get_allocation_source_name(GpuPeakMemoryAllocationSource::Skia),
            "Skia"
        );
        assert_eq!(
            get_allocation_source_name(GPU_PEAK_MEMORY_ALLOCATION_SOURCE_MAX),
            "WebNN"
        );
    }
}
