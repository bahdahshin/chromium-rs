// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/systemd_utils.h` and `.cc`.
//!
//! The `sd_*` functions of libsystemd are C functions that are not ported.
//! The check takes them as function pointers, as the C++ overload does. Each
//! returns `Err(errno)` where the C function returns a negative value. The
//! session names and service names are bytes, since they are C strings.

/// `SdPidGetSessionFunction`: `sd_pid_get_session(pid, &session)`. `Ok(None)`
/// is a success with a null session, and `Err(errno)` a negative return.
pub type SdPidGetSessionFunction = fn(pid: i32) -> Result<Option<Vec<u8>>, i32>;

/// `SdSessionIsRemoteFunction`: `sd_session_is_remote(session)`. A positive
/// `Ok` means the session is remote, and `Err(errno)` a negative return.
pub type SdSessionIsRemoteFunction = fn(session: &[u8]) -> Result<i32, i32>;

/// `SdSessionGetServiceFunction`: `sd_session_get_service(session, &service)`.
/// `Ok(None)` is a success with a null service, and `Err(errno)` a negative
/// return.
pub type SdSessionGetServiceFunction = fn(session: &[u8]) -> Result<Option<Vec<u8>>, i32>;

/// The PAM service name of sessions that Chrome Remote Desktop creates.
const CRD_PAM_SERVICE_NAME: &[u8] = b"chrome-remote-desktop";

/// `IsRunningInHeadlessSystemdSession(pid_get_session_func,
/// session_is_remote_func, session_get_service_func)`.
///
/// Returns true if the session of this process is remote, or was created by
/// Chrome Remote Desktop's PAM service. Any failure returns false. The C++
/// `LOG` and `HOST_LOG` lines are left out.
pub fn is_running_in_headless_systemd_session_with(
    pid_get_session_func: SdPidGetSessionFunction,
    session_is_remote_func: SdSessionIsRemoteFunction,
    session_get_service_func: SdSessionGetServiceFunction,
) -> bool {
    // A failure, or a null session, both end the check.
    let Ok(Some(session_id)) = pid_get_session_func(0) else {
        return false;
    };

    // Login sessions created by GDM's remote display API all have the
    // `Remote=yes` property.
    let Ok(ret) = session_is_remote_func(&session_id) else {
        return false;
    };
    if ret > 0 {
        return true;
    }

    // CRD is not capable of creating login sessions with `Remote=yes`, so
    // sessions created by CRD are identified by their PAM service instead.
    let Ok(Some(service)) = session_get_service_func(&session_id) else {
        return false;
    };
    service == CRD_PAM_SERVICE_NAME
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `-ENODATA` and `-ENOENT` as Linux defines them, without the sign.
    const ENODATA: i32 = 61;
    const ENOENT: i32 = 2;

    fn mock_get_session_success(_pid: i32) -> Result<Option<Vec<u8>>, i32> {
        Ok(Some(b"test-session".to_vec()))
    }

    fn mock_get_session_null_success(_pid: i32) -> Result<Option<Vec<u8>>, i32> {
        Ok(None)
    }

    fn mock_get_session_failure(_pid: i32) -> Result<Option<Vec<u8>>, i32> {
        Err(ENODATA)
    }

    fn mock_is_remote_true(_session: &[u8]) -> Result<i32, i32> {
        Ok(1)
    }

    fn mock_is_remote_false(_session: &[u8]) -> Result<i32, i32> {
        Ok(0)
    }

    fn mock_is_remote_error(_session: &[u8]) -> Result<i32, i32> {
        Err(ENOENT)
    }

    fn mock_get_service_crd(_session: &[u8]) -> Result<Option<Vec<u8>>, i32> {
        Ok(Some(b"chrome-remote-desktop".to_vec()))
    }

    fn mock_get_service_other(_session: &[u8]) -> Result<Option<Vec<u8>>, i32> {
        Ok(Some(b"gdm-password".to_vec()))
    }

    fn mock_get_service_null_success(_session: &[u8]) -> Result<Option<Vec<u8>>, i32> {
        Ok(None)
    }

    fn mock_get_service_failure(_session: &[u8]) -> Result<Option<Vec<u8>>, i32> {
        Err(ENODATA)
    }

    #[test]
    fn remote_session() {
        assert!(is_running_in_headless_systemd_session_with(
            mock_get_session_success,
            mock_is_remote_true,
            mock_get_service_other,
        ));
    }

    #[test]
    fn local_session() {
        assert!(!is_running_in_headless_systemd_session_with(
            mock_get_session_success,
            mock_is_remote_false,
            mock_get_service_other,
        ));
    }

    #[test]
    fn crd_pam_service_session() {
        assert!(is_running_in_headless_systemd_session_with(
            mock_get_session_success,
            mock_is_remote_false,
            mock_get_service_crd,
        ));
    }

    #[test]
    fn get_session_fails() {
        assert!(!is_running_in_headless_systemd_session_with(
            mock_get_session_failure,
            mock_is_remote_true,
            mock_get_service_crd,
        ));
    }

    #[test]
    fn get_session_returns_null() {
        assert!(!is_running_in_headless_systemd_session_with(
            mock_get_session_null_success,
            mock_is_remote_true,
            mock_get_service_crd,
        ));
    }

    #[test]
    fn is_remote_fails() {
        assert!(!is_running_in_headless_systemd_session_with(
            mock_get_session_success,
            mock_is_remote_error,
            mock_get_service_crd,
        ));
    }

    #[test]
    fn get_service_fails() {
        assert!(!is_running_in_headless_systemd_session_with(
            mock_get_session_success,
            mock_is_remote_false,
            mock_get_service_failure,
        ));
    }

    #[test]
    fn get_service_returns_null() {
        assert!(!is_running_in_headless_systemd_session_with(
            mock_get_session_success,
            mock_is_remote_false,
            mock_get_service_null_success,
        ));
    }
}
