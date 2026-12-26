// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command line switches of the policy code.
//!
//! Ports `components/policy/core/common/policy_switches.h` and `.cc`.

use chromium_base::command_line::CommandLine;

/// Whether this build allows the fake DM server (`BUILDFLAG(ALLOW_FAKE_DMSERVER)`).
/// The build flag is not part of this crate. The value is `false`, the setting
/// for official builds, so the fake DM server is never enabled.
pub const ALLOW_FAKE_DMSERVER: bool = false;

/// Names of the command line switches.
pub mod switches {
    /// URL at which to communicate with the device management backend to fetch
    /// configuration policies and perform other device tasks.
    pub const DEVICE_MANAGEMENT_URL: &str = "device-management-url";

    /// URL at which to upload real-time reports.
    pub const REALTIME_REPORTING_URL: &str = "realtime-reporting-url";

    /// URL at which to upload encrypted reports.
    pub const ENCRYPTED_REPORTING_URL: &str = "encrypted-reporting-url";

    /// Sets a policy value by the command line.
    pub const CHROME_POLICY: &str = "policy";

    /// URL at which to communicate with File Storage Server (go/crosman-file-storage-server)
    /// to upload log and support packet files.
    pub const FILE_STORAGE_SERVER_UPLOAD_URL: &str = "file-storage-server-upload-url";

    /// Replaces the original verification key with the one given on the command
    /// line. Can be used only for unit tests or browser tests.
    pub const POLICY_VERIFICATION_KEY: &str = "policy-verification-key";

    /// Disables the verification of policy signing keys. It just works on Chrome
    /// OS test images and crashes otherwise.
    pub const DISABLE_POLICY_KEY_VERIFICATION: &str = "disable-policy-key-verification";

    /// Base URL to contact the secure connect API.
    pub const SECURE_CONNECT_API_URL: &str = "secure-connect-api-url";

    /// Switch that selects the fake DM server.
    pub const USE_FAKE_DMSERVER: &str = "use-fake-dmserver";
}

/// Returns true if this build allows fake_dmserver, and --use-fake-dmserver is
/// on the command line.
pub fn is_fake_dmserver_enabled(command_line: &CommandLine) -> bool {
    ALLOW_FAKE_DMSERVER && command_line.has_switch(switches::USE_FAKE_DMSERVER)
}

/// Returns true if `is_fake_dmserver_enabled()`, and the switch requests
/// automatic enrollment (--use-fake-dmserver=always-enroll).
pub fn fake_dmserver_always_enrolls(command_line: &CommandLine) -> bool {
    is_fake_dmserver_enabled(command_line)
        && command_line.switch_value(switches::USE_FAKE_DMSERVER) == "always-enroll"
}
