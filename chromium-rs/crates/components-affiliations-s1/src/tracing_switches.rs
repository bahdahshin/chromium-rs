// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/tracing/common/tracing_switches.{h,cc}`: the names of
//! the command-line switches of tracing. The C++ `switches::kFoo` constants
//! are `FOO` here, with the value as written in the `.cc` file.

/// `switches::kEnableBackgroundTracing`.
pub const ENABLE_BACKGROUND_TRACING: &str = "enable-background-tracing";
/// `switches::kTraceConfigFile`.
pub const TRACE_CONFIG_FILE: &str = "trace-config-file";
/// `switches::kTracePerfettoConfig`.
pub const TRACE_PERFETTO_CONFIG: &str = "trace-perfetto-config";
/// `switches::kTracePerfettoConfigFile`.
pub const TRACE_PERFETTO_CONFIG_FILE: &str = "trace-perfetto-config-file";
/// `switches::kTraceStartup`.
pub const TRACE_STARTUP: &str = "trace-startup";
/// `switches::kEnableTracing`.
pub const ENABLE_TRACING: &str = "enable-tracing";
/// `switches::kTraceConfigHandle`.
pub const TRACE_CONFIG_HANDLE: &str = "trace-config-handle";
/// `switches::kTraceBufferHandle`.
pub const TRACE_BUFFER_HANDLE: &str = "trace-buffer-handle";
/// `switches::kTraceProcessTrackUuid`.
pub const TRACE_PROCESS_TRACK_UUID: &str = "trace-process-track-uuid";
/// `switches::kTraceStartupDuration`.
pub const TRACE_STARTUP_DURATION: &str = "trace-startup-duration";
/// `switches::kTraceStartupFile`.
pub const TRACE_STARTUP_FILE: &str = "trace-startup-file";
/// `switches::kEnableTracingOutput`.
pub const ENABLE_TRACING_OUTPUT: &str = "enable-tracing-output";
/// `switches::kTraceStartupRecordMode`.
pub const TRACE_STARTUP_RECORD_MODE: &str = "trace-startup-record-mode";
/// `switches::kTraceStartupFormat`.
pub const TRACE_STARTUP_FORMAT: &str = "trace-startup-format";
/// `switches::kEnableTracingFormat`.
pub const ENABLE_TRACING_FORMAT: &str = "enable-tracing-format";
/// `switches::kTraceStartupOwner`.
pub const TRACE_STARTUP_OWNER: &str = "trace-startup-owner";
/// `switches::kPerfettoDisableInterning`.
pub const PERFETTO_DISABLE_INTERNING: &str = "perfetto-disable-interning";
/// `switches::kBackgroundTracingOutputPath`.
pub const BACKGROUND_TRACING_OUTPUT_PATH: &str = "background-tracing-output-path";
/// `switches::kTraceSmbSize`.
pub const TRACE_SMB_SIZE: &str = "trace-smb-size";
/// `switches::kDefaultTraceBufferSizeLimitInKb`.
pub const DEFAULT_TRACE_BUFFER_SIZE_LIMIT_IN_KB: &str = "default-trace-buffer-size-limit-in-kb";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names_match_the_cpp_strings() {
        assert_eq!(ENABLE_BACKGROUND_TRACING, "enable-background-tracing");
        assert_eq!(TRACE_CONFIG_FILE, "trace-config-file");
        assert_eq!(TRACE_PERFETTO_CONFIG, "trace-perfetto-config");
        assert_eq!(TRACE_PERFETTO_CONFIG_FILE, "trace-perfetto-config-file");
        assert_eq!(TRACE_STARTUP, "trace-startup");
        assert_eq!(ENABLE_TRACING, "enable-tracing");
        assert_eq!(TRACE_CONFIG_HANDLE, "trace-config-handle");
        assert_eq!(TRACE_BUFFER_HANDLE, "trace-buffer-handle");
        assert_eq!(TRACE_PROCESS_TRACK_UUID, "trace-process-track-uuid");
        assert_eq!(TRACE_STARTUP_DURATION, "trace-startup-duration");
        assert_eq!(TRACE_STARTUP_FILE, "trace-startup-file");
        assert_eq!(ENABLE_TRACING_OUTPUT, "enable-tracing-output");
        assert_eq!(TRACE_STARTUP_RECORD_MODE, "trace-startup-record-mode");
        assert_eq!(TRACE_STARTUP_FORMAT, "trace-startup-format");
        assert_eq!(ENABLE_TRACING_FORMAT, "enable-tracing-format");
        assert_eq!(TRACE_STARTUP_OWNER, "trace-startup-owner");
        assert_eq!(PERFETTO_DISABLE_INTERNING, "perfetto-disable-interning");
        assert_eq!(
            BACKGROUND_TRACING_OUTPUT_PATH,
            "background-tracing-output-path"
        );
        assert_eq!(TRACE_SMB_SIZE, "trace-smb-size");
        assert_eq!(
            DEFAULT_TRACE_BUFFER_SIZE_LIMIT_IN_KB,
            "default-trace-buffer-size-limit-in-kb"
        );
    }
}
