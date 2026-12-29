// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/updater/get_updater_scope.h` and `.cc`, the Linux and ChromeOS
//! branches.
//!
//! The C++ functions without a command line read the process command line.
//! Here the caller passes it, since `chromium-base` has no copy of it. The
//! Windows branches are not ported: they use the Windows tag helpers and the
//! Google Update shim path.

use chrome_updater_6::tag::{NeedsAdmin, TagArgs};
use chrome_updater_s1::constants::SYSTEM_SWITCH;
use chrome_updater_s1::updater_scope::{is_system_install, UpdaterScope};
use chromium_base::command_line::CommandLine;

/// `IsSystemProcessForCommandLine` (in an anonymous namespace in C++).
fn is_system_process_for_command_line(command_line: &CommandLine) -> bool {
    command_line.has_switch(SYSTEM_SWITCH)
}

/// `NeedsAdminFromTagArgs`: the first app's requirement, else the runtime
/// mode's, else none.
pub fn needs_admin_from_tag_args(tag_args: Option<&TagArgs>) -> Option<NeedsAdmin> {
    let tag_args = tag_args?;
    if let Some(app) = tag_args.apps.first() {
        return app.needs_admin;
    }
    if let Some(runtime_mode) = &tag_args.runtime_mode {
        return runtime_mode.needs_admin;
    }
    None
}

/// `IsPrefersForCommandLine`. On Linux and ChromeOS this is always `false`.
pub fn is_prefers_for_command_line(_command_line: &CommandLine) -> bool {
    false
}

/// `GetUpdaterScopeForCommandLine`, the Linux branch: the system scope when the
/// command line has the system switch, else the user scope.
pub fn get_updater_scope_for_command_line(command_line: &CommandLine) -> UpdaterScope {
    if is_system_process_for_command_line(command_line) {
        UpdaterScope::System
    } else {
        UpdaterScope::User
    }
}

/// `GetUpdaterScope()`. The C++ function reads the process command line, which
/// the caller passes here.
pub fn get_updater_scope(command_line: &CommandLine) -> UpdaterScope {
    get_updater_scope_for_command_line(command_line)
}

/// `IsSystemInstall()`. The C++ function reads the process command line, which
/// the caller passes here.
pub fn is_system_install_for_current_process(command_line: &CommandLine) -> bool {
    is_system_install(get_updater_scope(command_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `GetUpdaterScopeForCommandLineTest.NoParams`.
    #[test]
    fn no_params() {
        let command_line = CommandLine::from_argv(["updater"]);
        assert_eq!(
            get_updater_scope_for_command_line(&command_line),
            UpdaterScope::User
        );
        assert!(!is_prefers_for_command_line(&command_line));
    }

    /// `GetUpdaterScopeForCommandLineTest.System`.
    #[test]
    fn system() {
        let command_line = CommandLine::from_argv(["updater", "--system"]);
        assert_eq!(
            get_updater_scope_for_command_line(&command_line),
            UpdaterScope::System
        );
        assert!(!is_prefers_for_command_line(&command_line));
    }
}
