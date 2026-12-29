// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/content_descriptors.h`.
//!
//! The C++ header is an unscoped enum of file descriptor slots, and its values
//! are those of Linux and ChromeOS. The two `BUILDFLAG(IS_ANDROID)` entries
//! are left out, so the values below are the ones of the non-Android build.

/// `kCrashDumpSignal`.
pub const CRASH_DUMP_SIGNAL: i32 = 0;
/// `kSandboxIPCChannel`.
pub const SANDBOX_IPC_CHANNEL: i32 = 1;
/// `kMojoIPCChannel`.
pub const MOJO_IPC_CHANNEL: i32 = 2;
/// `kFieldTrialDescriptor`.
pub const FIELD_TRIAL_DESCRIPTOR: i32 = 3;
/// `kHistogramSharedMemoryDescriptor`.
pub const HISTOGRAM_SHARED_MEMORY_DESCRIPTOR: i32 = 4;
/// `kTraceConfigSharedMemoryDescriptor`.
pub const TRACE_CONFIG_SHARED_MEMORY_DESCRIPTOR: i32 = 5;
/// `kTraceOutputSharedMemoryDescriptor`.
pub const TRACE_OUTPUT_SHARED_MEMORY_DESCRIPTOR: i32 = 6;
/// `kPseudonymizationSaltDescriptor`.
pub const PSEUDONYMIZATION_SALT_DESCRIPTOR: i32 = 7;
/// `kRendererProcessSecurityStateDescriptor`.
pub const RENDERER_PROCESS_SECURITY_STATE_DESCRIPTOR: i32 = 8;
/// `kContentDynamicDescriptorStart`: the first of the IDs reserved for
/// dynamically generated descriptors.
pub const CONTENT_DYNAMIC_DESCRIPTOR_START: i32 = 100;
/// `kContentDynamicDescriptorMax`: the last of the IDs reserved for
/// dynamically generated descriptors.
pub const CONTENT_DYNAMIC_DESCRIPTOR_MAX: i32 = 199;
/// `kContentIPCDescriptorMax`: the first key that embedders can use to
/// register descriptors.
pub const CONTENT_IPC_DESCRIPTOR_MAX: i32 = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_enum_order() {
        assert_eq!(0, CRASH_DUMP_SIGNAL);
        assert_eq!(3, FIELD_TRIAL_DESCRIPTOR);
        assert_eq!(4, HISTOGRAM_SHARED_MEMORY_DESCRIPTOR);
        assert_eq!(8, RENDERER_PROCESS_SECURITY_STATE_DESCRIPTOR);
        assert_eq!(100, CONTENT_DYNAMIC_DESCRIPTOR_START);
        assert_eq!(199, CONTENT_DYNAMIC_DESCRIPTOR_MAX);
        assert_eq!(200, CONTENT_IPC_DESCRIPTOR_MAX);
    }
}
