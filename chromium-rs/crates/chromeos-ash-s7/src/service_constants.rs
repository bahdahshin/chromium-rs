// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/recovery/service_constants.h`
//! and `service_constants.cc`: the URLs, keys, ledger details and OAuth scope of
//! the cryptohome recovery service.
//!
//! ## Differences from the C++
//! - The C++ functions read `base::CommandLine::ForCurrentProcess()`. These
//!   functions take the `CommandLine` they read as their first argument.
//! - `GetRecoveryHsmPublicKey` returns the decoded DER bytes as `Vec<u8>`,
//!   not a `std::string`, since the key is binary.
//! - `GetRecoveryServiceEpochURL` and the other URL functions resolve against
//!   the base URL with `url_parse_s1::Url`, the real URL parser.

use ash_constants_s1::ash_switches;
use chromium_base::command_line::CommandLine;
use chromium_base::strings::hex_decode;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

const TESTING_RECOVERY_SERVICE_URL: &str =
    "https://autopush-chromeoslogin-pa.sandbox.googleapis.com";

const RECOVERY_SERVICE_URL: &str = "https://chromeoslogin-pa.googleapis.com";
const TESTING_HSM_PUBLIC_KEY: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004240237734dac9e9736533633dc0de71f926d919927e9190aa409a89ffc8fa8b6072516ddc88785ae78de0411357d270b1793859f1d8725911005b4384edcda7f";
const HSM_PUBLIC_KEY: &str = "3059301306072a8648ce3d020106082a8648ce3d030107034200047454d0385c169612e5e5f4fdd6239246b60151a04cadfcb637615644ed81584d7f940bbe92bd47f5186574e66403cf53f5d5fba5b3d17a1bae7883bcc403e7f4";
const DEV_LEDGER_NAME: &str = "recoverylog.chromebook.com";
const LEDGER_NAME: &str = "recoverylog.chromebook.com";
const DEV_LEDGER_PUBLIC_KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEUL2cKW4wHEdyWDjjJktxkijFOKJZ8rflR-Sfb-ToowJtLyNOBh6wj0anP4kP4llXK4HMZoJDKy9texKJl2UOog==";
const LEDGER_PUBLIC_KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEW_0IGDyIKy_lA10CIjNV4dy3G1jVLIhabzRLJJDSD9nesZLv6Pqe0MVRGjncQkCjh4lOwOsOwMbdRaux8R912w==";
const EPOCH_SUFFIX: &str = "v1/epoch/1";
const MEDIATE_SUFFIX: &str = "v1/cryptorecovery";
const REAUTH_TOKEN_SUFFIX: &str = "v1/rart";
const RECOVERY_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/chromeoscryptorecovery";
const DEV_LEDGER_PUBLIC_KEY_HASH: u32 = 0x960a3b30;
const LEDGER_PUBLIC_KEY_HASH: u32 = 0x5a30b187;

/// `IsUsingTestEnvironment()`.
fn is_using_test_environment(command_line: &CommandLine) -> bool {
    command_line.has_switch(ash_switches::CRYPTOHOME_RECOVERY_USE_TEST_ENVIRONMENT)
}

/// `GetRecoveryServiceBaseURL()`.
fn get_recovery_service_base_url(command_line: &CommandLine) -> GURL {
    if command_line.has_switch(ash_switches::CRYPTOHOME_RECOVERY_SERVICE_BASE_URL) {
        return url_parse_s1::gurl(
            command_line.switch_value(ash_switches::CRYPTOHOME_RECOVERY_SERVICE_BASE_URL),
        );
    }
    if is_using_test_environment(command_line) {
        return url_parse_s1::gurl(TESTING_RECOVERY_SERVICE_URL);
    }
    url_parse_s1::gurl(RECOVERY_SERVICE_URL)
}

/// `GetRecoveryHsmPublicKey()`: the decoded key bytes.
///
/// # Panics
///
/// Panics if the built-in hex key is malformed (C++ `CHECK(result)`). The
/// keys are constants, so this does not depend on input.
pub fn get_recovery_hsm_public_key(command_line: &CommandLine) -> Vec<u8> {
    let hex = if is_using_test_environment(command_line) {
        TESTING_HSM_PUBLIC_KEY
    } else {
        HSM_PUBLIC_KEY
    };
    let decoded = hex_decode(hex);
    assert!(decoded.is_some(), "recovery HSM public key is not hex");
    decoded.unwrap_or_default()
}

/// `GetRecoveryLedgerName()`.
pub fn get_recovery_ledger_name(command_line: &CommandLine) -> String {
    if is_using_test_environment(command_line) {
        return DEV_LEDGER_NAME.to_string();
    }
    LEDGER_NAME.to_string()
}

/// `GetRecoveryLedgerPublicKey()`.
pub fn get_recovery_ledger_public_key(command_line: &CommandLine) -> String {
    if is_using_test_environment(command_line) {
        return DEV_LEDGER_PUBLIC_KEY.to_string();
    }
    LEDGER_PUBLIC_KEY.to_string()
}

/// `GetRecoveryLedgerPublicKeyHash()`.
pub fn get_recovery_ledger_public_key_hash(command_line: &CommandLine) -> u32 {
    if is_using_test_environment(command_line) {
        return DEV_LEDGER_PUBLIC_KEY_HASH;
    }
    LEDGER_PUBLIC_KEY_HASH
}

/// `GetRecoveryServiceEpochURL()`.
pub fn get_recovery_service_epoch_url(command_line: &CommandLine) -> GURL {
    get_recovery_service_base_url(command_line).resolve(&Url::default(), EPOCH_SUFFIX.as_bytes())
}

/// `GetRecoveryServiceMediateURL()`.
pub fn get_recovery_service_mediate_url(command_line: &CommandLine) -> GURL {
    get_recovery_service_base_url(command_line).resolve(&Url::default(), MEDIATE_SUFFIX.as_bytes())
}

/// `GetRecoveryServiceReauthTokenURL()`.
pub fn get_recovery_service_reauth_token_url(command_line: &CommandLine) -> GURL {
    get_recovery_service_base_url(command_line)
        .resolve(&Url::default(), REAUTH_TOKEN_SUFFIX.as_bytes())
}

/// `GetRecoveryOAuth2Scope()`.
pub fn get_recovery_oauth2_scope() -> Vec<String> {
    vec![RECOVERY_OAUTH2_SCOPE.to_string()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(args: &[&str]) -> CommandLine {
        let mut argv = vec!["chrome"];
        argv.extend_from_slice(args);
        CommandLine::from_argv(argv)
    }

    #[test]
    fn production_environment_by_default() {
        let line = cmd(&[]);
        assert!(!is_using_test_environment(&line));
        assert_eq!(
            get_recovery_ledger_name(&line),
            "recoverylog.chromebook.com"
        );
        assert_eq!(get_recovery_ledger_public_key_hash(&line), 0x5a30_b187);
        assert_eq!(
            get_recovery_service_epoch_url(&line).spec(),
            "https://chromeoslogin-pa.googleapis.com/v1/epoch/1".as_bytes()
        );
        assert_eq!(
            get_recovery_service_mediate_url(&line).spec(),
            "https://chromeoslogin-pa.googleapis.com/v1/cryptorecovery".as_bytes()
        );
        assert_eq!(
            get_recovery_service_reauth_token_url(&line).spec(),
            "https://chromeoslogin-pa.googleapis.com/v1/rart".as_bytes()
        );
    }

    #[test]
    fn test_environment_uses_sandbox_and_dev_ledger() {
        let line = cmd(&["--cryptohome-recovery-use-test-env"]);
        assert!(is_using_test_environment(&line));
        assert_eq!(get_recovery_ledger_public_key_hash(&line), 0x960a_3b30);
        assert_eq!(
            get_recovery_service_epoch_url(&line).spec(),
            "https://autopush-chromeoslogin-pa.sandbox.googleapis.com/v1/epoch/1".as_bytes()
        );
    }

    #[test]
    fn base_url_switch_overrides_environment() {
        let line = cmd(&[
            "--cryptohome-recovery-use-test-env",
            "--cryptohome-recovery-service-base-url=https://example.com/base/",
        ]);
        assert_eq!(
            get_recovery_service_mediate_url(&line).spec(),
            "https://example.com/base/v1/cryptorecovery".as_bytes()
        );
    }

    #[test]
    fn hsm_public_key_is_der_sequence() {
        let key = get_recovery_hsm_public_key(&cmd(&[]));
        assert_eq!(key.len(), 91);
        assert_eq!(key.first(), Some(&0x30));
        assert_eq!(key.get(1), Some(&0x59));
    }

    #[test]
    fn oauth2_scope() {
        assert_eq!(
            get_recovery_oauth2_scope(),
            vec!["https://www.googleapis.com/auth/chromeoscryptorecovery".to_string()]
        );
    }
}
