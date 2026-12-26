// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reads and writes the host configuration. Ports `remoting/host/host_config.{h,cc}`.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::value::{Dict, JsonOptions, Value};
use remoting_base_s1::is_google_email::is_google_email;

pub const HOST_OWNER_CONFIG_PATH: &str = "host_owner";
pub const SERVICE_ACCOUNT_CONFIG_PATH: &str = "service_account";
pub const OAUTH_REFRESH_TOKEN_CONFIG_PATH: &str = "oauth_refresh_token";
pub const HOST_ID_CONFIG_PATH: &str = "host_id";
pub const HOST_NAME_CONFIG_PATH: &str = "host_name";
pub const HOST_SECRET_HASH_CONFIG_PATH: &str = "host_secret_hash";
pub const PRIVATE_KEY_CONFIG_PATH: &str = "private_key";
pub const USAGE_STATS_CONSENT_CONFIG_PATH: &str = "usage_stats_consent";
pub const REQUIRE_SESSION_AUTHORIZATION_PATH: &str = "require_session_authz";
pub const HOST_TYPE_HINT_PATH: &str = "host_type_hint";
pub const CORP_HOST_TYPE_HINT: &str = "corp";
pub const CLOUD_HOST_TYPE_HINT: &str = "cloud";
pub const ME2ME_HOST_TYPE_HINT: &str = "me2me";
pub const DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH: &str = "host_owner_email";
pub const DEPRECATED_XMPP_LOGIN_CONFIG_PATH: &str = "xmpp_login";

/// `HostConfigFromJson`. Trailing commas are allowed. The result is `None` if
/// the text is not a JSON dictionary.
///
/// A `service_account` that is missing is taken from `xmpp_login`, and
/// `host_owner_email` replaces `host_owner`. A value that is not a string is
/// dropped, and the key stays unset. The C++ `GetStr()` needs a string.
pub fn host_config_from_json(serialized: &str) -> Option<Dict> {
    let options = JsonOptions {
        trailing_commas: true,
        ..JsonOptions::default()
    };
    let Some(Value::Dict(mut config)) = Value::from_json_with(serialized, options) else {
        return None;
    };

    // The service_account field was added in M120. Older configs only have
    // xmpp_login. Without either, the config is kept as it is.
    if find_str(&config, SERVICE_ACCOUNT_CONFIG_PATH).is_none() {
        if let Some(Value::String(xmpp_login)) = config.remove(DEPRECATED_XMPP_LOGIN_CONFIG_PATH) {
            config.insert(
                SERVICE_ACCOUNT_CONFIG_PATH.to_string(),
                Value::String(xmpp_login),
            );
        }
    }

    // Legacy configs may have both host_owner and host_owner_email, from the
    // Google Talk integration. host_owner_email is then the owner, not the JID.
    if let Some(Value::String(host_owner_email)) =
        config.remove(DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH)
    {
        config.insert(
            HOST_OWNER_CONFIG_PATH.to_string(),
            Value::String(host_owner_email),
        );
    }

    Some(config)
}

/// `HostConfigToJson`: compact JSON with sorted keys. The C++ gives an empty
/// string if `WriteJson` fails, which happens for a non-finite number. The
/// same happens here.
pub fn host_config_to_json(host_config: &Dict) -> String {
    let value = Value::Dict(host_config.clone());
    if contains_non_finite(&value) {
        return String::new();
    }
    value.to_json()
}

/// `HostConfigFromJsonFile`. `None` if the file cannot be read or parsed. Bytes
/// that are not UTF-8 cannot be JSON, so they fail the same way.
pub fn host_config_from_json_file(config_file: &Path) -> Option<Dict> {
    let bytes = fs::read(config_file).ok()?;
    let serialized = String::from_utf8(bytes).ok()?;
    host_config_from_json(&serialized)
}

/// `HostConfigToJsonFile`. The C++ uses `ImportantFileWriter`. This writes a
/// temporary file next to the target, syncs it, and renames it over the target.
/// Returns false on any error.
pub fn host_config_to_json_file(host_config: &Dict, config_file: &Path) -> bool {
    let serialized = host_config_to_json(host_config);
    write_file_atomically(config_file, serialized.as_bytes())
}

/// `IsCorpHostConfig`.
pub fn is_corp_host_config(host_config: &Dict) -> bool {
    let host_owner = find_str(host_config, HOST_OWNER_CONFIG_PATH);
    // The e-mail check stays until all Corp hosts have a hint set.
    let has_google_email = host_owner.is_some_and(is_google_email);

    let host_type_hint = find_str(host_config, HOST_TYPE_HINT_PATH);
    let is_cloud_host = host_type_hint == Some(CLOUD_HOST_TYPE_HINT);

    // The !is_cloud_host override lets Googlers test with Cloud hosts.
    host_type_hint == Some(CORP_HOST_TYPE_HINT) || (has_google_email && !is_cloud_host)
}

/// `FindStr`: the string at `key`, or `None` if it is missing or not a string.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// True if a double in `value` is not finite.
fn contains_non_finite(value: &Value) -> bool {
    match value {
        Value::Double(number) => !number.is_finite(),
        Value::List(list) => list.iter().any(contains_non_finite),
        Value::Dict(dict) => dict.values().any(contains_non_finite),
        Value::Null | Value::Bool(_) | Value::Int(_) | Value::String(_) => false,
    }
}

/// Makes a new file next to `path` that only its owner can read or write, as
/// `mkstemp` does: the configuration holds the private key of the host. A name
/// that exists is never opened.
fn create_temporary_file(path: &Path) -> std::io::Result<(PathBuf, File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let mut name = path.as_os_str().to_owned();
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        name.push(format!(".{}.{number}.tmp", std::process::id()));
        let name = PathBuf::from(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&name) {
            Ok(file) => return Ok((name, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// Writes `data` to `path` through a temporary file, and reports success.
fn write_file_atomically(path: &Path, data: &[u8]) -> bool {
    let Ok((temporary, mut file)) = create_temporary_file(path) else {
        return false;
    };
    let written = file.write_all(data).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        // Best effort: the temporary file may not exist.
        let _ = fs::remove_file(&temporary);
    }
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const HOST_OWNER_JID: &str = "obfuscated_value@id.talk.google.com";
    const HOST_OWNER_EMAIL: &str = "host_owner@gmail.com";
    const SERVICE_ACCOUNT_EMAIL: &str =
        "aaaaaaaabbbbccccddddeeeeeeeeeeee@chromoting.gserviceaccount.com";
    const HOST_ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    const HOST_NAME: &str = "TEST_MACHINE_NAME";
    const REFRESH_TOKEN: &str = "TEST_REFRESH_TOKEN";
    const PRIVATE_KEY: &str = "TEST_PRIVATE_KEY";
    const NEW_REFRESH_TOKEN: &str = "NEW_REFRESH_TOKEN";

    fn dict(pairs: &[(&str, &str)]) -> Dict {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), Value::String(value.to_string())))
            .collect()
    }

    fn base_config() -> Dict {
        dict(&[
            (OAUTH_REFRESH_TOKEN_CONFIG_PATH, REFRESH_TOKEN),
            (HOST_ID_CONFIG_PATH, HOST_ID),
            (HOST_NAME_CONFIG_PATH, HOST_NAME),
            (PRIVATE_KEY_CONFIG_PATH, PRIVATE_KEY),
        ])
    }

    fn test_config() -> Dict {
        let mut config = base_config();
        config.insert(
            HOST_OWNER_CONFIG_PATH.to_string(),
            Value::String(HOST_OWNER_EMAIL.to_string()),
        );
        config.insert(
            SERVICE_ACCOUNT_CONFIG_PATH.to_string(),
            Value::String(SERVICE_ACCOUNT_EMAIL.to_string()),
        );
        config
    }

    fn legacy_test_config() -> Dict {
        let mut config = base_config();
        config.insert(
            HOST_OWNER_CONFIG_PATH.to_string(),
            Value::String(HOST_OWNER_JID.to_string()),
        );
        config.insert(
            DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH.to_string(),
            Value::String(HOST_OWNER_EMAIL.to_string()),
        );
        config.insert(
            DEPRECATED_XMPP_LOGIN_CONFIG_PATH.to_string(),
            Value::String(SERVICE_ACCOUNT_EMAIL.to_string()),
        );
        config
    }

    /// A temporary directory that is removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "remoting_host_config_test_{}_{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::SeqCst)
            ));
            fs::create_dir_all(&path).expect("create temporary directory");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_test_file(filename: &Path, file_contents: &Dict) {
        fs::write(filename, host_config_to_json(file_contents)).expect("write test file");
    }

    fn check_values(target: &Dict) {
        assert_eq!(
            find_str(target, HOST_OWNER_CONFIG_PATH),
            Some(HOST_OWNER_EMAIL)
        );
        assert_eq!(
            find_str(target, SERVICE_ACCOUNT_CONFIG_PATH),
            Some(SERVICE_ACCOUNT_EMAIL)
        );
        assert_eq!(
            find_str(target, OAUTH_REFRESH_TOKEN_CONFIG_PATH),
            Some(REFRESH_TOKEN)
        );
        assert_eq!(find_str(target, HOST_ID_CONFIG_PATH), Some(HOST_ID));
        assert_eq!(find_str(target, HOST_NAME_CONFIG_PATH), Some(HOST_NAME));
        assert_eq!(find_str(target, PRIVATE_KEY_CONFIG_PATH), Some(PRIVATE_KEY));
        // Deprecated values are not present.
        assert_eq!(find_str(target, DEPRECATED_XMPP_LOGIN_CONFIG_PATH), None);
        assert_eq!(
            find_str(target, DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH),
            None
        );
        // Values that do not exist are not present.
        assert_eq!(find_str(target, "non_existent_value"), None);
    }

    #[test]
    fn invalid_file() {
        let test_dir = TempDir::new();
        let non_existent_file = test_dir.0.join("non_existent.json");
        assert!(host_config_from_json_file(&non_existent_file).is_none());
    }

    #[test]
    fn read_config_from_file() {
        for config in [test_config(), legacy_test_config()] {
            let test_dir = TempDir::new();
            let test_file_path = test_dir.0.join("read.json");
            write_test_file(&test_file_path, &config);

            let target = host_config_from_json_file(&test_file_path);
            let target = target.expect("config is read");
            check_values(&target);
        }
    }

    #[test]
    fn write_config_to_file() {
        for config in [test_config(), legacy_test_config()] {
            let test_dir = TempDir::new();
            let test_file_path = test_dir.0.join("write.json");
            write_test_file(&test_file_path, &config);

            let mut target = host_config_from_json_file(&test_file_path).expect("config is read");
            target.insert(
                OAUTH_REFRESH_TOKEN_CONFIG_PATH.to_string(),
                Value::String(NEW_REFRESH_TOKEN.to_string()),
            );
            assert!(host_config_to_json_file(&target, &test_file_path));

            // Read the file again, and check that the value was written.
            let reader = host_config_from_json_file(&test_file_path);
            assert!(reader.is_some());
            assert_eq!(
                find_str(&target, OAUTH_REFRESH_TOKEN_CONFIG_PATH),
                Some(NEW_REFRESH_TOKEN)
            );
            assert_eq!(
                find_str(&target, HOST_OWNER_CONFIG_PATH),
                Some(HOST_OWNER_EMAIL)
            );
            assert_eq!(
                find_str(&target, SERVICE_ACCOUNT_CONFIG_PATH),
                Some(SERVICE_ACCOUNT_EMAIL)
            );
            assert_eq!(find_str(&target, HOST_ID_CONFIG_PATH), Some(HOST_ID));
            assert_eq!(find_str(&target, HOST_NAME_CONFIG_PATH), Some(HOST_NAME));
            assert_eq!(
                find_str(&target, PRIVATE_KEY_CONFIG_PATH),
                Some(PRIVATE_KEY)
            );
            assert_eq!(find_str(&target, DEPRECATED_XMPP_LOGIN_CONFIG_PATH), None);
            assert_eq!(
                find_str(&target, DEPRECATED_HOST_OWNER_EMAIL_CONFIG_PATH),
                None
            );
            assert_eq!(find_str(&target, "non_existent_value"), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn written_file_is_private_and_leaves_no_temporary_file() {
        use std::os::unix::fs::PermissionsExt;
        let test_dir = TempDir::new();
        let test_file_path = test_dir.0.join("private.json");
        // A file with the old name of the temporary file is left alone.
        let other = test_dir.0.join("private.json.tmp");
        fs::write(&other, "other").expect("write test file");
        assert!(host_config_to_json_file(&test_config(), &test_file_path));
        let mode = fs::metadata(&test_file_path)
            .expect("the file exists")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_to_string(&other).expect("read"), "other");
        assert_eq!(fs::read_dir(&test_dir.0).expect("list").count(), 2);
    }

    #[test]
    fn corp_host_config() {
        let mut config = base_config();
        assert!(!is_corp_host_config(&config));
        config.insert(
            HOST_OWNER_CONFIG_PATH.to_string(),
            Value::String("someone@example.com".to_string()),
        );
        assert!(!is_corp_host_config(&config));
        config.insert(
            HOST_OWNER_CONFIG_PATH.to_string(),
            Value::String("someone@google.com".to_string()),
        );
        assert!(is_corp_host_config(&config));
        config.insert(
            HOST_TYPE_HINT_PATH.to_string(),
            Value::String(CLOUD_HOST_TYPE_HINT.to_string()),
        );
        assert!(!is_corp_host_config(&config));
        config.insert(
            HOST_TYPE_HINT_PATH.to_string(),
            Value::String(CORP_HOST_TYPE_HINT.to_string()),
        );
        assert!(is_corp_host_config(&config));
    }
}
