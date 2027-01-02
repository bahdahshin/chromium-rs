// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/zygote/zygote_fork_delegate_linux.h`.
//!
//! The delegate is the interface of a helper that forks a renderer from the
//! zygote. The implementations are in the Linux zygote, which is in no slice.

use content_public_s7::devtools_agent_host_observer::TerminationStatus;

/// `content::ZygoteForkDelegate` indexes of the file descriptors that are
/// passed to the fork.
pub mod fd_index {
    pub const BROWSER_FD_INDEX: usize = 0;
    pub const PID_ORACLE_FD_INDEX: usize = 1;
    pub const FIELD_TRIAL_FD_INDEX: usize = 2;
    pub const HISTOGRAM_FD_INDEX: usize = 3;
    /// `kNumPassedFDs`.
    pub const NUM_PASSED_FDS: usize = 4;
}

/// `content::ZygoteForkDelegate`. `pid_t` is `i32`.
pub trait ZygoteForkDelegate {
    fn init(&mut self, sandboxdesc: i32, enable_layer1_sandbox: bool);

    /// Fills in the UMA name, the sample and the boundary value.
    fn initial_uma(
        &self,
        uma_name: &mut String,
        uma_sample: &mut i32,
        uma_boundary_value: &mut i32,
    );

    /// Returns whether this delegate can help with `process_type`, and fills in
    /// the UMA values, as `initial_uma` does.
    fn can_help(
        &self,
        process_type: &str,
        uma_name: &mut String,
        uma_sample: &mut i32,
        uma_boundary_value: &mut i32,
    ) -> bool;

    fn fork(&mut self, process_type: &str, args: &[String], fds: &[i32], channel_id: &str) -> i32;

    /// Fills in the status and the exit code of process `pid`. Returns whether
    /// the status is known.
    fn get_termination_status(
        &mut self,
        pid: i32,
        known_dead: bool,
        status: &mut TerminationStatus,
        exit_code: &mut i32,
    ) -> bool;
}
