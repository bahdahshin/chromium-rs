// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/swap_buffers_complete_params.h` and `.cc`.
//!
//! The C++ type is move-only. Rust moves are the same, and the C++ defaulted
//! special members are left to Rust.

use gpu_command_buffer_client_s1::mailbox::Mailbox;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::ca_layer_params::CALayerParams;
use ui_gfx_s3::swap_result::{SwapResponse, SwapResult, SwapTimings};

/// `gpu::SwapBuffersCompleteParams`.
#[derive(Debug, PartialEq)]
pub struct SwapBuffersCompleteParams {
    pub swap_response: SwapResponse,
    /// Damage area of the current backing buffer compared to the previous
    /// swapped buffer.
    pub frame_buffer_damage_area: Option<Rect>,
    /// Used only on macOS, to allow the browser hosted NSWindow to display
    /// content populated in the GPU process.
    pub ca_layer_params: CALayerParams,
    /// Used only on macOS, for released overlays with SkiaRenderer.
    pub released_overlays: Vec<Mailbox>,
    /// Used by the graphics pipeline to trace each individual frame swap.
    pub swap_trace_id: i64,
}

impl Default for SwapBuffersCompleteParams {
    /// `SwapBuffersCompleteParams()`: the trace id is -1.
    fn default() -> Self {
        Self {
            // The C++ members are not initialized here, so these are chosen.
            swap_response: SwapResponse {
                swap_id: 0,
                result: SwapResult::SwapAck,
                timings: SwapTimings::default(),
            },
            frame_buffer_damage_area: None,
            ca_layer_params: CALayerParams::default(),
            released_overlays: Vec::new(),
            swap_trace_id: -1,
        }
    }
}
