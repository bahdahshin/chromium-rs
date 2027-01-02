// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/context_result_mojom_traits.h`.
//!
//! The enum traits of `gpu::ContextResult`. Every value has a mojom value,
//! so both conversions are total.

use chromium_mojom::gpu::ipc::common::context_result::ContextResult as MojomContextResult;
use gpu_command_buffer_s1::context_result::ContextResult;

/// `EnumTraits::ToMojom`.
pub fn context_result_to_mojom(context_result: ContextResult) -> MojomContextResult {
    match context_result {
        ContextResult::Success => MojomContextResult::Success,
        ContextResult::TransientFailure => MojomContextResult::TransientFailure,
        ContextResult::FatalFailure => MojomContextResult::FatalFailure,
        ContextResult::SurfaceFailure => MojomContextResult::SurfaceFailure,
    }
}

/// `EnumTraits::FromMojom`.
pub fn context_result_from_mojom(input: MojomContextResult) -> ContextResult {
    match input {
        MojomContextResult::Success => ContextResult::Success,
        MojomContextResult::TransientFailure => ContextResult::TransientFailure,
        MojomContextResult::FatalFailure => ContextResult::FatalFailure,
        MojomContextResult::SurfaceFailure => ContextResult::SurfaceFailure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_value() {
        for value in [
            ContextResult::Success,
            ContextResult::TransientFailure,
            ContextResult::FatalFailure,
            ContextResult::SurfaceFailure,
        ] {
            assert_eq!(
                context_result_from_mojom(context_result_to_mojom(value)),
                value
            );
        }
    }
}
