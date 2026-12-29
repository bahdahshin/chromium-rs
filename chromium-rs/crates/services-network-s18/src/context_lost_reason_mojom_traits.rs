// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/privileged/cpp/context_lost_reason_mojom_traits.h`:
//! the enum traits of `gpu::error::ContextLostReason`.

use chromium_mojom::services::viz::privileged::mojom::gl::context_lost_reason as wire;
use gpu_command_buffer_s1::constants::error::ContextLostReason;

/// `EnumTraits<viz::mojom::ContextLostReason, gpu::error::ContextLostReason>::ToMojom`.
pub fn to_mojom(reason: ContextLostReason) -> wire::ContextLostReason {
    match reason {
        ContextLostReason::Guilty => wire::ContextLostReason::GUILTY,
        ContextLostReason::Innocent => wire::ContextLostReason::INNOCENT,
        ContextLostReason::Unknown => wire::ContextLostReason::UNKNOWN,
        ContextLostReason::OutOfMemory => wire::ContextLostReason::OUT_OF_MEMORY,
        ContextLostReason::MakeCurrentFailed => wire::ContextLostReason::MAKE_CURRENT_FAILED,
        ContextLostReason::GpuChannelLost => wire::ContextLostReason::GPU_CHANNEL_LOST,
        ContextLostReason::InvalidGpuMessage => wire::ContextLostReason::INVALID_GPU_MESSAGE,
    }
}

/// `EnumTraits<viz::mojom::ContextLostReason, gpu::error::ContextLostReason>::FromMojom`.
pub fn from_mojom(reason: wire::ContextLostReason) -> ContextLostReason {
    match reason {
        wire::ContextLostReason::GUILTY => ContextLostReason::Guilty,
        wire::ContextLostReason::INNOCENT => ContextLostReason::Innocent,
        wire::ContextLostReason::UNKNOWN => ContextLostReason::Unknown,
        wire::ContextLostReason::OUT_OF_MEMORY => ContextLostReason::OutOfMemory,
        wire::ContextLostReason::MAKE_CURRENT_FAILED => ContextLostReason::MakeCurrentFailed,
        wire::ContextLostReason::GPU_CHANNEL_LOST => ContextLostReason::GpuChannelLost,
        wire::ContextLostReason::INVALID_GPU_MESSAGE => ContextLostReason::InvalidGpuMessage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_round_trips() {
        for reason in [
            ContextLostReason::Guilty,
            ContextLostReason::Innocent,
            ContextLostReason::Unknown,
            ContextLostReason::OutOfMemory,
            ContextLostReason::MakeCurrentFailed,
            ContextLostReason::GpuChannelLost,
            ContextLostReason::InvalidGpuMessage,
        ] {
            assert_eq!(from_mojom(to_mojom(reason)), reason);
        }
    }
}
