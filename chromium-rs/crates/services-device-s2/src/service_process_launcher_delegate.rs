// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/service_manager/service_process_launcher_delegate.h`.

use chromium_base::command_line::CommandLine;
use services_service_manager_public_cpp_1::identity::Identity;

/// `ServiceProcessLauncherDelegate`.
///
/// The C++ comment warns that the call is made on a background thread. This
/// port does not model threads.
pub trait ServiceProcessLauncherDelegate {
    /// `AdjustCommandLineArgumentsForTarget()`: adjusts the command line for
    /// launching the target app.
    fn adjust_command_line_arguments_for_target(
        &mut self,
        target: &Identity,
        command_line: &mut CommandLine,
    );
}
