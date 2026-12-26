// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/enabled_state_provider.{h,cc}`.
//!
//! The C++ reads `base::CommandLine::ForCurrentProcess()`. This port takes the
//! command line as an argument, since the crates have no process-wide one. The
//! test override is per thread, because the tests run on several threads.

use chromium_base::command_line::CommandLine;
use std::cell::Cell;

/// `switches::kForceFieldTrials` in `base/base_switches.h`.
pub const FORCE_FIELD_TRIALS_SWITCH: &str = "force-fieldtrials";

thread_local! {
    // Some browser_tests enable metrics reporting independent of the presence of
    // kForceFieldTrials:
    // - MetricsServiceBrowserFilesTest.FilesRemain
    // - MetricsInternalsUIBrowserTestWithLog.All
    static IGNORE_FORCE_FIELD_TRIALS_FOR_TESTING: Cell<bool> = const { Cell::new(false) };
}

/// An interface that provides whether metrics should be reported.
pub trait EnabledStateProvider {
    /// Indicates that the user has provided consent to collect and report
    /// metrics.
    fn is_consent_given(&self) -> bool;

    /// Should collection and reporting be enabled. This depends on consent
    /// being given, and on the process not forcing field trials.
    fn is_reporting_enabled(&self, command_line: &CommandLine) -> bool {
        // Disable metrics reporting when field trials are forced, as otherwise
        // this would pollute experiment results in UMA. This is done here and not
        // in is_consent_given() so that field trial entropy logic is not affected.
        self.is_consent_given()
            && (IGNORE_FORCE_FIELD_TRIALS_FOR_TESTING.with(Cell::get)
                || !command_line.has_switch(FORCE_FIELD_TRIALS_SWITCH))
    }
}

/// Enables or disables checking whether field trials are forced or not in
/// [`EnabledStateProvider::is_reporting_enabled`], on the calling thread.
pub fn set_ignore_force_field_trials_for_testing(ignore_trials: bool) {
    IGNORE_FORCE_FIELD_TRIALS_FOR_TESTING.with(|flag| flag.set(ignore_trials));
}
