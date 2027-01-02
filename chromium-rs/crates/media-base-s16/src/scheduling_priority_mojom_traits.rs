// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/scheduling_priority_mojom_traits.h`.
//!
//! The enum traits of `gpu::SchedulingPriority`.

use chromium_mojom::gpu::ipc::common::gpu_channel::SchedulingPriority as MojomSchedulingPriority;
use gpu_command_buffer_s3::scheduling_priority::SchedulingPriority;

/// `EnumTraits::ToMojom`.
pub fn scheduling_priority_to_mojom(priority: SchedulingPriority) -> MojomSchedulingPriority {
    match priority {
        SchedulingPriority::High => MojomSchedulingPriority::kHigh,
        SchedulingPriority::Normal => MojomSchedulingPriority::kNormal,
        SchedulingPriority::Low => MojomSchedulingPriority::kLow,
    }
}

/// `EnumTraits::FromMojom`.
pub fn scheduling_priority_from_mojom(priority: MojomSchedulingPriority) -> SchedulingPriority {
    match priority {
        MojomSchedulingPriority::kHigh => SchedulingPriority::High,
        MojomSchedulingPriority::kNormal => SchedulingPriority::Normal,
        MojomSchedulingPriority::kLow => SchedulingPriority::Low,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_value() {
        for value in [
            SchedulingPriority::High,
            SchedulingPriority::Normal,
            SchedulingPriority::Low,
        ] {
            assert_eq!(
                scheduling_priority_from_mojom(scheduling_priority_to_mojom(value)),
                value
            );
        }
    }
}
