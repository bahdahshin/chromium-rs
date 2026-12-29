// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/platform_options.{h,cc}`.

use chromium_base::command_line::CommandLine;

use super::constants::{
    SEGMENTATION_PLATFORM_DISABLE_MODEL_EXECUTION_DELAY_SWITCH,
    SEGMENTATION_PLATFORM_REFRESH_RESULTS_SWITCH,
};

/// `PlatformOptions`: the options of the segmentation platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformOptions {
    /// Ignore all the valid results of earlier model executions, and compute
    /// the segment selections again. Used to test model execution locally.
    pub force_refresh_results: bool,
    /// Models that run at startup run without the delay. The C++ default of
    /// this argument is `false`; Rust callers pass it.
    pub disable_model_execution_delay: bool,
}

impl PlatformOptions {
    /// `PlatformOptions(bool force_refresh_results, bool disable_model_execution_delay)`.
    pub fn new(force_refresh_results: bool, disable_model_execution_delay: bool) -> Self {
        Self {
            force_refresh_results,
            disable_model_execution_delay,
        }
    }

    /// `PlatformOptions::CreateDefault()`. C++ reads the process command line.
    /// Here the caller passes it.
    pub fn create_default(command_line: &CommandLine) -> Self {
        Self::new(
            command_line.has_switch(SEGMENTATION_PLATFORM_REFRESH_RESULTS_SWITCH),
            command_line.has_switch(SEGMENTATION_PLATFORM_DISABLE_MODEL_EXECUTION_DELAY_SWITCH),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_default_reads_switches() {
        let line = CommandLine::from_argv(["chrome", "--segmentation-platform-refresh-results"]);
        assert_eq!(
            PlatformOptions::create_default(&line),
            PlatformOptions::new(true, false)
        );
    }
}
