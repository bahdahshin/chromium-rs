// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/swap_result.h` and `.cc`.
//!
//! The C++ enum `SwapResult` has the members `SWAP_ACK`, `SWAP_FAILED`,
//! `SWAP_SKIPPED` and `SWAP_NAK_RECREATE_BUFFERS`. Rust names them in CamelCase.
//! `SWAP_RESULT_LAST` is a constant with the value of the last member.

use chromium_base::time::TimeTicks;
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;

use crate::ca_layer_params::CALayerParams;

/// `gfx::SwapResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SwapResult {
    SwapAck,
    SwapFailed,
    /// The GPU main thread skipped the swap after the Viz thread asked for it.
    /// For the metrics it is treated like `SwapFailed`.
    SwapSkipped,
    SwapNakRecreateBuffers,
}

/// The last member of [`SwapResult`].
pub const SWAP_RESULT_LAST: SwapResult = SwapResult::SwapNakRecreateBuffers;

/// `gfx::SwapTimings`: when each step of a swap happened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwapTimings {
    /// When the GPU service first started processing the SwapBuffers request.
    pub swap_start: TimeTicks,
    /// On most platforms, when the GPU service finished processing the
    /// SwapBuffers request. On ChromeOS, when the frame was presented.
    pub swap_end: TimeTicks,
    /// When the Display Compositor thread scheduled work to the GPU thread.
    pub viz_scheduled_draw: TimeTicks,
    /// When the GPU thread started the draw that the Display Compositor
    /// submitted.
    pub gpu_started_draw: TimeTicks,
    /// When the GPU scheduler removed the last required dependency.
    pub gpu_task_ready: TimeTicks,
    /// When the GPU thread started scheduling overlays.
    pub gpu_started_overlay: TimeTicks,
}

impl SwapTimings {
    /// True if neither the start nor the end of the swap was recorded.
    pub fn is_null(&self) -> bool {
        self.swap_start.is_null() && self.swap_end.is_null()
    }
}

/// `gfx::SwapResponse`: the answer of an ImageTransportSurface to a
/// SwapBuffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwapResponse {
    /// The sequence id of the swap. Responses can arrive out of order.
    pub swap_id: u64,
    /// Whether the swap succeeded.
    pub result: SwapResult,
    /// Timing information about the swap.
    pub timings: SwapTimings,
}

/// `gfx::SwapCompletionResult`: the result of finishing a swap, with the
/// fence or the CALayer parameters that the swap produced.
///
/// The C++ copy constructor is deleted, so this type is not `Clone`.
#[derive(Debug)]
pub struct SwapCompletionResult {
    pub swap_result: SwapResult,
    pub release_fence: GpuFenceHandle,
    pub ca_layer_params: CALayerParams,
}

impl SwapCompletionResult {
    /// A result with no fence and no CALayer parameters.
    pub fn new(swap_result: SwapResult) -> Self {
        Self {
            swap_result,
            release_fence: GpuFenceHandle::default(),
            ca_layer_params: CALayerParams::default(),
        }
    }

    /// A result with a release fence.
    pub fn with_release_fence(swap_result: SwapResult, release_fence: GpuFenceHandle) -> Self {
        Self {
            swap_result,
            release_fence,
            ca_layer_params: CALayerParams::default(),
        }
    }

    /// A result with CALayer parameters.
    pub fn with_ca_layer_params(swap_result: SwapResult, ca_layer_params: CALayerParams) -> Self {
        Self {
            swap_result,
            release_fence: GpuFenceHandle::default(),
            ca_layer_params,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use ui_gfx_s1::geometry::Size;

    #[test]
    fn last_result_is_nak_recreate_buffers() {
        assert_eq!(SWAP_RESULT_LAST, SwapResult::SwapNakRecreateBuffers);
    }

    #[test]
    fn timings_are_null_until_the_swap_is_recorded() {
        let mut timings = SwapTimings::default();
        assert!(timings.is_null());
        timings.swap_end = TimeTicks::default() + TimeDelta::from_millis(5);
        assert!(!timings.is_null());
    }

    #[test]
    fn completion_result_constructors_set_their_field() {
        let plain = SwapCompletionResult::new(SwapResult::SwapFailed);
        assert_eq!(plain.swap_result, SwapResult::SwapFailed);
        assert!(plain.release_fence.is_null());
        assert!(plain.ca_layer_params.is_empty());

        let fenced = SwapCompletionResult::with_release_fence(
            SwapResult::SwapAck,
            GpuFenceHandle::default(),
        );
        assert_eq!(fenced.swap_result, SwapResult::SwapAck);
        assert!(fenced.ca_layer_params.is_empty());

        let layered = SwapCompletionResult::with_ca_layer_params(
            SwapResult::SwapSkipped,
            CALayerParams {
                ca_context_id: 4,
                pixel_size: Size::new(1, 1),
                scale_factor: 1.0,
            },
        );
        assert_eq!(layered.swap_result, SwapResult::SwapSkipped);
        assert_eq!(layered.ca_layer_params.ca_context_id, 4);
        assert!(layered.release_fence.is_null());
    }
}
