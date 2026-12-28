// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/agent_integration_configurator_linux.{h,cc}`.
//!
//! The C++ runs the agent binary on a sequenced background task runner and
//! posts the reply back. This port runs the command on the calling thread and
//! calls the callback before returning. `access(X_OK)` is approximated by the
//! execute bits of the file's metadata, since the standard library has no
//! `access` call: see `is_executable` and the crate documentation.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use remoting_host_s2::agent_integration_configurator::{
    AgentIntegrationConfigurator, IsAgentIntegrationEnabledCallback, IsSupportedCallback,
    SetAgentIntegrationEnabledCallback, BINARY_NAME,
};

#[cfg(test)]
mod tests;

/// `AgentIntegrationConfiguratorLinux::kDefaultCommandTimeout` (10 seconds).
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

/// Size of the single `read` of the command's output, as in the C++ buffer.
const OUTPUT_BUFFER_SIZE: usize = 64;

/// `GetBinaryPath`: `BINARY_NAME` in the directory `binary_dir`, or in the
/// directory of the running executable (`base::DIR_EXE`) when `binary_dir` is
/// `None`. Returns `None` when the executable's path cannot be found.
fn get_binary_path(binary_dir: Option<&Path>) -> Option<PathBuf> {
    let dir = match binary_dir {
        Some(dir) => dir.to_path_buf(),
        None => {
            let exe = match std::env::current_exe() {
                Ok(exe) => exe,
                Err(error) => {
                    eprintln!("Failed to get current executable directory: {error}");
                    return None;
                }
            };
            exe.parent()?.to_path_buf()
        }
    };
    Some(dir.join(BINARY_NAME))
}

/// Whether the file at `path` has any execute bit set. This is not the same
/// check as `access(X_OK)`, which also depends on the owner and group of the
/// file and on the user that runs the process. A directory without any
/// execute bit is refused here, although root may get `access` for it.
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Ok(metadata) => metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

/// `CheckIsSupported`.
fn check_is_supported(binary_dir: Option<&Path>) -> bool {
    match get_binary_path(binary_dir) {
        Some(path) => is_executable(&path),
        None => false,
    }
}

/// `RunCommandWithTimeout`. When `want_output` is set, the command's standard
/// output is read with one `read` of up to 64 bytes, after the command exits.
/// Returns `(success, output)`.
fn run_command_with_timeout(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    want_output: bool,
) -> (bool, Vec<u8>) {
    let command_line = format!("{} {}", program.display(), args.join(" "));
    let mut command = Command::new(program);
    command.args(args);
    if want_output {
        command.stdout(Stdio::piped());
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            eprintln!("Failed to launch {command_line}: {error}");
            return (false, Vec::new());
        }
    };
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                eprintln!("Failed to wait for {command_line}: {error}");
                let _ = child.kill();
                let _ = child.wait();
                return (false, Vec::new());
            }
        }
        if Instant::now() >= deadline {
            eprintln!("Timed out waiting for {command_line}");
            let _ = child.kill();
            let _ = child.wait();
            return (false, Vec::new());
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    if !status.success() {
        eprintln!("{command_line} exited with code: {:?}", status.code());
        return (false, Vec::new());
    }
    if !want_output {
        return (true, Vec::new());
    }
    let mut buffer = [0u8; OUTPUT_BUFFER_SIZE];
    let Some(stdout) = child.stdout.as_mut() else {
        eprintln!("Failed to read output from {command_line}");
        return (false, Vec::new());
    };
    loop {
        match stdout.read(&mut buffer) {
            Ok(count) => return (true, buffer[..count].to_vec()),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                eprintln!("Failed to read output from {command_line}: {error}");
                return (false, Vec::new());
            }
        }
    }
}

/// `base::IsAsciiWhitespace` for the characters that `TRIM_ALL` removes:
/// tab, line feed, vertical tab, form feed, carriage return and space.
fn is_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | b' ')
}

/// `base::TrimWhitespaceASCII` with `TRIM_ALL`: removes ASCII whitespace at
/// both ends. The bytes need not be UTF-8.
fn trim_whitespace_ascii(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|&b| !is_ascii_whitespace(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|&b| !is_ascii_whitespace(b))
        .map_or(start, |i| i + 1);
    &bytes[start..end]
}

/// `QueryAgentIntegrationStatus`: runs `<binary> status` and parses the output.
fn query_agent_integration_status(binary_dir: Option<&Path>, timeout: Duration) -> bool {
    let Some(binary_path) = get_binary_path(binary_dir) else {
        return false;
    };
    let (ok, output) = run_command_with_timeout(&binary_path, &["status"], timeout, true);
    if !ok {
        return false;
    }
    let trimmed = trim_whitespace_ascii(&output);
    if trimmed == b"enabled" {
        return true;
    }
    if trimmed == b"disabled" {
        return false;
    }
    eprintln!(
        "Unexpected output from {} status: {}",
        binary_path.display(),
        String::from_utf8_lossy(trimmed)
    );
    false
}

/// `ExecuteSetAgentIntegrationState`: runs `<binary> enable` or `disable`.
fn execute_set_agent_integration_state(
    binary_dir: Option<&Path>,
    enabled: bool,
    timeout: Duration,
) -> bool {
    let Some(binary_path) = get_binary_path(binary_dir) else {
        return false;
    };
    let arg = if enabled { "enable" } else { "disable" };
    run_command_with_timeout(&binary_path, &[arg], timeout, false).0
}

/// `AgentIntegrationConfigurator::IsSupported` with the agent binary looked up
/// in `binary_dir`, or next to the executable when it is `None`.
fn is_supported_in(binary_dir: Option<&Path>, callback: IsSupportedCallback) {
    callback(check_is_supported(binary_dir));
}

/// `AgentIntegrationConfiguratorLinux`.
pub struct AgentIntegrationConfiguratorLinux {
    command_timeout: Duration,
    /// The directory of the agent binary. `None` means the directory of the
    /// running executable, which is `base::DIR_EXE` in the C++.
    binary_dir: Option<PathBuf>,
}

impl Default for AgentIntegrationConfiguratorLinux {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentIntegrationConfiguratorLinux {
    pub fn new() -> Self {
        Self {
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
            binary_dir: None,
        }
    }

    /// `SetCommandTimeoutForTesting`.
    pub fn set_command_timeout_for_testing(&mut self, timeout: Duration) {
        self.command_timeout = timeout;
    }
}

impl AgentIntegrationConfigurator for AgentIntegrationConfiguratorLinux {
    fn is_agent_integration_enabled(&mut self, callback: IsAgentIntegrationEnabledCallback) {
        callback(query_agent_integration_status(
            self.binary_dir.as_deref(),
            self.command_timeout,
        ));
    }

    fn set_agent_integration_enabled(
        &mut self,
        enabled: bool,
        callback: SetAgentIntegrationEnabledCallback,
    ) {
        callback(execute_set_agent_integration_state(
            self.binary_dir.as_deref(),
            enabled,
            self.command_timeout,
        ));
    }
}

/// `AgentIntegrationConfigurator::IsSupported`: whether the agent binary is
/// present and executable. The callback gets the answer.
pub fn is_supported(callback: IsSupportedCallback) {
    is_supported_in(None, callback);
}

/// `AgentIntegrationConfigurator::Create`.
pub fn create() -> Box<dyn AgentIntegrationConfigurator> {
    Box::new(AgentIntegrationConfiguratorLinux::new())
}
