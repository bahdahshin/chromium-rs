// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/gpu_peak_memory_mojom_traits.h`: converts the
//! allocation source of the GPU peak memory between the C++ enum and the mojom
//! enum.

use gpu_ipc_s2::gpu_peak_memory::GpuPeakMemoryAllocationSource;

/// `gpu::mojom::GpuPeakMemoryAllocationSource`, from gpu/ipc/common/gpu_peak_memory.mojom.
/// The generated crate does not have it, so it is written here. The values are the
/// ordinals of the mojom enum.
pub mod mojom {
    /// The mojom enum. The names are the mojom names, in Rust style.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    #[repr(i32)]
    pub enum GpuPeakMemoryAllocationSource {
        #[default]
        Unknown = 0,
        CommandBuffer = 1,
        SharedContextState = 2,
        SharedImageStub = 3,
        Skia = 4,
        WebNn = 5,
    }
}

/// `EnumTraits<gpu::mojom::GpuPeakMemoryAllocationSource,
/// gpu::GpuPeakMemoryAllocationSource>::ToMojom`.
pub fn to_mojom(source: GpuPeakMemoryAllocationSource) -> mojom::GpuPeakMemoryAllocationSource {
    match source {
        GpuPeakMemoryAllocationSource::Unknown => mojom::GpuPeakMemoryAllocationSource::Unknown,
        GpuPeakMemoryAllocationSource::CommandBuffer => {
            mojom::GpuPeakMemoryAllocationSource::CommandBuffer
        }
        GpuPeakMemoryAllocationSource::SharedContextState => {
            mojom::GpuPeakMemoryAllocationSource::SharedContextState
        }
        GpuPeakMemoryAllocationSource::SharedImageStub => {
            mojom::GpuPeakMemoryAllocationSource::SharedImageStub
        }
        GpuPeakMemoryAllocationSource::Skia => mojom::GpuPeakMemoryAllocationSource::Skia,
        GpuPeakMemoryAllocationSource::WebNn => mojom::GpuPeakMemoryAllocationSource::WebNn,
    }
}

/// `EnumTraits<...>::FromMojom`. The mojom enum has only the values listed in
/// it, so every value has a match.
pub fn from_mojom(input: mojom::GpuPeakMemoryAllocationSource) -> GpuPeakMemoryAllocationSource {
    match input {
        mojom::GpuPeakMemoryAllocationSource::Unknown => GpuPeakMemoryAllocationSource::Unknown,
        mojom::GpuPeakMemoryAllocationSource::CommandBuffer => {
            GpuPeakMemoryAllocationSource::CommandBuffer
        }
        mojom::GpuPeakMemoryAllocationSource::SharedContextState => {
            GpuPeakMemoryAllocationSource::SharedContextState
        }
        mojom::GpuPeakMemoryAllocationSource::SharedImageStub => {
            GpuPeakMemoryAllocationSource::SharedImageStub
        }
        mojom::GpuPeakMemoryAllocationSource::Skia => GpuPeakMemoryAllocationSource::Skia,
        mojom::GpuPeakMemoryAllocationSource::WebNn => GpuPeakMemoryAllocationSource::WebNn,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [GpuPeakMemoryAllocationSource; 6] = [
        GpuPeakMemoryAllocationSource::Unknown,
        GpuPeakMemoryAllocationSource::CommandBuffer,
        GpuPeakMemoryAllocationSource::SharedContextState,
        GpuPeakMemoryAllocationSource::SharedImageStub,
        GpuPeakMemoryAllocationSource::Skia,
        GpuPeakMemoryAllocationSource::WebNn,
    ];

    #[test]
    fn every_source_round_trips() {
        for source in ALL {
            assert_eq!(from_mojom(to_mojom(source)), source);
        }
    }

    #[test]
    fn mojom_values_are_the_ordinals() {
        assert_eq!(to_mojom(GpuPeakMemoryAllocationSource::Unknown) as i32, 0);
        assert_eq!(
            to_mojom(GpuPeakMemoryAllocationSource::CommandBuffer) as i32,
            1
        );
        assert_eq!(
            to_mojom(GpuPeakMemoryAllocationSource::SharedContextState) as i32,
            2
        );
        assert_eq!(
            to_mojom(GpuPeakMemoryAllocationSource::SharedImageStub) as i32,
            3
        );
        assert_eq!(to_mojom(GpuPeakMemoryAllocationSource::Skia) as i32, 4);
        assert_eq!(to_mojom(GpuPeakMemoryAllocationSource::WebNn) as i32, 5);
    }
}
