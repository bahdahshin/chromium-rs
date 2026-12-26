// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/gpu_control_client.h`.

/// `gpu::GpuControlClient`: the client of a `GpuControl`, which tells it about
/// the context. The `ui/gl/gpu_preference.h` include of the C++ header is not
/// needed for the interface, so it is not ported.
pub trait GpuControlClient {
    /// `OnGpuControlLostContext()`: the context was lost. It is called once for
    /// any `GpuControl`.
    fn on_gpu_control_lost_context(&self);

    /// `OnGpuControlLostContextMaybeReentrant()`: may be called inside a call
    /// from the client to the `GpuControl`. It only updates the state, so that
    /// the loss is visible while the stack unwinds. The client is also told
    /// with `on_gpu_control_lost_context` later.
    fn on_gpu_control_lost_context_maybe_reentrant(&self);

    /// `OnGpuControlErrorMessage(message, id)`. The message may not be UTF-8.
    fn on_gpu_control_error_message(&self, message: &[u8], id: i32);

    /// `OnGpuControlReturnData(data)`: data that the WebGPU decoder sent.
    fn on_gpu_control_return_data(&self, data: &[u8]);
}
