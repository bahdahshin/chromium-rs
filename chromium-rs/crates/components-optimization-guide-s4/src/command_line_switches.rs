// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/command_line_switches.h` and `.cc`.

use chromium_base::command_line::CommandLine;
use url_parse_s1::GURL;

/// `trusted_vault::kTrustedVaultServiceURLSwitch`.
pub const K_TRUSTED_VAULT_SERVICE_URL_SWITCH: &str = "trusted-vault-service-url";

/// The default service URL, used when the switch is absent or empty.
const DEFAULT_TRUSTED_VAULT_SERVICE_URL: &str = "https://securitydomain-pa.googleapis.com/v1/";

/// `ExtractTrustedVaultServiceURLFromCommandLine`. The C++ reads
/// `CommandLine::ForCurrentProcess()`, which is passed in here.
pub fn extract_trusted_vault_service_url_from_command_line(command_line: &CommandLine) -> GURL {
    // `GetSwitchValueASCII` gives an empty string for a value that is not ASCII.
    let raw = command_line.switch_value(K_TRUSTED_VAULT_SERVICE_URL_SWITCH);
    let string_url = if raw.is_ascii() { raw } else { "" };
    if string_url.is_empty() {
        return url_parse_s1::gurl(DEFAULT_TRUSTED_VAULT_SERVICE_URL);
    }
    url_parse_s1::gurl(string_url)
}
