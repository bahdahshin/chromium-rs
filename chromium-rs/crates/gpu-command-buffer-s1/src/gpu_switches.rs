// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/gpu_switches.h` and `.cc`: the command line
//! switches of the client.

/// `switches`: the names of the command line switches of the GPU client.
pub mod switches {
    /// `switches::kEnableGpuClientTracing`.
    pub const ENABLE_GPU_CLIENT_TRACING: &str = "enable-gpu-client-tracing";
    /// `switches::kEnableGPUClientLogging`.
    pub const ENABLE_GPU_CLIENT_LOGGING: &str = "enable-gpu-client-logging";
}

#[cfg(test)]
mod tests {
    use super::switches::*;

    #[test]
    fn switch_names() {
        assert_eq!(ENABLE_GPU_CLIENT_TRACING, "enable-gpu-client-tracing");
        assert_eq!(ENABLE_GPU_CLIENT_LOGGING, "enable-gpu-client-logging");
    }
}
