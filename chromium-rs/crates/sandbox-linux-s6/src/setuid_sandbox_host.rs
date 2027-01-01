// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/suid/client/setuid_sandbox_host.{h,cc}`.
//!
//! The host side runs in the browser process. It prepares the environment and
//! the launch options of the setuid helper, and names the exit codes of the
//! helper.
//!
//! The C++ class changes a `base::LaunchOptions` and a `base::CommandLine`,
//! and it creates a pipe with `pipe` and `close`. Those are the traits
//! [`LaunchOptions`], [`CommandLine`] and [`ClosedPipes`], which the caller
//! supplies. The environment is the trait
//! [`crate::setuid_sandbox_client::Environment`].

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::setuid_sandbox_client::{Environment, ProcessEnvironment};
use crate::suid_sandbox::{
    SuidSandboxExitCode, SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, SANDBOX_ENVIRONMENT_API_PROVIDES,
    SANDBOX_ENVIRONMENT_API_REQUEST, SANDBOX_HELPER_PID_ENVIRONMENT_VAR_NAME,
    SANDBOX_NET_NS_ENVIRONMENT_VAR_NAME, SANDBOX_PID_NS_ENVIRONMENT_VAR_NAME,
    SUID_SANDBOX_API_NUMBER, ZYGOTE_ID_FD,
};
use crate::suid_unsafe_environment_variables::{
    sandbox_saved_environment_variable, SUID_UNSAFE_ENVIRONMENT_VARIABLES,
};

/// The name of the sandbox binary that sits next to the executable.
const CHROME_SANDBOX_NAME: &str = "chrome-sandbox";

/// The environment variable of user-managed builds that names the helper.
const CHROME_DEVEL_SANDBOX_ENVIRONMENT_VAR_NAME: &str = "CHROME_DEVEL_SANDBOX";

/// The link to the executable of this process, `base::kProcSelfExe`.
const PROC_SELF_EXE: &str = "/proc/self/exe";

/// The options of a launch, `base::LaunchOptions`, as far as the setuid
/// helper changes them.
pub trait LaunchOptions {
    /// `options->allow_new_privs = allow`.
    fn set_allow_new_privs(&mut self, allow: bool);

    /// `(*environment)[name] = ""`: the variable is unset in the child, as
    /// `AlterEnvironment` does for an empty value.
    fn unset_environment_variable(&mut self, name: &str);

    /// `fds_to_remap.push_back(std::make_pair(source_fd, destination_fd))`.
    fn remap_descriptor(&mut self, source_fd: i32, destination_fd: i32);
}

/// A descriptor that the caller owns until it is dropped, `base::ScopedFD`.
pub trait ScopedFd {
    /// The descriptor, `ScopedFD::get`.
    fn get(&self) -> i32;
}

/// The creation of the pipe that the host uses as a dummy descriptor.
pub trait ClosedPipes {
    /// `pipe(pipe_fds)` followed by `close(pipe_fds[1])`: returns the reading
    /// end, which the caller owns. The writing end is closed.
    fn create_pipe_with_closed_write_end(&mut self) -> io::Result<Box<dyn ScopedFd>>;
}

/// The command line that the host prepends a wrapper to, `base::CommandLine`.
pub trait CommandLine {
    /// `CommandLine::PrependWrapper`.
    fn prepend_wrapper(&mut self, wrapper: &Path);
}

/// The real user id of this process. Safe Rust has no `getuid`, so the id is
/// read from the `Uid:` line of `/proc/self/status`. Returns `None` when the
/// line cannot be read or parsed.
fn current_uid() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Uid:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// `GetDevelSandboxPath`: the value of `CHROME_DEVEL_SANDBOX`, if it is set.
fn get_devel_sandbox_path(env: &dyn Environment) -> Option<PathBuf> {
    env.get_var(CHROME_DEVEL_SANDBOX_ENVIRONMENT_VAR_NAME)
        .map(|bytes| PathBuf::from(OsString::from_vec(bytes)))
}

/// `SetSandboxAPIEnvironmentVariable`: sets `SBX_CHROME_API_RQ` to the API
/// version of this client.
fn set_sandbox_api_environment_variable(env: &dyn Environment) {
    env.set_var(
        SANDBOX_ENVIRONMENT_API_REQUEST,
        SUID_SANDBOX_API_NUMBER.to_string().as_bytes(),
    );
}

/// `UnsetExpectedEnvironmentVariables`: marks the variables that the helper
/// sets itself, so that the child does not get them from the host.
fn unset_expected_environment_variables(options: &mut dyn LaunchOptions) {
    for name in [
        SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME,
        SANDBOX_HELPER_PID_ENVIRONMENT_VAR_NAME,
        SANDBOX_ENVIRONMENT_API_PROVIDES,
        SANDBOX_PID_NS_ENVIRONMENT_VAR_NAME,
        SANDBOX_NET_NS_ENVIRONMENT_VAR_NAME,
    ] {
        options.unset_environment_variable(name);
    }
}

/// `SaveSUIDUnsafeEnvironmentVariables`: copies each variable of the unsafe
/// list to `SANDBOX_<name>`, or removes the copy when the variable is not set.
fn save_suid_unsafe_environment_variables(env: &dyn Environment) {
    for env_var in SUID_UNSAFE_ENVIRONMENT_VARIABLES {
        // The name of a variable that is kept. The C++ code skips a name for
        // which the allocation fails. The names of the list are ASCII, so the
        // saved name is always valid UTF-8.
        let saved = match sandbox_saved_environment_variable(env_var.as_bytes())
            .and_then(|bytes| String::from_utf8(bytes).ok())
        {
            Some(saved) => saved,
            None => continue,
        };
        match env.get_var(env_var) {
            Some(value) => {
                env.set_var(&saved, &value);
            }
            None => {
                env.unset_var(&saved);
            }
        }
    }
}

/// `SetuidSandboxHost`: the host side of the setuid sandbox.
pub struct SetuidSandboxHost {
    /// Holds the environment.
    env: Box<dyn Environment>,
}

impl SetuidSandboxHost {
    /// `SetuidSandboxHost::Create`: a host for the environment of the process.
    #[must_use]
    pub fn create() -> Self {
        Self::create_with_environment(Box::new(ProcessEnvironment))
    }

    /// The constructor of the C++ class, with the environment given by the
    /// caller.
    #[must_use]
    pub fn create_with_environment(env: Box<dyn Environment>) -> Self {
        SetuidSandboxHost { env }
    }

    /// `SetuidSandboxHost::IsDisabledViaEnvironment`: the sandbox is disabled
    /// when `CHROME_DEVEL_SANDBOX` is set to the empty string.
    #[must_use]
    pub fn is_disabled_via_environment(&self) -> bool {
        match self.env.get_var(CHROME_DEVEL_SANDBOX_ENVIRONMENT_VAR_NAME) {
            Some(bytes) => bytes.is_empty(),
            None => false,
        }
    }

    /// `SetuidSandboxHost::GetSandboxBinaryPath`: the sandbox binary that is
    /// next to the executable, or the path in `CHROME_DEVEL_SANDBOX` when
    /// this is a user-managed build. Returns an empty path when neither is
    /// found.
    #[must_use]
    pub fn get_sandbox_binary_path(&self) -> PathBuf {
        // DIR_EXE is the directory of the executable. When it is not known,
        // the C++ code uses an empty directory, so the candidate is relative
        // to the working directory.
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let candidate = exe_dir.join(CHROME_SANDBOX_NAME);
        let mut sandbox_binary = PathBuf::new();
        if fs::metadata(&candidate).is_ok() {
            sandbox_binary = candidate;
        }
        // In user-managed builds, including development builds, an environment
        // variable is required to enable the sandbox.
        if sandbox_binary.as_os_str().is_empty() {
            if let Ok(exe) = fs::metadata(PROC_SELF_EXE) {
                if Some(exe.uid()) == current_uid() {
                    if let Some(devel_path) = get_devel_sandbox_path(self.env.as_ref()) {
                        sandbox_binary = devel_path;
                    }
                }
            }
        }
        sandbox_binary
    }

    /// `SetuidSandboxHost::PrependWrapper`: makes `cmd_line` start through the
    /// setuid sandbox binary.
    ///
    /// # Panics
    ///
    /// Panics (`LOG(FATAL)`) when the sandbox binary is missing, or when it is
    /// not owned by root, not set-user-ID, or not executable by others. The
    /// port checks the `S_IXOTH` bit in place of `access(X_OK)`: that bit
    /// gives execute permission to every user, which the `access` call would
    /// also find, except on a file system that is mounted `noexec`.
    pub fn prepend_wrapper(&self, cmd_line: &mut dyn CommandLine) {
        let sandbox_binary = self.get_sandbox_binary_path();
        let metadata = match fs::metadata(&sandbox_binary) {
            Ok(metadata) if !sandbox_binary.as_os_str().is_empty() => metadata,
            _ => panic!(
                "LOG(FATAL): The SUID sandbox helper binary is missing: {} Aborting now.",
                sandbox_binary.display()
            ),
        };
        let mode = metadata.permissions().mode();
        let set_user_id = 0o4000;
        let other_execute = 0o0001;
        if metadata.uid() != 0 || mode & set_user_id == 0 || mode & other_execute == 0 {
            panic!(
                "LOG(FATAL): The SUID sandbox helper binary was found, but is not configured correctly. \
                 {} must be owned by root and have mode 4755.",
                sandbox_binary.display()
            );
        }
        cmd_line.prepend_wrapper(&sandbox_binary);
    }

    /// `SetuidSandboxHost::SetupLaunchOptions`: prepares `options` for a
    /// launch through the setuid sandbox. Returns the dummy descriptor, which
    /// the caller keeps alive until the launch completes. The descriptor is
    /// the reading end of a pipe whose writing end is closed. It is mapped to
    /// `kZygoteIdFd` in the child.
    ///
    /// # Panics
    ///
    /// Panics when the pipe cannot be created (`PCHECK`).
    pub fn setup_launch_options(
        &self,
        options: &mut dyn LaunchOptions,
        pipes: &mut dyn ClosedPipes,
    ) -> Box<dyn ScopedFd> {
        // Launching a setuid binary requires PR_SET_NO_NEW_PRIVS to not be
        // used.
        options.set_allow_new_privs(true);
        unset_expected_environment_variables(options);
        // Set dummy_fd to the reading end of a closed pipe.
        let dummy_fd = match pipes.create_pipe_with_closed_write_end() {
            Ok(dummy_fd) => dummy_fd,
            Err(error) => panic!("PCHECK(pipe) failed: {error}"),
        };
        // We no longer need a dummy socket for discovering the child's PID,
        // but the sandbox is still hard-coded to expect a file descriptor at
        // kZygoteIdFd. Fixing this requires a sandbox API change.
        options.remap_descriptor(dummy_fd.get(), ZYGOTE_ID_FD);
        dummy_fd
    }

    /// `SetuidSandboxHost::SetupLaunchEnvironment`: saves the unsafe variables
    /// and sets the API request. This is done before the helper is launched.
    pub fn setup_launch_environment(&self) {
        save_suid_unsafe_environment_variables(self.env.as_ref());
        set_sandbox_api_environment_variable(self.env.as_ref());
    }

    /// `SetuidSandboxHost::DescribeExitCode`: a description of why the helper
    /// failed, when `exit_code` is one of the codes that the helper exits
    /// with on failure. Returns `None` otherwise.
    #[must_use]
    pub fn describe_exit_code(exit_code: i32) -> Option<&'static str> {
        let description = match exit_code {
            c if c == SuidSandboxExitCode::FatalError.value() => "fatal error",
            c if c == SuidSandboxExitCode::ApiVersionFailure.value() => "invalid API version",
            c if c == SuidSandboxExitCode::NamespaceFailure.value() => {
                "failed to move to new namespaces"
            }
            c if c == SuidSandboxExitCode::ChrootHelperFailure.value() => {
                "failed to spawn chroot helper"
            }
            c if c == SuidSandboxExitCode::DropRootFailure.value() => "failed to drop root",
            c if c == SuidSandboxExitCode::EnvironmentFailure.value() => {
                "failed to set up child environment"
            }
            c if c == SuidSandboxExitCode::ExecFailure.value() => "exec failed",
            _ => return None,
        };
        Some(description)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// An environment held in memory. It is shared by clones, so that a test
    /// can read the values that the host sets.
    #[derive(Clone, Default)]
    struct FakeEnvironment {
        vars: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }

    impl FakeEnvironment {
        fn set(&self, name: &str, value: &str) {
            self.vars
                .lock()
                .expect("fake environment lock")
                .insert(name.to_owned(), value.as_bytes().to_vec());
        }

        fn get(&self, name: &str) -> Option<Vec<u8>> {
            self.get_var(name)
        }
    }

    impl Environment for FakeEnvironment {
        fn get_var(&self, name: &str) -> Option<Vec<u8>> {
            self.vars
                .lock()
                .expect("fake environment lock")
                .get(name)
                .cloned()
        }

        fn set_var(&self, name: &str, value: &[u8]) -> bool {
            self.vars
                .lock()
                .expect("fake environment lock")
                .insert(name.to_owned(), value.to_vec());
            true
        }

        fn unset_var(&self, name: &str) -> bool {
            self.vars
                .lock()
                .expect("fake environment lock")
                .remove(name);
            true
        }
    }

    #[test]
    fn setup_launch_environment() {
        let test_value = "This is a test";
        let env = FakeEnvironment::default();
        // Set up environment variables to save or not save.
        env.set("LD_PRELOAD", test_value);
        env.unset_var("LD_ORIGIN_PATH");
        let host = SetuidSandboxHost::create_with_environment(Box::new(env.clone()));
        // Make sure the environment is clean.
        env.unset_var(SANDBOX_ENVIRONMENT_API_REQUEST);
        env.unset_var(SANDBOX_ENVIRONMENT_API_PROVIDES);
        host.setup_launch_environment();
        // Check if the requested API environment was set.
        let api_request = env
            .get(SANDBOX_ENVIRONMENT_API_REQUEST)
            .expect("the API request is set");
        let api_request = std::str::from_utf8(&api_request).expect("utf-8 number");
        assert_eq!(
            chromium_base::strings::string_to_int::<i32>(api_request),
            Some(SUID_SANDBOX_API_NUMBER)
        );
        // Now check if LD_PRELOAD was saved to SANDBOX_LD_PRELOAD.
        assert_eq!(
            env.get("SANDBOX_LD_PRELOAD"),
            Some(test_value.as_bytes().to_vec())
        );
        // Check that LD_ORIGIN_PATH was not saved.
        assert!(!env.has_var("SANDBOX_LD_ORIGIN_PATH"));
    }

    #[test]
    fn unset_variable_removes_the_saved_copy() {
        let env = FakeEnvironment::default();
        env.set("SANDBOX_TMPDIR", "stale");
        let host = SetuidSandboxHost::create_with_environment(Box::new(env.clone()));
        host.setup_launch_environment();
        assert!(!env.has_var("SANDBOX_TMPDIR"));
    }

    #[test]
    fn saved_copy_keeps_bytes_that_are_not_utf8() {
        let env = FakeEnvironment::default();
        env.vars
            .lock()
            .expect("fake environment lock")
            .insert("TZDIR".to_owned(), vec![0xFF, b'/', 0x80]);
        let host = SetuidSandboxHost::create_with_environment(Box::new(env.clone()));
        host.setup_launch_environment();
        assert_eq!(env.get("SANDBOX_TZDIR"), Some(vec![0xFF, b'/', 0x80]));
    }

    #[test]
    fn disabled_when_devel_path_is_empty() {
        let env = FakeEnvironment::default();
        env.set(CHROME_DEVEL_SANDBOX_ENVIRONMENT_VAR_NAME, "");
        let host = SetuidSandboxHost::create_with_environment(Box::new(env));
        assert!(host.is_disabled_via_environment());
    }

    #[test]
    fn not_disabled_when_devel_path_is_set() {
        let env = FakeEnvironment::default();
        env.set(
            CHROME_DEVEL_SANDBOX_ENVIRONMENT_VAR_NAME,
            "/usr/bin/sandbox",
        );
        let host = SetuidSandboxHost::create_with_environment(Box::new(env));
        assert!(!host.is_disabled_via_environment());
    }

    #[test]
    fn get_sandbox_binary_path() {
        // Only checks that the call returns; the path depends on the
        // installation.
        let host = SetuidSandboxHost::create_with_environment(Box::new(FakeEnvironment::default()));
        let _ = host.get_sandbox_binary_path();
    }

    #[derive(Default)]
    struct FakeOptions {
        allow_new_privs: Option<bool>,
        unset: Vec<String>,
        remapped: Vec<(i32, i32)>,
    }

    impl LaunchOptions for FakeOptions {
        fn set_allow_new_privs(&mut self, allow: bool) {
            self.allow_new_privs = Some(allow);
        }

        fn unset_environment_variable(&mut self, name: &str) {
            self.unset.push(name.to_owned());
        }

        fn remap_descriptor(&mut self, source_fd: i32, destination_fd: i32) {
            self.remapped.push((source_fd, destination_fd));
        }
    }

    struct FakeFd(i32);

    impl ScopedFd for FakeFd {
        fn get(&self) -> i32 {
            self.0
        }
    }

    struct FakePipes {
        next_fd: i32,
        created: usize,
    }

    impl ClosedPipes for FakePipes {
        fn create_pipe_with_closed_write_end(&mut self) -> io::Result<Box<dyn ScopedFd>> {
            self.created += 1;
            Ok(Box::new(FakeFd(self.next_fd)))
        }
    }

    #[test]
    fn setup_launch_options_sets_privileges_unsets_and_remaps() {
        let host = SetuidSandboxHost::create_with_environment(Box::new(FakeEnvironment::default()));
        let mut options = FakeOptions::default();
        let mut pipes = FakePipes {
            next_fd: 11,
            created: 0,
        };
        let dummy = host.setup_launch_options(&mut options, &mut pipes);
        assert_eq!(dummy.get(), 11);
        assert_eq!(pipes.created, 1);
        assert_eq!(options.allow_new_privs, Some(true));
        assert_eq!(
            options.unset,
            vec![
                "SBX_D",
                "SBX_HELPER_PID",
                "SBX_CHROME_API_PRV",
                "SBX_PID_NS",
                "SBX_NET_NS",
            ]
        );
        assert_eq!(options.remapped, vec![(11, ZYGOTE_ID_FD)]);
    }

    #[test]
    fn describe_exit_code() {
        // Exit codes used by Chrome itself are not attributed to the helper.
        assert_eq!(SetuidSandboxHost::describe_exit_code(0), None);
        assert_eq!(SetuidSandboxHost::describe_exit_code(1), None);
        for exit_code in [80, 81, 82, 83, 84, 85, 86] {
            assert!(SetuidSandboxHost::describe_exit_code(exit_code).is_some());
        }
        assert_eq!(
            SetuidSandboxHost::describe_exit_code(86),
            Some("exec failed")
        );
    }
}
