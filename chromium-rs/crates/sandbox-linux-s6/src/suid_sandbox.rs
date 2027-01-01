// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/suid/common/sandbox.h`: the names, the protocol
//! bytes and the exit codes that the setuid sandbox client and host share.

/// `kSuidSandboxGetApiSwitch`: the command-line switch that asks the helper
/// for its API version.
pub const SUID_SANDBOX_GET_API_SWITCH: &str = "--get-api";

/// `kAdjustOOMScoreSwitch`: the command-line switch for the OOM score.
pub const ADJUST_OOM_SCORE_SWITCH: &str = "--adjust-oom-score";

/// `kSandboxDescriptorEnvironmentVarName`: the environment variable that
/// holds the descriptor of the IPC channel.
pub const SANDBOX_DESCRIPTOR_ENVIRONMENT_VAR_NAME: &str = "SBX_D";

/// `kSandboxHelperPidEnvironmentVarName`: the environment variable that holds
/// the process id of the helper.
pub const SANDBOX_HELPER_PID_ENVIRONMENT_VAR_NAME: &str = "SBX_HELPER_PID";

/// `kSUIDSandboxApiNumber`: the API version of the setuid helper.
pub const SUID_SANDBOX_API_NUMBER: i32 = 1;

/// `kSandboxEnvironmentApiRequest`: the environment variable that a client
/// sets to request an API.
pub const SANDBOX_ENVIRONMENT_API_REQUEST: &str = "SBX_CHROME_API_RQ";

/// `kSandboxEnvironmentApiProvides`: the environment variable in which the
/// helper gives its API version.
pub const SANDBOX_ENVIRONMENT_API_PROVIDES: &str = "SBX_CHROME_API_PRV";

/// `kZygoteIdFd`: the descriptor that an old setuid sandbox ABI requires to
/// be open.
pub const ZYGOTE_ID_FD: i32 = 7;

/// `kMsgChrootMe`: the byte that a client writes to ask for a `chroot()`.
pub const MSG_CHROOT_ME: u8 = b'C';

/// `kMsgChrootSuccessful`: the byte that the helper replies with when the
/// `chroot()` succeeded.
pub const MSG_CHROOT_SUCCESSFUL: u8 = b'O';

/// `kSandboxPIDNSEnvironmentVarName`: set when the helper created a new PID
/// namespace.
pub const SANDBOX_PID_NS_ENVIRONMENT_VAR_NAME: &str = "SBX_PID_NS";

/// `kSandboxNETNSEnvironmentVarName`: set when the helper created a new
/// network namespace.
pub const SANDBOX_NET_NS_ENVIRONMENT_VAR_NAME: &str = "SBX_NET_NS";

/// `SuidSandboxExitCode`: the exit codes of the setuid sandbox helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SuidSandboxExitCode {
    FatalError = 80,
    ApiVersionFailure = 81,
    NamespaceFailure = 82,
    ChrootHelperFailure = 83,
    DropRootFailure = 84,
    EnvironmentFailure = 85,
    ExecFailure = 86,
}

impl SuidSandboxExitCode {
    /// The value of the enum entry, as the C++ code gives it.
    #[must_use]
    pub const fn value(self) -> i32 {
        self as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_bytes_and_api_number() {
        assert_eq!(MSG_CHROOT_ME, b'C');
        assert_eq!(MSG_CHROOT_SUCCESSFUL, b'O');
        assert_eq!(SUID_SANDBOX_API_NUMBER, 1);
        assert_eq!(ZYGOTE_ID_FD, 7);
    }

    #[test]
    fn exit_codes_have_their_values() {
        assert_eq!(SuidSandboxExitCode::FatalError.value(), 80);
        assert_eq!(SuidSandboxExitCode::ApiVersionFailure.value(), 81);
        assert_eq!(SuidSandboxExitCode::NamespaceFailure.value(), 82);
        assert_eq!(SuidSandboxExitCode::ChrootHelperFailure.value(), 83);
        assert_eq!(SuidSandboxExitCode::DropRootFailure.value(), 84);
        assert_eq!(SuidSandboxExitCode::EnvironmentFailure.value(), 85);
        assert_eq!(SuidSandboxExitCode::ExecFailure.value(), 86);
    }
}
