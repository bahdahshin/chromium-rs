// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/session_routing_config.{h,cc}`.
//!
//! The C++ `geteuid()` is not in `std`, so `write_to_file()` takes the
//! effective user ID as `owner_uid`. The C++ `ImportantFileWriter` writes the
//! file atomically, through a temporary file with mode 0600 in the same
//! directory. That is done here with `std` and a unique temporary name.
//!
//! The file is written compact, not pretty-printed. The C++ comment says users
//! may edit the file by hand, but both forms are read by the same parser.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use chromium_base::value::{Dict, Value};
use gpu_command_buffer_s6::secure_file_reader::{check_secure_directory, read_secure_file};
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::file_path_util_linux::get_multi_process_host_global_config_dir;
use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_signaling_4::signaling_id_util::split_signaling_id_resource;

/// The largest config file that is read (`kMaxConfigFileSizeBytes`).
const MAX_CONFIG_FILE_SIZE_BYTES: usize = 64 * 1024;

/// `kSessionUserKey`.
const SESSION_USER_KEY: &str = "sessionUser";

/// `kCreateRemoteUserSessionsKey`.
const CREATE_REMOTE_USER_SESSIONS_KEY: &str = "createRemoteUserSessions";

/// The routing mode of a config.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoutingMode {
    /// Rejects all incoming connections, for example when the config is `{}`
    /// on a non-corp host.
    #[default]
    RejectAll,
    /// Routes all connections to `session_user()`.
    SessionUser,
    /// Routes connections to the local user that matches the client's corporate
    /// username. Used on corp hosts when `sessionUser` is not set.
    MatchCorpClientUsername,
}

/// Loads and evaluates the `session_routing.json` configuration file, which
/// routes incoming connections to local Linux user sessions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionRoutingConfig {
    mode: RoutingMode,
    session_user: String,
    create_remote_user_sessions: bool,
    is_corp_host: bool,
}

impl SessionRoutingConfig {
    /// Returns the default path, `/etc/chrome-remote-desktop/session_routing.json`.
    pub fn get_default_config_file_path() -> PathBuf {
        get_multi_process_host_global_config_dir().join("session_routing.json")
    }

    /// Synchronously loads and validates the config file at `path`.
    ///
    /// - Returns `Ok(None)` if the file or its parent directory does not exist.
    /// - Returns `Ok(Some(config))` if the file is secure and valid.
    /// - Returns an error if the file or its parent directory fails the
    ///   ownership, permission and symlink checks of `read_secure_file()`, or if
    ///   the file is malformed JSON or breaks the schema.
    ///
    /// `is_corp_host` selects the routing mode when `sessionUser` is not set.
    pub fn load_and_validate(
        path: &Path,
        is_corp_host: bool,
        expected_owner_uid: u32,
    ) -> Result<Option<SessionRoutingConfig>, Loggable> {
        let content = read_secure_file(path, expected_owner_uid, MAX_CONFIG_FILE_SIZE_BYTES)
            .map_err(|e| {
                e.unexpected_with_context(
                    from_here!(),
                    "While reading session routing config".to_string(),
                )
            })?;
        let Some(content) = content else {
            return Ok(None);
        };

        let json = std::str::from_utf8(&content)
            .ok()
            .and_then(Value::from_json);
        let Some(json) = json else {
            return Err(Loggable::new(
                from_here!(),
                format!(
                    "Failed to parse session routing config JSON '{}'",
                    path.display()
                ),
            ));
        };
        let Value::Dict(dict) = json else {
            return Err(Loggable::new(
                from_here!(),
                format!(
                    "Session routing config '{}' root JSON value is not a dictionary.",
                    path.display()
                ),
            ));
        };

        let mut session_user = String::new();
        if let Some(session_user_value) = dict.get(SESSION_USER_KEY) {
            let Value::String(name) = session_user_value else {
                return Err(Loggable::new(
                    from_here!(),
                    format!(
                        "Field 'sessionUser' in '{}' must be a string.",
                        path.display()
                    ),
                ));
            };
            session_user = name.clone();
            if session_user.is_empty() || !Self::is_valid_username(&session_user) {
                return Err(Loggable::new(
                    from_here!(),
                    format!(
                        "Field 'sessionUser' in '{}' is not a valid username: '{}'",
                        path.display(),
                        session_user
                    ),
                ));
            }
        }

        let mut create_remote = false;
        if let Some(create_remote_value) = dict.get(CREATE_REMOTE_USER_SESSIONS_KEY) {
            let Value::Bool(flag) = create_remote_value else {
                return Err(Loggable::new(
                    from_here!(),
                    format!(
                        "Field 'createRemoteUserSessions' in '{}' must be a boolean.",
                        path.display()
                    ),
                ));
            };
            create_remote = *flag;
        }

        // The C++ logs a warning for each unknown key. That is not ported.

        Ok(Some(SessionRoutingConfig::new(
            session_user,
            create_remote,
            is_corp_host,
        )))
    }

    /// Returns whether `username` is accepted as a local Linux username. Only
    /// ASCII letters, digits, `_`, `.` and `-` are allowed, and the name must not
    /// start with `-`. Names are at most 256 bytes long.
    pub fn is_valid_username(username: &str) -> bool {
        let bytes = username.as_bytes();
        if bytes.is_empty() || bytes.len() > 256 {
            return false;
        }
        if bytes.first() == Some(&b'-') {
            return false;
        }
        bytes.iter().all(|&c| {
            c.is_ascii_lowercase()
                || c.is_ascii_uppercase()
                || c.is_ascii_digit()
                || c == b'_'
                || c == b'.'
                || c == b'-'
        })
    }

    /// Creates a config. The mode is derived from `session_user` and
    /// `is_corp_host`.
    pub fn new(
        session_user: String,
        create_remote_user_sessions: bool,
        is_corp_host: bool,
    ) -> Self {
        let mode = if !session_user.is_empty() {
            RoutingMode::SessionUser
        } else if is_corp_host {
            RoutingMode::MatchCorpClientUsername
        } else {
            RoutingMode::RejectAll
        };
        Self {
            mode,
            session_user,
            create_remote_user_sessions,
            is_corp_host,
        }
    }

    /// Atomically writes this config to `path` with mode 0644, owned by the
    /// effective user, whose ID is `owner_uid`.
    ///
    /// `session_user` must be empty or a valid username, and the parent
    /// directory of `path` must already exist, be owned by `owner_uid`, and not
    /// be writable by group or others. An empty `session_user` omits the
    /// `sessionUser` field, and `createRemoteUserSessions` is written only if it
    /// is true.
    pub fn write_to_file(&self, path: &Path, owner_uid: u32) -> Result<(), Loggable> {
        // Never write a file that `load_and_validate` would reject.
        if !self.session_user.is_empty() && !Self::is_valid_username(&self.session_user) {
            return Err(Loggable::new(
                from_here!(),
                format!(
                    "Not writing session routing config '{}': \"{}\" is not a valid username.",
                    path.display(),
                    self.session_user
                ),
            ));
        }

        check_secure_directory(dir_name(path), owner_uid).map_err(|e| {
            e.unexpected_with_context(
                from_here!(),
                "While writing session routing config".to_string(),
            )
        })?;

        let mut dict = Dict::new();
        if !self.session_user.is_empty() {
            dict.insert(
                SESSION_USER_KEY.to_string(),
                Value::String(self.session_user.clone()),
            );
        }
        if self.create_remote_user_sessions {
            dict.insert(
                CREATE_REMOTE_USER_SESSIONS_KEY.to_string(),
                Value::Bool(true),
            );
        }
        let json = Value::Dict(dict).to_json();

        if !write_file_atomically(path, json.as_bytes()) {
            return Err(Loggable::new(
                from_here!(),
                format!("Failed to write '{}'.", path.display()),
            ));
        }
        if let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(0o644)) {
            return Err(Loggable::new(
                from_here!(),
                format!(
                    "Failed to set permissions of '{}': {}",
                    path.display(),
                    error
                ),
            ));
        }

        // Make sure the daemon will accept the written file.
        let loaded = Self::load_and_validate(path, self.is_corp_host, owner_uid).map_err(|e| {
            e.unexpected_with_context(
                from_here!(),
                "While verifying the written session routing config".to_string(),
            )
        })?;
        match loaded {
            Some(config) if config == *self => Ok(()),
            _ => Err(Loggable::new(
                from_here!(),
                format!(
                    "Session routing config '{}' doesn't match what was written.",
                    path.display()
                ),
            )),
        }
    }

    /// Resolves the local Linux username for `client_id`, such as
    /// `user@google.com`. Returns `ErrorCode::SessionRejected` if `client_id` is
    /// not permitted by the active routing policy.
    ///
    /// # Panics
    ///
    /// Panics if the mode is `MatchCorpClientUsername` and the host is not a
    /// corp host (`CHECK`).
    pub fn resolve_session_user(&self, client_id: &str) -> Result<String, ErrorCode> {
        match self.mode {
            RoutingMode::SessionUser => Ok(self.session_user.clone()),

            RoutingMode::MatchCorpClientUsername => {
                assert!(self.is_corp_host);
                let mut email = String::new();
                split_signaling_id_resource(client_id, Some(&mut email), None);
                let Some((user, domain)) = email.split_once('@') else {
                    return Err(ErrorCode::SessionRejected);
                };
                if user.is_empty() || domain.is_empty() || domain.contains('@') {
                    return Err(ErrorCode::SessionRejected);
                }
                let username = user.to_ascii_lowercase();
                if !Self::is_valid_username(&username) {
                    return Err(ErrorCode::SessionRejected);
                }
                Ok(username)
            }

            RoutingMode::RejectAll => Err(ErrorCode::SessionRejected),
        }
    }

    /// The active routing mode.
    pub fn mode(&self) -> RoutingMode {
        self.mode
    }

    /// The pinned local username when the mode is `SessionUser`, or an empty
    /// string otherwise.
    pub fn session_user(&self) -> &str {
        &self.session_user
    }

    /// Whether the host should create a new remote session for the resolved user
    /// when the user has no graphical session. Created sessions are not ended
    /// when the client disconnects. They are reused by the next connection, and
    /// they end when the host service stops. Defaults to false.
    pub fn create_remote_user_sessions(&self) -> bool {
        self.create_remote_user_sessions
    }

    /// Whether the host is configured as a corporate host.
    pub fn is_corp_host(&self) -> bool {
        self.is_corp_host
    }
}

/// `base::FilePath::DirName`: the parent directory of `path`. A bare file name
/// has the current directory, `.`, as its directory, as the C++ does.
fn dir_name(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => path,
    }
}

/// `base::ImportantFileWriter::WriteFileAtomically`, with mode 0600 for the
/// temporary file, which is renamed over `path`. Returns false on failure.
fn write_file_atomically(path: &Path, content: &[u8]) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let directory = path.parent().unwrap_or_else(|| Path::new(""));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_path = directory.join(format!(
        ".{}.{}.{}.tmp",
        file_name,
        std::process::id(),
        nanos ^ u128::from(COUNTER.fetch_add(1, Ordering::Relaxed))
    ));

    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp_path)
        .and_then(|mut file| {
            file.write_all(content)?;
            file.sync_all()
        });
    if written.is_err() {
        let _ = fs::remove_file(&temp_path);
        return false;
    }
    if fs::rename(&temp_path, path).is_err() {
        let _ = fs::remove_file(&temp_path);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, MetadataExt};

    const VALID_SESSION_USER_JSON: &str = "{\n  \"sessionUser\": \"alice\"\n}";
    const UNKNOWN_KEYS_JSON: &str =
        "{\n  \"sessionUser\": \"bob\",\n  \"unknownFutureSetting\": \"some_value\"\n}";
    const MALFORMED_JSON: &str = "{\n  \"sessionUser\": \"alice\",\n";

    /// A temporary directory, removed when dropped. It stands in for
    /// `base::ScopedTempDir`.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "session_routing_config_test_{}_{}_{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            // Restore the permissions, so that the directory can be removed.
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// The effective user ID. A file that the process creates is owned by it.
    fn current_uid(dir: &TempDir) -> u32 {
        let probe = dir.path().join("uid_probe");
        fs::write(&probe, b"").unwrap();
        let uid = fs::metadata(&probe).unwrap().uid();
        fs::remove_file(&probe).unwrap();
        uid
    }

    /// Writes `content` to `test_config.json` in `dir`, with `permissions`.
    fn create_config_file(dir: &TempDir, content: &str, permissions: u32) -> PathBuf {
        let path = dir.path().join("test_config.json");
        fs::write(&path, content).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(permissions)).unwrap();
        path
    }

    fn writable_config_file_path(dir: &TempDir) -> PathBuf {
        dir.path().join("session_routing.json")
    }

    fn json_equal(actual: &str, expected: &str) -> bool {
        Value::from_json(actual) == Value::from_json(expected)
    }

    #[test]
    fn missing_file_returns_none() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let non_existent = dir.path().join("non_existent.json");
        let result = SessionRoutingConfig::load_and_validate(&non_existent, false, uid);
        assert!(matches!(result, Ok(None)));
    }

    #[test]
    fn symlink_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let target = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o600);
        let link = dir.path().join("symlink.json");
        symlink(&target, &link).unwrap();
        assert!(SessionRoutingConfig::load_and_validate(&link, false, uid).is_err());
    }

    #[test]
    fn directory_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let sub_dir = dir.path().join("sub_dir");
        fs::create_dir(&sub_dir).unwrap();
        assert!(SessionRoutingConfig::load_and_validate(&sub_dir, false, uid).is_err());
    }

    #[test]
    fn wrong_owner_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o600);
        // Expect a different UID.
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid + 1).is_err());
    }

    #[test]
    fn group_writable_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o620);
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid).is_err());
    }

    #[test]
    fn world_writable_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o666);
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid).is_err());
    }

    #[test]
    fn group_writable_parent_directory_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o600);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o770)).unwrap();
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid).is_err());
    }

    #[test]
    fn valid_permissions_pass() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        // 0600
        let config_file = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o600);
        let config = SessionRoutingConfig::load_and_validate(&config_file, false, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config.mode(), RoutingMode::SessionUser);
        assert_eq!(config.session_user(), "alice");

        // 0644
        fs::set_permissions(&config_file, fs::Permissions::from_mode(0o644)).unwrap();
        let result = SessionRoutingConfig::load_and_validate(&config_file, false, uid);
        assert!(matches!(result, Ok(Some(_))));
    }

    #[test]
    fn file_size_exceeded_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        // Config exceeding the 64 KB limit.
        let mut oversized = String::from("{\"sessionUser\": \"alice\", \"padding\": \"");
        oversized.extend(std::iter::repeat_n('x', 65 * 1024));
        oversized.push_str("\"}");
        let config_file = create_config_file(&dir, &oversized, 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid).is_err());
    }

    #[test]
    fn malformed_json_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, MALFORMED_JSON, 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid).is_err());
    }

    #[test]
    fn non_dict_json_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, "[\"alice\"]", 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&config_file, false, uid).is_err());
    }

    #[test]
    fn invalid_field_types_fail() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        // sessionUser is not a string.
        let file1 = create_config_file(&dir, "{\"sessionUser\": 12345}", 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&file1, false, uid).is_err());

        // createRemoteUserSessions is not a bool.
        let file2 = create_config_file(&dir, "{\"createRemoteUserSessions\": 1}", 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&file2, false, uid).is_err());
    }

    #[test]
    fn invalid_username_fails() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        // Empty username.
        let file1 = create_config_file(&dir, "{\"sessionUser\": \"\"}", 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&file1, false, uid).is_err());

        // Username starting with a hyphen.
        let file2 = create_config_file(&dir, "{\"sessionUser\": \"-baduser\"}", 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&file2, false, uid).is_err());

        // Username with forbidden characters.
        let file3 = create_config_file(&dir, "{\"sessionUser\": \"user/name\"}", 0o600);
        assert!(SessionRoutingConfig::load_and_validate(&file3, false, uid).is_err());
    }

    #[test]
    fn is_valid_username() {
        assert!(SessionRoutingConfig::is_valid_username("alice"));
        assert!(SessionRoutingConfig::is_valid_username("Alice_B.c-1"));
        assert!(SessionRoutingConfig::is_valid_username(&"a".repeat(256)));

        assert!(!SessionRoutingConfig::is_valid_username(""));
        assert!(!SessionRoutingConfig::is_valid_username(&"a".repeat(257)));
        assert!(!SessionRoutingConfig::is_valid_username("-alice"));
        assert!(!SessionRoutingConfig::is_valid_username("user/name"));
        assert!(!SessionRoutingConfig::is_valid_username(
            "alice@example.com"
        ));
        assert!(!SessionRoutingConfig::is_valid_username("alice bob"));
        // systemctl treats these as glob patterns in unit names.
        assert!(!SessionRoutingConfig::is_valid_username("*"));
        assert!(!SessionRoutingConfig::is_valid_username("alice?"));
        assert!(!SessionRoutingConfig::is_valid_username("[ab]"));
    }

    #[test]
    fn unknown_keys_ignored_with_warning() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, UNKNOWN_KEYS_JSON, 0o600);
        let config = SessionRoutingConfig::load_and_validate(&config_file, false, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config.mode(), RoutingMode::SessionUser);
        assert_eq!(config.session_user(), "bob");
    }

    #[test]
    fn empty_dict_on_non_corp_host_sets_reject_all() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, "{}", 0o600);
        let config = SessionRoutingConfig::load_and_validate(&config_file, false, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config.mode(), RoutingMode::RejectAll);
        assert!(config.session_user().is_empty());
        assert!(!config.create_remote_user_sessions());

        // Resolving any client rejects.
        assert_eq!(
            config.resolve_session_user("alice@google.com"),
            Err(ErrorCode::SessionRejected)
        );
    }

    #[test]
    fn empty_dict_on_corp_host_matches_corp_username() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, "{}", 0o600);
        let config = SessionRoutingConfig::load_and_validate(&config_file, true, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config.mode(), RoutingMode::MatchCorpClientUsername);
        assert!(config.session_user().is_empty());
        assert!(!config.create_remote_user_sessions());
        assert!(config.is_corp_host());

        assert_eq!(
            config.resolve_session_user("alice@google.com"),
            Ok("alice".to_string())
        );
    }

    #[test]
    fn create_remote_user_sessions_on_corp_host() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, "{\"createRemoteUserSessions\": true}", 0o600);
        let config = SessionRoutingConfig::load_and_validate(&config_file, true, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config.mode(), RoutingMode::MatchCorpClientUsername);
        assert!(config.create_remote_user_sessions());
        assert!(config.is_corp_host());
    }

    #[test]
    fn session_user_overrides_corp_matching() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, VALID_SESSION_USER_JSON, 0o600);
        let config = SessionRoutingConfig::load_and_validate(&config_file, true, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config.mode(), RoutingMode::SessionUser);
        assert_eq!(config.session_user(), "alice");

        assert_eq!(
            config.resolve_session_user("bob@google.com"),
            Ok("alice".to_string())
        );
    }

    #[test]
    fn match_corp_client_username_key_is_ignored() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        // The legacy key does not enable corp matching on non-corp hosts...
        let file1 = create_config_file(&dir, "{\"matchCorpClientUsername\": true}", 0o600);
        let config1 = SessionRoutingConfig::load_and_validate(&file1, false, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config1.mode(), RoutingMode::RejectAll);

        // ...and does not disable it on corp hosts.
        let file2 = create_config_file(&dir, "{\"matchCorpClientUsername\": false}", 0o600);
        let config2 = SessionRoutingConfig::load_and_validate(&file2, true, uid)
            .unwrap()
            .unwrap();
        assert_eq!(config2.mode(), RoutingMode::MatchCorpClientUsername);
    }

    #[test]
    fn write_to_file_round_trip() {
        // (session_user, create_remote_user_sessions, is_corp_host, expected_json,
        //  expected_mode)
        let cases: [(&str, bool, bool, &str, RoutingMode); 5] = [
            ("", false, false, "{}", RoutingMode::RejectAll),
            ("", false, true, "{}", RoutingMode::MatchCorpClientUsername),
            (
                "alice",
                false,
                false,
                "{\"sessionUser\": \"alice\"}",
                RoutingMode::SessionUser,
            ),
            (
                "",
                true,
                false,
                "{\"createRemoteUserSessions\": true}",
                RoutingMode::RejectAll,
            ),
            (
                "alice",
                true,
                true,
                "{\"sessionUser\": \"alice\", \"createRemoteUserSessions\": true}",
                RoutingMode::SessionUser,
            ),
        ];
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = writable_config_file_path(&dir);
        for (session_user, create_remote, is_corp_host, expected_json, expected_mode) in cases {
            let config =
                SessionRoutingConfig::new(session_user.to_string(), create_remote, is_corp_host);
            assert_eq!(config.mode(), expected_mode);
            config.write_to_file(&config_file, uid).unwrap();

            // Fields are omitted rather than written with default values.
            let content = fs::read_to_string(&config_file).unwrap();
            assert!(json_equal(&content, expected_json), "{content}");

            let result = SessionRoutingConfig::load_and_validate(&config_file, is_corp_host, uid);
            assert_eq!(result.unwrap(), Some(config));
        }
    }

    #[test]
    fn write_to_file_sets_mode_0644() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = writable_config_file_path(&dir);
        SessionRoutingConfig::new("alice".to_string(), true, false)
            .write_to_file(&config_file, uid)
            .unwrap();
        assert_eq!(mode_of(&config_file), 0o644);
    }

    #[test]
    fn write_to_file_replaces_existing_file() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = create_config_file(&dir, UNKNOWN_KEYS_JSON, 0o600);
        SessionRoutingConfig::new("alice".to_string(), false, false)
            .write_to_file(&config_file, uid)
            .unwrap();

        let content = fs::read_to_string(&config_file).unwrap();
        assert!(json_equal(&content, VALID_SESSION_USER_JSON));
        assert_eq!(mode_of(&config_file), 0o644);
    }

    #[test]
    fn write_to_file_replaces_symlink_at_path() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let target_file = create_config_file(&dir, UNKNOWN_KEYS_JSON, 0o600);
        let config_file = writable_config_file_path(&dir);
        symlink(&target_file, &config_file).unwrap();

        SessionRoutingConfig::new("alice".to_string(), false, false)
            .write_to_file(&config_file, uid)
            .unwrap();

        assert!(!fs::symlink_metadata(&config_file)
            .unwrap()
            .file_type()
            .is_symlink());
        let content = fs::read_to_string(&config_file).unwrap();
        assert!(json_equal(&content, VALID_SESSION_USER_JSON));
        let target_content = fs::read_to_string(&target_file).unwrap();
        assert_eq!(target_content, UNKNOWN_KEYS_JSON);
    }

    #[test]
    fn write_to_file_group_writable_directory_fails_without_writing() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = writable_config_file_path(&dir);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o770)).unwrap();

        assert!(SessionRoutingConfig::new("alice".to_string(), false, false)
            .write_to_file(&config_file, uid)
            .is_err());
        assert!(!config_file.exists());
    }

    #[test]
    fn write_to_file_other_writable_directory_fails_without_writing() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = writable_config_file_path(&dir);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o707)).unwrap();

        assert!(SessionRoutingConfig::new("alice".to_string(), false, false)
            .write_to_file(&config_file, uid)
            .is_err());
        assert!(!config_file.exists());
    }

    #[test]
    fn write_to_file_missing_directory_fails_without_creating_it() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let missing = dir.path().join("missing_dir");
        let config_file = missing.join("session_routing.json");

        assert!(SessionRoutingConfig::new("alice".to_string(), false, false)
            .write_to_file(&config_file, uid)
            .is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn write_to_file_invalid_username_fails_without_writing() {
        let dir = TempDir::new();
        let uid = current_uid(&dir);
        let config_file = writable_config_file_path(&dir);

        assert!(
            SessionRoutingConfig::new("user/name".to_string(), false, false)
                .write_to_file(&config_file, uid)
                .is_err()
        );
        assert!(
            SessionRoutingConfig::new("-baduser".to_string(), false, false)
                .write_to_file(&config_file, uid)
                .is_err()
        );
        assert!(!config_file.exists());
    }

    #[test]
    fn operator_equals() {
        assert_eq!(
            SessionRoutingConfig::default(),
            SessionRoutingConfig::new(String::new(), false, false)
        );
        let base = SessionRoutingConfig::new("alice".to_string(), false, false);
        assert_eq!(
            base,
            SessionRoutingConfig::new("alice".to_string(), false, false)
        );
        assert_ne!(
            base,
            SessionRoutingConfig::new("bob".to_string(), false, false)
        );
        assert_ne!(
            base,
            SessionRoutingConfig::new("alice".to_string(), true, false)
        );
        assert_ne!(
            base,
            SessionRoutingConfig::new("alice".to_string(), false, true)
        );

        // Different derived modes compare unequal, even when other fields match.
        assert_ne!(
            SessionRoutingConfig::new(String::new(), false, false),
            SessionRoutingConfig::new(String::new(), false, true)
        );
    }

    #[test]
    fn resolve_session_user_session_user_mode() {
        let config = SessionRoutingConfig::new("alice".to_string(), false, false);
        assert_eq!(
            config.resolve_session_user("anyone@google.com"),
            Ok("alice".to_string())
        );
        assert_eq!(
            config.resolve_session_user("anyone@gmail.com/resource"),
            Ok("alice".to_string())
        );
    }

    #[test]
    fn resolve_session_user_match_corp_mode_corp_host() {
        let config = SessionRoutingConfig::new(String::new(), false, true);

        // Standard corp user.
        assert_eq!(
            config.resolve_session_user("john.doe@google.com"),
            Ok("john.doe".to_string())
        );

        // Silo domain user on a corp host.
        assert_eq!(
            config.resolve_session_user("jane.doe@waymo.com"),
            Ok("jane.doe".to_string())
        );

        // Uppercase in the email is converted to lowercase.
        assert_eq!(
            config.resolve_session_user("John.Doe@SiloDomain.com"),
            Ok("john.doe".to_string())
        );

        // With a resource suffix.
        assert_eq!(
            config.resolve_session_user("charlie@google.com/chromoting_client_123"),
            Ok("charlie".to_string())
        );

        // Malformed emails with several '@', or a missing domain or username,
        // are rejected.
        assert!(config
            .resolve_session_user("user@domain@extra.com")
            .is_err());
        assert!(config.resolve_session_user("user@").is_err());
        assert!(config.resolve_session_user("@domain.com").is_err());
    }
}

#[cfg(test)]
mod dir_name_tests {
    use super::*;

    #[test]
    fn dir_name_matches_file_path_dir_name() {
        // A bare file name is in the current directory, as `DirName` gives `.`.
        assert_eq!(dir_name(Path::new("session_routing.json")), Path::new("."));
        assert_eq!(
            dir_name(Path::new("/etc/crd/session_routing.json")),
            Path::new("/etc/crd")
        );
        assert_eq!(dir_name(Path::new("/")), Path::new("/"));
    }
}
