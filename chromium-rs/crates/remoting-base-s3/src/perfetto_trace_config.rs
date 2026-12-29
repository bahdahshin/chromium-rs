// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/perfetto_trace_config.h` and `.cc`.
//!
//! `PerfettoTraceConfig::ToPerfettoConfig` is not ported. It builds a
//! `perfetto::TraceConfig` protocol buffer, and no crate in the workspace has
//! the Perfetto protocol messages. See the crate documentation.

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;

/// Default buffer size, 16 MiB, in KiB.
pub const DEFAULT_PERFETTO_BUFFER_SIZE_KB: u32 = 16 * 1024;
/// Largest buffer size, 64 MiB, in KiB.
pub const MAX_PERFETTO_BUFFER_SIZE_KB: u32 = 64 * 1024;
/// Default incremental state clear period, in milliseconds.
pub const DEFAULT_PERFETTO_CLEAR_PERIOD_MS: u32 = 500;
/// Default data source stop timeout, in milliseconds.
pub const DEFAULT_PERFETTO_DATA_SOURCE_STOP_TIMEOUT_MS: u32 = 2000;

/// The settings of a Perfetto trace session.
#[derive(Debug, Clone, PartialEq)]
pub struct PerfettoTraceConfig {
    /// Enabled Perfetto TrackEvent categories or patterns, such as
    /// `"remoting.*"`, `"remoting.video"` or `"webrtc"`. An entry that starts
    /// with `'-'` is a disabled category. All unlisted categories, except
    /// `"__metadata"`, are disabled.
    pub enabled_categories: Vec<String>,

    /// Recording duration. Zero runs until the trace is explicitly stopped or
    /// cancelled.
    pub duration: TimeDelta,

    /// Per-process in-memory buffer size in KiB (`1 <= size <= 64 MiB`).
    pub max_buffer_size_kb: u32,

    /// When true (the default), the buffer is a ring buffer. When false, the
    /// buffer discards new data when it is full.
    pub ring_buffer: bool,

    /// Incremental state clear period in milliseconds. Zero disables periodic
    /// clearing.
    pub clear_period_ms: u32,
}

impl Default for PerfettoTraceConfig {
    fn default() -> Self {
        Self {
            enabled_categories: Vec::new(),
            duration: TimeDelta::default(),
            max_buffer_size_kb: DEFAULT_PERFETTO_BUFFER_SIZE_KB,
            ring_buffer: true,
            clear_period_ms: DEFAULT_PERFETTO_CLEAR_PERIOD_MS,
        }
    }
}

impl PerfettoTraceConfig {
    /// Returns whether the buffer bounds, the duration and the categories are
    /// valid for starting a trace session.
    pub fn is_valid(&self) -> bool {
        if self.max_buffer_size_kb == 0
            || self.max_buffer_size_kb > MAX_PERFETTO_BUFFER_SIZE_KB
            || self.duration < TimeDelta::default()
        {
            return false;
        }

        // At least one non-empty entry that is not an exclusion is needed.
        self.enabled_categories.iter().any(|raw_entry| {
            let entry = trim_ascii_whitespace(raw_entry);
            !entry.is_empty() && !entry.starts_with('-')
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with(categories: &[&str]) -> PerfettoTraceConfig {
        PerfettoTraceConfig {
            enabled_categories: categories.iter().map(|c| c.to_string()).collect(),
            ..PerfettoTraceConfig::default()
        }
    }

    #[test]
    fn default_values() {
        let config = PerfettoTraceConfig::default();
        assert_eq!(config.max_buffer_size_kb, 16 * 1024);
        assert!(config.ring_buffer);
        assert_eq!(config.clear_period_ms, 500);
        assert_eq!(config.duration, TimeDelta::default());
    }

    #[test]
    fn validates_bounds_and_positive_categories() {
        let valid = config_with(&["remoting"]);
        assert!(valid.is_valid());

        let empty_categories = PerfettoTraceConfig::default();
        assert!(!empty_categories.is_valid());

        let exclusions_only = config_with(&["-remoting.debug", "   "]);
        assert!(!exclusions_only.is_valid());

        let mut zero_buffer = valid.clone();
        zero_buffer.max_buffer_size_kb = 0;
        assert!(!zero_buffer.is_valid());

        let mut oversized_buffer = valid.clone();
        oversized_buffer.max_buffer_size_kb = MAX_PERFETTO_BUFFER_SIZE_KB + 1;
        assert!(!oversized_buffer.is_valid());

        let mut negative_duration = valid;
        negative_duration.duration = TimeDelta::from_secs_f64(-1.0);
        assert!(!negative_duration.is_valid());
    }
}
