// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/host/agent_integration_configurator_linux_unittest.cc`.
//!
//! The C++ tests move `base::DIR_EXE` to a temporary directory. This port
//! gives the configurator that directory directly, and `is_supported_in`
//! takes it as an argument. The tests that use `Create()` in C++ use the
//! configurator type here, which `create()` builds with the same defaults.

use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use remoting_host_s2::agent_integration_configurator::{AgentIntegrationConfigurator, BINARY_NAME};

use super::{is_supported_in, AgentIntegrationConfiguratorLinux};

/// Permissions of `FILE_PERMISSION_READ_BY_USER | WRITE_BY_USER |
/// EXECUTE_BY_USER`.
const USER_RWX: u32 = 0o700;
/// Permissions of `FILE_PERMISSION_READ_BY_USER | WRITE_BY_USER`.
const USER_RW: u32 = 0o600;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// Held by each test while it writes and runs its script. A script that is
/// written while another test's thread forks can fail with `ETXTBSY` when it
/// is started, because the forked child still holds the file open for writing.
static SCRIPT_LOCK: Mutex<()> = Mutex::new(());

/// A temporary directory that is removed when the test ends. It holds
/// `SCRIPT_LOCK` until then.
struct TempDir {
    path: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

impl TempDir {
    fn new() -> Self {
        let lock = SCRIPT_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "agent-integration-configurator-test-{}-{number}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        let created = std::fs::create_dir_all(&path);
        assert!(created.is_ok(), "creating {}", path.display());
        Self { path, _lock: lock }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// `WriteBinaryScript`: writes a shell script as the agent binary in `dir`,
/// with the given permission bits.
fn write_binary_script(dir: &Path, script_body: &str, permissions: u32) -> PathBuf {
    let binary_path = dir.join(BINARY_NAME);
    let content = format!("#!/bin/sh\n{script_body}\n");
    let written = std::fs::write(&binary_path, content);
    assert!(written.is_ok(), "writing the script");
    let mode = std::fs::set_permissions(&binary_path, std::fs::Permissions::from_mode(permissions));
    assert!(mode.is_ok(), "setting the permissions");
    binary_path
}

/// The boolean that a callback received, or `None` when it was not called.
type Received = Rc<Cell<Option<bool>>>;

/// A callback that records the boolean it is given.
fn recording_callback() -> (Box<dyn FnOnce(bool)>, Received) {
    let result = Rc::new(Cell::new(None));
    let recorded = Rc::clone(&result);
    (Box::new(move |value| recorded.set(Some(value))), result)
}

/// The value that the callback received. Panics when it was not called.
fn received(result: &Rc<Cell<Option<bool>>>) -> bool {
    let value = result.get();
    assert!(value.is_some(), "the callback was called");
    value.unwrap_or(false)
}

/// A configurator whose agent binary is in `dir`, as `Create()` gives it with
/// the executable directory moved to `dir` in C++.
fn configurator_in(dir: &Path) -> AgentIntegrationConfiguratorLinux {
    let mut configurator = AgentIntegrationConfiguratorLinux::new();
    configurator.binary_dir = Some(dir.to_path_buf());
    configurator
}

#[test]
fn is_supported_false_when_binary_missing() {
    let dir = TempDir::new();
    let (callback, result) = recording_callback();
    is_supported_in(Some(dir.path()), callback);
    assert!(!received(&result));
}

#[test]
fn is_supported_false_when_binary_not_executable() {
    let dir = TempDir::new();
    write_binary_script(dir.path(), "exit 0", USER_RW);
    let (callback, result) = recording_callback();
    is_supported_in(Some(dir.path()), callback);
    assert!(!received(&result));
}

#[test]
fn is_supported_true_when_binary_exists_and_is_executable() {
    let dir = TempDir::new();
    write_binary_script(dir.path(), "exit 0", USER_RWX);
    let (callback, result) = recording_callback();
    is_supported_in(Some(dir.path()), callback);
    assert!(received(&result));
}

#[test]
fn is_agent_integration_enabled_status_enabled() {
    let dir = TempDir::new();
    write_binary_script(
        dir.path(),
        "if [ \"$1\" = \"status\" ]; then\n  echo \"enabled\"\n  exit 0\nfi\nexit 1",
        USER_RWX,
    );
    let mut configurator = configurator_in(dir.path());
    let (callback, result) = recording_callback();
    configurator.is_agent_integration_enabled(callback);
    assert!(received(&result));
}

#[test]
fn is_agent_integration_enabled_status_disabled() {
    let dir = TempDir::new();
    write_binary_script(
        dir.path(),
        "if [ \"$1\" = \"status\" ]; then\n  echo \"disabled\"\n  exit 0\nfi\nexit 1",
        USER_RWX,
    );
    let mut configurator = configurator_in(dir.path());
    let (callback, result) = recording_callback();
    configurator.is_agent_integration_enabled(callback);
    assert!(!received(&result));
}

#[test]
fn is_agent_integration_enabled_unexpected_output_or_failure() {
    let dir = TempDir::new();
    write_binary_script(dir.path(), "echo \"unexpected\"\nexit 0", USER_RWX);
    let mut configurator = configurator_in(dir.path());
    let (callback, result) = recording_callback();
    configurator.is_agent_integration_enabled(callback);
    assert!(!received(&result));

    write_binary_script(dir.path(), "exit 1", USER_RWX);
    let (fail_callback, fail_result) = recording_callback();
    configurator.is_agent_integration_enabled(fail_callback);
    assert!(!received(&fail_result));
}

#[test]
fn set_agent_integration_enabled_enable_and_disable() {
    let dir = TempDir::new();
    let args_file = dir.path().join("last_arg.txt");
    write_binary_script(
        dir.path(),
        &format!("echo -n \"$1\" > \"{}\"\nexit 0", args_file.display()),
        USER_RWX,
    );
    let mut configurator = configurator_in(dir.path());

    let (enable_callback, enable_result) = recording_callback();
    configurator.set_agent_integration_enabled(true, enable_callback);
    assert!(received(&enable_result));
    let recorded_arg = std::fs::read_to_string(&args_file);
    assert_eq!(recorded_arg.ok().as_deref(), Some("enable"));

    let (disable_callback, disable_result) = recording_callback();
    configurator.set_agent_integration_enabled(false, disable_callback);
    assert!(received(&disable_result));
    let recorded_arg = std::fs::read_to_string(&args_file);
    assert_eq!(recorded_arg.ok().as_deref(), Some("disable"));
}

#[test]
fn set_agent_integration_enabled_failure() {
    let dir = TempDir::new();
    write_binary_script(dir.path(), "exit 1", USER_RWX);
    let mut configurator = configurator_in(dir.path());
    let (callback, result) = recording_callback();
    configurator.set_agent_integration_enabled(true, callback);
    assert!(!received(&result));
}

#[test]
fn is_agent_integration_enabled_timeout() {
    let dir = TempDir::new();
    write_binary_script(dir.path(), "exec sleep 10", USER_RWX);
    let mut configurator = configurator_in(dir.path());
    configurator.set_command_timeout_for_testing(Duration::from_millis(50));
    let (callback, result) = recording_callback();
    configurator.is_agent_integration_enabled(callback);
    assert!(!received(&result));
}

#[test]
fn set_agent_integration_enabled_timeout() {
    let dir = TempDir::new();
    write_binary_script(dir.path(), "exec sleep 10", USER_RWX);
    let mut configurator = configurator_in(dir.path());
    configurator.set_command_timeout_for_testing(Duration::from_millis(50));
    let (callback, result) = recording_callback();
    configurator.set_agent_integration_enabled(true, callback);
    assert!(!received(&result));
}
