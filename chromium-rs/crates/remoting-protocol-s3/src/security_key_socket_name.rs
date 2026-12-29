// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/security_key_socket_name.h` and
//! `remoting/base/security_key_socket_name.cc`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

thread_local! {
    /// `GetSocketNameOverride()`. The C++ override is process-wide. Here it is per
    /// thread, so that tests on several threads do not share it.
    static SOCKET_NAME_OVERRIDE: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}

/// Returns the default security key socket name.
///
/// On Linux this is `crd_ssh_auth_sock` in `XDG_RUNTIME_DIR`, when that variable
/// is set. Otherwise the path is empty. The C++ code logs a warning in that case,
/// and on other systems it calls `NOTIMPLEMENTED()`. The port does neither.
/// `env_xdg_runtime_dir` is the value of `XDG_RUNTIME_DIR`, which the caller
/// reads, so that the function does not depend on the process environment.
pub fn get_default_security_key_socket_name_with_env(
    env_xdg_runtime_dir: Option<&Path>,
) -> PathBuf {
    let overridden = SOCKET_NAME_OVERRIDE.with(|p| p.borrow().clone());
    if !overridden.as_os_str().is_empty() {
        return overridden;
    }
    // LINT.IfChange(ssh_auth_sock_name)
    match env_xdg_runtime_dir {
        Some(dir) => dir.join("crd_ssh_auth_sock"),
        None => PathBuf::new(),
    }
}

/// `GetDefaultSecurityKeySocketName()`, reading `XDG_RUNTIME_DIR` from the
/// environment.
pub fn get_default_security_key_socket_name() -> PathBuf {
    let xdg = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    get_default_security_key_socket_name_with_env(xdg.as_deref())
}

/// Sets an override for the default security key socket name, for testing. An
/// empty path removes the override.
pub fn set_default_security_key_socket_name_for_test(path: &Path) {
    SOCKET_NAME_OVERRIDE.with(|p| *p.borrow_mut() = path.to_path_buf());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_name_comes_from_xdg_runtime_dir() {
        set_default_security_key_socket_name_for_test(Path::new(""));
        assert_eq!(
            get_default_security_key_socket_name_with_env(Some(Path::new("/run/user/1000"))),
            PathBuf::from("/run/user/1000/crd_ssh_auth_sock")
        );
    }

    #[test]
    fn default_name_is_empty_without_xdg_runtime_dir() {
        set_default_security_key_socket_name_for_test(Path::new(""));
        assert_eq!(
            get_default_security_key_socket_name_with_env(None),
            PathBuf::new()
        );
    }

    #[test]
    fn override_wins_over_environment() {
        set_default_security_key_socket_name_for_test(Path::new("/tmp/test_socket"));
        assert_eq!(
            get_default_security_key_socket_name_with_env(Some(Path::new("/run/user/1000"))),
            PathBuf::from("/tmp/test_socket")
        );
        set_default_security_key_socket_name_for_test(Path::new(""));
    }
}
