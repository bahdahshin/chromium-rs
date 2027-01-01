// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/suid/client/setuid_sandbox_client.{h,cc}`.
//!
//! The C++ code reads the process environment through `base::Environment`,
//! and talks to the setuid helper through raw file descriptors: `write`,
//! `read`, `waitpid`, `fstat` and `close`. Safe Rust cannot use a raw
//! descriptor without `unsafe`, so those calls are the trait
//! [`ChrootIpc`], which the caller supplies. The environment is the trait
//! [`Environment`], with the real process environment as
//! [`ProcessEnvironment`].

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use chromium_base::strings::string_to_int;

use crate::suid_sandbox::{
    MSG_CHROOT_SUCCESSFUL, SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME,
    SANDBOX_ENVIRONMENT_API_PROVIDES, SANDBOX_HELPER_PID_ENVIRONMENT_VAR_NAME,
    SANDBOX_NET_NS_ENVIRONMENT_VAR_NAME, SANDBOX_PID_NS_ENVIRONMENT_VAR_NAME,
    SUID_SANDBOX_API_NUMBER,
};

/// `base::Environment`: the variables of the process. A value is kept as the
/// bytes of the operating system, as the C++ `std::string` keeps it. The
/// methods take `&self`, so that a shared environment can be changed.
pub trait Environment {
    /// `base::Environment::GetVar`: the value of `name`, or `None` when it is
    /// not set.
    fn get_var(&self, name: &str) -> Option<Vec<u8>>;

    /// `base::Environment::SetVar`: sets `name` to `value`. Returns `false`
    /// when the variable cannot be set.
    fn set_var(&self, name: &str, value: &[u8]) -> bool;

    /// `base::Environment::UnSetVar`: removes `name`. Returns `false` when
    /// the variable cannot be removed.
    fn unset_var(&self, name: &str) -> bool;

    /// `base::Environment::HasVar`.
    fn has_var(&self, name: &str) -> bool {
        self.get_var(name).is_some()
    }
}

/// The environment of the running process. It uses `std::env`, which changes
/// the process environment for every thread, as `setenv` does in the C++
/// code.
pub struct ProcessEnvironment;

/// Whether `name` can be a variable name of the process environment. Names
/// that are empty, or that contain `=` or NUL, are refused, where `setenv`
/// and `unsetenv` fail.
fn is_valid_variable_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['=', '\0'])
}

impl Environment for ProcessEnvironment {
    fn get_var(&self, name: &str) -> Option<Vec<u8>> {
        std::env::var_os(name).map(OsStringExt::into_vec)
    }

    fn set_var(&self, name: &str, value: &[u8]) -> bool {
        if !is_valid_variable_name(name) || value.contains(&0) {
            return false;
        }
        // The name and the value are checked above, so `set_var` does not
        // panic.
        std::env::set_var(name, OsStr::from_bytes(value));
        true
    }

    fn unset_var(&self, name: &str) -> bool {
        if !is_valid_variable_name(name) {
            return false;
        }
        std::env::remove_var(name);
        true
    }
}

/// The calls on the IPC descriptor and on the helper process that the client
/// makes. Every descriptor is an `int` that the process owns. The client does
/// not close the IPC descriptor.
pub trait ChrootIpc {
    /// `HANDLE_EINTR(write(ipc_fd, &kMsgChrootMe, 1)) == 1`: writes the byte
    /// `C` to `ipc_fd`. Returns `true` when one byte was written.
    fn write_chroot_me(&mut self, ipc_fd: i32) -> bool;

    /// `HANDLE_EINTR(waitpid(helper_pid, NULL, 0)) >= 0`: waits for the
    /// helper. A negative `helper_pid` waits for any child. Returns `true`
    /// when the wait succeeded.
    fn wait_for_helper(&mut self, helper_pid: i32) -> bool;

    /// `HANDLE_EINTR(read(ipc_fd, &reply, 1)) == 1`: reads one byte from
    /// `ipc_fd`. Returns the byte, or `None` when no byte was read.
    fn read_reply(&mut self, ipc_fd: i32) -> Option<u8>;

    /// `fstat(kZygoteIdFd)` with `S_ISFIFO` on the result. An error is
    /// returned when `fstat` fails.
    fn zygote_id_fd_is_fifo(&mut self) -> io::Result<bool>;

    /// `close(kZygoteIdFd)`.
    fn close_zygote_id_fd(&mut self) -> io::Result<()>;
}

/// Whether opening `/proc/self/exe` fails. The C++ code uses it as the check
/// that the file system is no longer accessible, and says it prefers `/` for
/// the check, but that gives false positives when running as root.
fn is_file_system_access_denied() -> bool {
    File::open("/proc/self/exe").is_err()
}

/// `GetHelperApi`: the API version that the helper gives in the environment.
/// Zero when the variable is not set, and -1 when it is not a number.
fn get_helper_api(env: &dyn Environment) -> i32 {
    match env.get_var(SANDBOX_ENVIRONMENT_API_PROVIDES) {
        None => 0, // Assume API version 0 if no environment was found.
        Some(bytes) => parse_int(&bytes).unwrap_or(-1),
    }
}

/// `EnvToInt`: the integer value of a variable, or -1 when the variable is
/// not set, is empty, or is not a number.
fn env_to_int(env: &dyn Environment, var_name: &str) -> i32 {
    match env.get_var(var_name) {
        Some(bytes) if !bytes.is_empty() => parse_int(&bytes).unwrap_or(-1),
        _ => -1,
    }
}

/// `base::StringToInt` on the bytes of a variable. A value that is not UTF-8
/// is not a number.
fn parse_int(bytes: &[u8]) -> Option<i32> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(string_to_int::<i32>)
}

/// `GetHelperPID`: the process id of the helper, or -1.
fn get_helper_pid(env: &dyn Environment) -> i32 {
    env_to_int(env, SANDBOX_HELPER_PID_ENVIRONMENT_VAR_NAME)
}

/// `GetIPCDescriptor`: the IPC descriptor, or -1.
fn get_ipc_descriptor(env: &dyn Environment) -> i32 {
    env_to_int(env, SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME)
}

/// `SetuidSandboxClient`: the client side of the setuid sandbox.
pub struct SetuidSandboxClient {
    /// Holds the environment. Never absent.
    env: Box<dyn Environment>,
    /// The calls on the IPC descriptor and on the helper.
    ipc: Box<dyn ChrootIpc>,
    sandboxed: bool,
}

impl SetuidSandboxClient {
    /// `SetuidSandboxClient::Create`: a client for the environment of the
    /// process, with the IPC calls of `ipc`.
    #[must_use]
    pub fn create(ipc: Box<dyn ChrootIpc>) -> Self {
        Self::create_with_environment(Box::new(ProcessEnvironment), ipc)
    }

    /// The constructor of the C++ class, with the environment given by the
    /// caller. The C++ class takes the environment in its private constructor.
    #[must_use]
    pub fn create_with_environment(env: Box<dyn Environment>, ipc: Box<dyn ChrootIpc>) -> Self {
        SetuidSandboxClient {
            env,
            ipc,
            sandboxed: false,
        }
    }

    /// `SetuidSandboxClient::CloseDummyFile`: closes the dummy descriptor
    /// that the sandbox ABI requires.
    ///
    /// # Panics
    ///
    /// Panics when the process is not a child of the setuid sandbox
    /// (`CHECK`), when `fstat` fails (`PCHECK`), when the descriptor is not a
    /// pipe (`CHECK`), or when `close` fails (`PCHECK`).
    pub fn close_dummy_file(&mut self) {
        assert!(self.is_suid_sandbox_child(), "CHECK(IsSuidSandboxChild())");
        // Sanity check that kZygoteIdFd refers to a pipe.
        match self.ipc.zygote_id_fd_is_fifo() {
            Ok(is_fifo) => assert!(is_fifo, "CHECK(S_ISFIFO(st.st_mode))"),
            Err(error) => panic!("PCHECK(fstat(kZygoteIdFd)): {error}"),
        }
        if let Err(error) = self.ipc.close_zygote_id_fd() {
            panic!("PCHECK(close(kZygoteIdFd)): {error}");
        }
    }

    /// `SetuidSandboxClient::ChrootMe`: asks the setuid helper to `chroot()`
    /// the process to an empty directory. Returns `true` when the helper
    /// replied that the `chroot()` succeeded.
    ///
    /// # Panics
    ///
    /// Panics when the file system is still accessible after a successful
    /// reply (`CHECK`).
    pub fn chroot_me(&mut self) -> bool {
        let ipc_fd = get_ipc_descriptor(self.env.as_ref());
        if ipc_fd < 0 {
            // LOG(ERROR): the sandbox IPC descriptor is not available.
            return false;
        }
        if !self.ipc.write_chroot_me(ipc_fd) {
            // PLOG(ERROR): failed to write to chroot pipe.
            return false;
        }
        // We need to reap the chroot helper process in any event.
        // If helper_pid is -1 we wait for any child.
        let helper_pid = get_helper_pid(self.env.as_ref());
        if !self.ipc.wait_for_helper(helper_pid) {
            // PLOG(ERROR): failed to wait for setuid helper to die.
            return false;
        }
        let reply = match self.ipc.read_reply(ipc_fd) {
            Some(reply) => reply,
            None => {
                // PLOG(ERROR): failed to read from chroot pipe.
                return false;
            }
        };
        if reply != MSG_CHROOT_SUCCESSFUL {
            // LOG(ERROR): error code reply from chroot helper.
            return false;
        }
        // We now consider ourselves "fully sandboxed" as far as the setuid
        // sandbox is concerned.
        assert!(
            is_file_system_access_denied(),
            "CHECK(IsFileSystemAccessDenied())"
        );
        self.sandboxed = true;
        true
    }

    /// `SetuidSandboxClient::IsSuidSandboxUpToDate`: whether the helper has
    /// the API version that this client knows.
    #[must_use]
    pub fn is_suid_sandbox_up_to_date(&self) -> bool {
        get_helper_api(self.env.as_ref()) == SUID_SANDBOX_API_NUMBER
    }

    /// `SetuidSandboxClient::IsSuidSandboxChild`: whether the process was
    /// launched through the setuid helper, which gives an IPC descriptor.
    #[must_use]
    pub fn is_suid_sandbox_child(&self) -> bool {
        get_ipc_descriptor(self.env.as_ref()) >= 0
    }

    /// `SetuidSandboxClient::IsInNewPIDNamespace`.
    #[must_use]
    pub fn is_in_new_pid_namespace(&self) -> bool {
        self.env.has_var(SANDBOX_PID_NS_ENVIRONMENT_VAR_NAME)
    }

    /// `SetuidSandboxClient::IsInNewNETNamespace`.
    #[must_use]
    pub fn is_in_new_net_namespace(&self) -> bool {
        self.env.has_var(SANDBOX_NET_NS_ENVIRONMENT_VAR_NAME)
    }

    /// `SetuidSandboxClient::IsSandboxed`: whether `chroot_me` succeeded.
    #[must_use]
    pub fn is_sandboxed(&self) -> bool {
        self.sandboxed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// A fake environment with the variables that the test sets.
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

        fn unset(&self, name: &str) {
            self.vars
                .lock()
                .expect("fake environment lock")
                .remove(name);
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

    /// A fake helper. Writes succeed when `write_ok` is set. The reply is
    /// `reply`, and the helper reaps as `wait_ok` says.
    struct FakeIpc {
        write_ok: bool,
        wait_ok: bool,
        reply: Option<u8>,
        writes: Arc<Mutex<Vec<i32>>>,
        waits: Arc<Mutex<Vec<i32>>>,
    }

    impl ChrootIpc for FakeIpc {
        fn write_chroot_me(&mut self, ipc_fd: i32) -> bool {
            self.writes.lock().expect("lock").push(ipc_fd);
            self.write_ok
        }

        fn wait_for_helper(&mut self, helper_pid: i32) -> bool {
            self.waits.lock().expect("lock").push(helper_pid);
            self.wait_ok
        }

        fn read_reply(&mut self, _ipc_fd: i32) -> Option<u8> {
            self.reply
        }

        fn zygote_id_fd_is_fifo(&mut self) -> io::Result<bool> {
            Ok(true)
        }

        fn close_zygote_id_fd(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn fake_ipc(write_ok: bool, wait_ok: bool, reply: Option<u8>) -> FakeIpc {
        FakeIpc {
            write_ok,
            wait_ok,
            reply,
            writes: Arc::new(Mutex::new(Vec::new())),
            waits: Arc::new(Mutex::new(Vec::new())),
        }
    }

    #[test]
    fn sandboxed_client_api() {
        let env = FakeEnvironment::default();
        // Set-up a fake environment as if we went through the setuid sandbox.
        env.set(
            SANDBOX_ENVIRONMENT_API_PROVIDES,
            &SUID_SANDBOX_API_NUMBER.to_string(),
        );
        env.set(SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, "1");
        env.set(SANDBOX_PID_NS_ENVIRONMENT_VAR_NAME, "1");
        env.unset(SANDBOX_NET_NS_ENVIRONMENT_VAR_NAME);
        let client = SetuidSandboxClient::create_with_environment(
            Box::new(env.clone()),
            Box::new(fake_ipc(true, true, None)),
        );
        // Check the API.
        assert!(client.is_suid_sandbox_up_to_date());
        assert!(client.is_suid_sandbox_child());
        assert!(client.is_in_new_pid_namespace());
        assert!(!client.is_in_new_net_namespace());
        // We didn't go through the actual sandboxing mechanism, as it is
        // very hard in a unit test.
        assert!(!client.is_sandboxed());
    }

    #[test]
    fn forged_api_version_is_not_up_to_date() {
        let env = FakeEnvironment::default();
        env.set(
            SANDBOX_ENVIRONMENT_API_PROVIDES,
            &(SUID_SANDBOX_API_NUMBER + 1).to_string(),
        );
        let client = SetuidSandboxClient::create_with_environment(
            Box::new(env),
            Box::new(fake_ipc(true, true, None)),
        );
        assert!(!client.is_suid_sandbox_up_to_date());
    }

    #[test]
    fn api_version_that_is_not_a_number_is_not_up_to_date() {
        let env = FakeEnvironment::default();
        env.set(SANDBOX_ENVIRONMENT_API_PROVIDES, "one");
        let client = SetuidSandboxClient::create_with_environment(
            Box::new(env),
            Box::new(fake_ipc(true, true, None)),
        );
        assert!(!client.is_suid_sandbox_up_to_date());
    }

    #[test]
    fn missing_api_version_is_version_zero() {
        let client = SetuidSandboxClient::create_with_environment(
            Box::new(FakeEnvironment::default()),
            Box::new(fake_ipc(true, true, None)),
        );
        assert!(!client.is_suid_sandbox_up_to_date());
        assert!(!client.is_suid_sandbox_child());
    }

    #[test]
    fn empty_descriptor_is_not_a_child() {
        let env = FakeEnvironment::default();
        env.set(SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, "");
        let client = SetuidSandboxClient::create_with_environment(
            Box::new(env),
            Box::new(fake_ipc(true, true, None)),
        );
        assert!(!client.is_suid_sandbox_child());
    }

    #[test]
    fn chroot_me_without_descriptor_writes_nothing() {
        let ipc = fake_ipc(true, true, Some(MSG_CHROOT_SUCCESSFUL));
        let writes = Arc::clone(&ipc.writes);
        let mut client = SetuidSandboxClient::create_with_environment(
            Box::new(FakeEnvironment::default()),
            Box::new(ipc),
        );
        assert!(!client.chroot_me());
        assert!(writes.lock().expect("lock").is_empty());
        assert!(!client.is_sandboxed());
    }

    #[test]
    fn chroot_me_stops_when_the_write_fails() {
        let env = FakeEnvironment::default();
        env.set(SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, "5");
        let ipc = fake_ipc(false, true, Some(MSG_CHROOT_SUCCESSFUL));
        let waits = Arc::clone(&ipc.waits);
        let mut client = SetuidSandboxClient::create_with_environment(Box::new(env), Box::new(ipc));
        assert!(!client.chroot_me());
        assert!(waits.lock().expect("lock").is_empty());
    }

    #[test]
    fn chroot_me_waits_for_the_helper_pid() {
        let env = FakeEnvironment::default();
        env.set(SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, "5");
        env.set(SANDBOX_HELPER_PID_ENVIRONMENT_VAR_NAME, "4242");
        let ipc = fake_ipc(true, false, Some(MSG_CHROOT_SUCCESSFUL));
        let waits = Arc::clone(&ipc.waits);
        let mut client = SetuidSandboxClient::create_with_environment(Box::new(env), Box::new(ipc));
        assert!(!client.chroot_me());
        assert_eq!(*waits.lock().expect("lock"), vec![4242]);
    }

    #[test]
    fn chroot_me_without_helper_pid_waits_for_any_child() {
        let env = FakeEnvironment::default();
        env.set(SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, "5");
        let ipc = fake_ipc(true, false, None);
        let waits = Arc::clone(&ipc.waits);
        let mut client = SetuidSandboxClient::create_with_environment(Box::new(env), Box::new(ipc));
        assert!(!client.chroot_me());
        assert_eq!(*waits.lock().expect("lock"), vec![-1]);
    }

    #[test]
    fn chroot_me_fails_when_the_reply_is_missing_or_wrong() {
        for reply in [None, Some(b'X')] {
            let env = FakeEnvironment::default();
            env.set(SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME, "5");
            let mut client = SetuidSandboxClient::create_with_environment(
                Box::new(env),
                Box::new(fake_ipc(true, true, reply)),
            );
            assert!(!client.chroot_me());
            assert!(!client.is_sandboxed());
        }
    }
}
