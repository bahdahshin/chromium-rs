// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/logging.h` and `.cc`: the switch that turns on
//! the logging of the GPU client.
//!
//! The C++ logs only in builds with DCHECKs on, or with the
//! `GPU_ENABLE_CLIENT_LOGGING` define. Here the logging is compiled in debug
//! builds, and the switch is read from the process command line.

use chromium_base::command_line::CommandLine;
use gpu_command_buffer_s1::gpu_switches::switches::ENABLE_GPU_CLIENT_LOGGING;

/// `GPU_CLIENT_DEBUG`: the client logging is compiled in. It follows
/// `DCHECK_IS_ON()`, which is `debug_assertions` here.
pub const GPU_CLIENT_DEBUG: bool = cfg!(debug_assertions);

/// `gpu::LogSettings`: whether the GPU client logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogSettings {
    enabled: bool,
}

impl LogSettings {
    /// `LogSettings()`: enabled when the process has the GPU client logging
    /// switch, in a build where the logging is compiled.
    pub fn new() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let command_line = CommandLine::from_argv(args.iter().map(String::as_str));
        Self::from_command_line(&command_line)
    }

    /// The settings for a command line. This is what `new` does with the
    /// command line of the process.
    pub fn from_command_line(command_line: &CommandLine) -> Self {
        let enabled = GPU_CLIENT_DEBUG && command_line.has_switch(ENABLE_GPU_CLIENT_LOGGING);
        Self { enabled }
    }

    /// `enabled()`.
    pub fn enabled(&self) -> bool {
        self.enabled
    }
}

impl Default for LogSettings {
    fn default() -> Self {
        Self::new()
    }
}

/// `GPU_CLIENT_LOG(args)`: prints `args` when the settings are enabled.
#[macro_export]
macro_rules! gpu_client_log {
    ($settings:expr, $($arg:tt)*) => {
        if $settings.enabled() {
            eprintln!($($arg)*);
        }
    };
}
