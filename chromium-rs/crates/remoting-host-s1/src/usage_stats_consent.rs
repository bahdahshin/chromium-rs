// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Whether the host may send usage statistics and crash reports. Ports the
//! functions of `remoting/host/usage_stats_consent.h` as they are defined in
//! `remoting/host/usage_stats_consent_linux.cc`. The other systems define them
//! in their own files, which are not ported.

use std::fs;
use std::path::Path;

use chromium_base::value::{JsonOptions, Value};
use remoting_base_s1::branding::get_config_dir;
use remoting_base_s1::file_path_util_linux::get_multi_process_host_global_config_dir;
use remoting_base_s1::is_google_email::is_google_email;

use crate::host_config::{HOST_OWNER_CONFIG_PATH, USAGE_STATS_CONSENT_CONFIG_PATH};

/// `kDefaultUnprivilegedConfigFileName`, from `config_file_watcher.cc`. The
/// C++ file is not ported, so the value is written here.
pub const DEFAULT_UNPRIVILEGED_CONFIG_FILE_NAME: &str = "host_unprivileged.json";

/// `GetUsageStatsConsentFromFile`. Reads `allowed` from the file at `path`, and
/// sets `set_by_policy` to false, as the C++ does. Returns false if the file
/// cannot be read, is not a JSON dictionary, or has neither the consent key nor
/// a host owner.
///
/// The file is read with `JSON_PARSE_CHROMIUM_EXTENSIONS`, which is the default
/// of `JSONFileValueDeserializer`.
fn get_usage_stats_consent_from_file(
    path: &Path,
    allowed: &mut bool,
    set_by_policy: &mut bool,
) -> bool {
    *set_by_policy = false;
    *allowed = false;

    // The C++ logs the error code and message of each failure here. Logging is
    // not ported.
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return false;
    };
    let Some(value) = Value::from_json_with(&text, JsonOptions::CHROMIUM_EXTENSIONS) else {
        return false;
    };
    let Value::Dict(dict) = value else {
        return false;
    };

    // `FindBool`: only a boolean value counts.
    if let Some(Value::Bool(usage_stats_consent)) = dict.get(USAGE_STATS_CONSENT_CONFIG_PATH) {
        *allowed = *usage_stats_consent;
        return true;
    }

    // Only the per-user host config file has the host owner. Googlers opt in to
    // crash reporting when the setting is not in the config.
    if let Some(Value::String(host_owner)) = dict.get(HOST_OWNER_CONFIG_PATH) {
        *allowed = is_google_email(host_owner);
        return true;
    }
    false
}

/// `GetUsageStatsConsent`. Reads the consent from the multi-process host file if
/// it exists, and otherwise from `<host hash>.json` in the config directory.
/// `get_host_hash` is `GetHostHash()` from `remoting/base/fqdn.cc`, which is not
/// ported; it is called only when the config directory is used.
pub fn get_usage_stats_consent(
    get_host_hash: impl FnOnce() -> String,
    allowed: &mut bool,
    set_by_policy: &mut bool,
) -> bool {
    // The host may be single-process or multi-process, so the consent file is
    // checked first.
    let multi_process_consent_file =
        get_multi_process_host_global_config_dir().join(DEFAULT_UNPRIVILEGED_CONFIG_FILE_NAME);
    if multi_process_consent_file.exists() {
        return get_usage_stats_consent_from_file(
            &multi_process_consent_file,
            allowed,
            set_by_policy,
        );
    }

    let config_path = get_config_dir().join(format!("{}.json", get_host_hash()));
    // The C++ logs an error here. Logging is not ported.
    if !config_path.exists() {
        return false;
    }
    get_usage_stats_consent_from_file(&config_path, allowed, set_by_policy)
}

/// `IsUsageStatsAllowed`: true if the consent is read and it allows the usage
/// statistics.
pub fn is_usage_stats_allowed(get_host_hash: impl FnOnce() -> String) -> bool {
    let mut allowed = false;
    let mut set_by_policy = false;
    get_usage_stats_consent(get_host_hash, &mut allowed, &mut set_by_policy) && allowed
}

/// `SetUsageStatsConsent`. The Linux version is not implemented, so it does
/// nothing and returns false, as the C++ does after `NOTIMPLEMENTED()`.
pub fn set_usage_stats_consent(_allowed: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A file in a temporary directory that is removed when dropped.
    struct TempFile {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempFile {
        fn new(name: &str, contents: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "remoting_usage_stats_consent_test_{}_{}",
                std::process::id(),
                name
            ));
            fs::create_dir_all(&dir).expect("create temporary directory");
            let path = dir.join("consent.json");
            fs::write(&path, contents).expect("write test file");
            Self { dir, path }
        }

        /// `(allowed, set_by_policy)` if the file is read, or `None`.
        fn read(&self) -> Option<(bool, bool)> {
            let mut allowed = true;
            let mut set_by_policy = true;
            let ok =
                get_usage_stats_consent_from_file(&self.path, &mut allowed, &mut set_by_policy);
            ok.then_some((allowed, set_by_policy))
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn consent_key_is_read() {
        let file = TempFile::new("consent_true", r#"{"usage_stats_consent": true}"#);
        assert_eq!(file.read(), Some((true, false)));
        let file = TempFile::new("consent_false", r#"{"usage_stats_consent": false}"#);
        assert_eq!(file.read(), Some((false, false)));
    }

    #[test]
    fn consent_key_wins_over_host_owner() {
        let file = TempFile::new(
            "consent_and_owner",
            r#"{"usage_stats_consent": false, "host_owner": "someone@google.com"}"#,
        );
        assert_eq!(file.read(), Some((false, false)));
    }

    #[test]
    fn googler_host_owner_opts_in() {
        let file = TempFile::new("googler", r#"{"host_owner": "someone@google.com"}"#);
        assert_eq!(file.read(), Some((true, false)));
        let file = TempFile::new("not_googler", r#"{"host_owner": "someone@example.com"}"#);
        assert_eq!(file.read(), Some((false, false)));
    }

    #[test]
    fn non_boolean_consent_falls_back_to_host_owner() {
        let file = TempFile::new(
            "consent_string",
            r#"{"usage_stats_consent": "yes", "host_owner": "someone@google.com"}"#,
        );
        assert_eq!(file.read(), Some((true, false)));
    }

    #[test]
    fn missing_keys_and_bad_files_fail() {
        let file = TempFile::new("no_keys", r#"{"host_id": "abc"}"#);
        assert_eq!(file.read(), None);
        let file = TempFile::new("not_a_dict", r#"["usage_stats_consent"]"#);
        assert_eq!(file.read(), None);
        let file = TempFile::new("not_json", "usage_stats_consent: true");
        assert_eq!(file.read(), None);
        let file = TempFile::new("invalid_utf8", "");
        fs::write(&file.path, [b'{', 0xff, b'}']).expect("write test file");
        assert_eq!(file.read(), None);
    }

    #[test]
    fn json_comments_are_allowed() {
        let file = TempFile::new(
            "comments",
            "{\n  // The consent.\n  \"usage_stats_consent\": true\n}",
        );
        assert_eq!(file.read(), Some((true, false)));
    }

    #[test]
    fn set_usage_stats_consent_is_not_implemented() {
        assert!(!set_usage_stats_consent(true));
        assert!(!set_usage_stats_consent(false));
    }
}
