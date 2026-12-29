// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/created_session_tracker.{h,cc}`.
//!
//! The state file is a JSON dictionary keyed by session ID, for example
//! `{"3": {"username": "alice", "uid": 1000}, "c2": {...}}`.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::value::Value;
use gpu_command_buffer_s6::secure_file_reader::{check_secure_directory, read_secure_file};
use remoting_base_s1::file_path_util_linux::get_run_dir;
use remoting_base_s1::loggable::Loggable;

const STATE_FILE_NAME: &str = "created_sessions.json";
const USERNAME_KEY: &str = "username";
const UID_KEY: &str = "uid";

/// Bounds the amount of data read from the state file.
const MAX_STATE_FILE_SIZE_BYTES: usize = 64 * 1024;

const MAX_SESSION_ID_LENGTH: usize = 64;
const MAX_USERNAME_LENGTH: usize = 256;

/// `(uid_t)-1` is not a valid UID, since it is used as a sentinel value by
/// functions like `setreuid()`.
const INVALID_UID: u32 = u32::MAX;

/// A session that Chrome Remote Desktop created through systemd-logind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The logind session ID, e.g. "3" or "c2".
    pub session_id: String,
    /// The canonical name of the user that owns the session.
    pub username: String,
    /// The UID of the user that owns the session.
    pub uid: u32,
}

/// Persists the systemd-logind sessions that Chrome Remote Desktop created, so
/// that they can be terminated when the host service is stopped.
#[derive(Debug)]
pub struct CreatedSessionTracker {
    file_path: PathBuf,
    expected_owner_uid: u32,
}

impl CreatedSessionTracker {
    /// `CreatedSessionTracker::GetDefaultFilePath`: the state file in the run
    /// directory.
    pub fn get_default_file_path() -> PathBuf {
        get_run_dir().join(STATE_FILE_NAME)
    }

    /// `CreatedSessionTracker()`: uses `get_default_file_path()`, owned by root.
    pub fn new() -> Self {
        Self::with_file_path(Self::get_default_file_path(), 0)
    }

    /// `CreatedSessionTracker(file_path, expected_owner_uid)`.
    ///
    /// `file_path` is the state file. Its parent directory must already exist.
    /// `expected_owner_uid` is the UID that must own the state file and its
    /// parent directory.
    pub fn with_file_path(file_path: PathBuf, expected_owner_uid: u32) -> Self {
        Self {
            file_path,
            expected_owner_uid,
        }
    }

    /// Returns all tracked entries, or an empty list if the state file or its
    /// parent directory doesn't exist. Returns an error if the security checks
    /// of `read_secure_file` fail, or if the state file is malformed.
    pub fn load(&self) -> Result<Vec<Entry>, Loggable> {
        match read_secure_file(
            &self.file_path,
            self.expected_owner_uid,
            MAX_STATE_FILE_SIZE_BYTES,
        )? {
            None => Ok(Vec::new()),
            Some(content) => parse_entries(&content).map_err(|error| {
                error.unexpected_with_context(
                    remoting_base_s1::from_here!(),
                    format!("While parsing '{}'", self.file_path.display()),
                )
            }),
        }
    }

    /// Adds `entry`, replacing any existing entry with the same session ID, and
    /// writes the state file atomically with mode 0600. A malformed state file
    /// is deleted, even if writing the new file then fails. Returns an error if
    /// the parent directory is missing, the security checks fail, the file
    /// can't be written, or the file would exceed its size limit, in which case
    /// a valid existing state file is left unchanged.
    pub fn add(&self, entry: &Entry) -> Result<(), Loggable> {
        validate_entry(entry)?;
        // Unlike `read_secure_file`, this fails if the directory doesn't exist.
        check_secure_directory(self.directory(), self.expected_owner_uid)?;
        let mut entries = self.load_for_update()?;
        entries.retain(|existing| existing.session_id != entry.session_id);
        entries.push(entry.clone());
        self.save(&entries)
    }

    /// Removes the entries with the given session IDs. Unknown IDs are ignored.
    /// Deletes the state file once it no longer contains any entries. A
    /// malformed state file is deleted. Returns an error if the security checks
    /// fail or the file can't be updated.
    pub fn remove(&self, session_ids: &[String]) -> Result<(), Loggable> {
        let mut entries = self.load_for_update()?;
        let before = entries.len();
        entries.retain(|entry| !session_ids.contains(&entry.session_id));
        if entries.len() == before {
            return Ok(());
        }
        self.save(&entries)
    }

    /// The parent directory of the state file. As `base::FilePath::DirName`,
    /// a file name without a directory gives the current directory.
    fn directory(&self) -> &Path {
        match self.file_path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    }

    /// Like `load`, but deletes a malformed state file and treats it as empty,
    /// so that callers can start over. Security and I/O errors are still
    /// returned.
    fn load_for_update(&self) -> Result<Vec<Entry>, Loggable> {
        let content = read_secure_file(
            &self.file_path,
            self.expected_owner_uid,
            MAX_STATE_FILE_SIZE_BYTES,
        )?;
        let Some(content) = content else {
            return Ok(Vec::new());
        };
        match parse_entries(&content) {
            Ok(entries) => Ok(entries),
            Err(_) => {
                // C++ logs a warning here. This port has no logging.
                self.save(&[])?;
                Ok(Vec::new())
            }
        }
    }

    /// Writes `entries` to the state file, or deletes it if `entries` is empty.
    fn save(&self, entries: &[Entry]) -> Result<(), Loggable> {
        if entries.is_empty() {
            return match fs::remove_file(&self.file_path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(Loggable::new(
                    remoting_base_s1::from_here!(),
                    format!("Failed to delete '{}': {error}", self.file_path.display()),
                )),
            };
        }

        // Never write a file that `read_secure_file` would refuse to read, since
        // that would make all subsequent `add` and `remove` calls fail.
        let json = serialize_entries(entries);
        if json.len() > MAX_STATE_FILE_SIZE_BYTES {
            return Err(Loggable::new(
                remoting_base_s1::from_here!(),
                format!(
                    "Not writing {} entries to '{}', since the file would exceed the size limit ({} > {} bytes).",
                    entries.len(),
                    self.file_path.display(),
                    json.len(),
                    MAX_STATE_FILE_SIZE_BYTES
                ),
            ));
        }

        // The directory was verified by the caller to be owned by
        // `expected_owner_uid` and not writable by others, so writing by path is
        // safe here.
        write_file_atomically(&self.file_path, json.as_bytes()).map_err(|_| {
            Loggable::new(
                remoting_base_s1::from_here!(),
                format!("Failed to write '{}'.", self.file_path.display()),
            )
        })
    }
}

impl Default for CreatedSessionTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// logind session IDs are short alphanumeric strings, e.g. "3" or "c2". '_' and
/// '-' are also accepted, since they are equally safe to store.
fn is_valid_session_id(session_id: &str) -> bool {
    !session_id.is_empty()
        && session_id.len() <= MAX_SESSION_ID_LENGTH
        && session_id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// Uses the same character set as SessionRoutingConfig.
fn is_valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.len() <= MAX_USERNAME_LENGTH
        && !username.starts_with('-')
        && username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'-')
}

fn validate_entry(entry: &Entry) -> Result<(), Loggable> {
    if !is_valid_session_id(&entry.session_id) {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!("Invalid session ID: \"{}\"", entry.session_id),
        ));
    }
    if !is_valid_username(&entry.username) {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!("Invalid username: \"{}\"", entry.username),
        ));
    }
    if entry.uid == INVALID_UID {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!("Invalid UID: {}", entry.uid),
        ));
    }
    Ok(())
}

/// Converts a JSON number to a UID. Returns `None` if `value` isn't a number,
/// isn't an integer, or is out of range. Integers are accepted as doubles too.
fn value_to_uid(value: &Value) -> Option<u32> {
    let number = value.as_double()?;
    if number.trunc() != number || number < 0.0 || number >= f64::from(INVALID_UID) {
        return None;
    }
    // The range check above keeps the value within `u32`.
    Some(number as u32)
}

fn parse_entries(content: &[u8]) -> Result<Vec<Entry>, Loggable> {
    let text = std::str::from_utf8(content).map_err(|_| {
        Loggable::new(
            remoting_base_s1::from_here!(),
            "Failed to parse JSON: not valid UTF-8.".to_string(),
        )
    })?;
    let json = Value::from_json(text).ok_or_else(|| {
        Loggable::new(
            remoting_base_s1::from_here!(),
            "Failed to parse JSON.".to_string(),
        )
    })?;
    let Value::Dict(sessions) = json else {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            "Root JSON value is not a dictionary.".to_string(),
        ));
    };

    let mut entries = Vec::with_capacity(sessions.len());
    for (session_id, session) in sessions {
        let Value::Dict(fields) = session else {
            return Err(Loggable::new(
                remoting_base_s1::from_here!(),
                format!("Entry for session \"{session_id}\" is not a dictionary."),
            ));
        };
        let username = fields.get(USERNAME_KEY).and_then(Value::as_str);
        let uid = fields.get(UID_KEY).and_then(value_to_uid);
        let (Some(username), Some(uid)) = (username, uid) else {
            return Err(Loggable::new(
                remoting_base_s1::from_here!(),
                format!("Entry for session \"{session_id}\" has a missing or invalid field."),
            ));
        };
        let entry = Entry {
            session_id,
            username: username.to_string(),
            uid,
        };
        validate_entry(&entry)?;
        entries.push(entry);
    }
    Ok(entries)
}

/// Writes the entries sorted by session ID, in compact JSON with the UIDs as
/// plain integers. The IDs and usernames are validated before they get here,
/// so they need no escaping.
fn serialize_entries(entries: &[Entry]) -> String {
    let sorted: BTreeMap<&str, &Entry> = entries
        .iter()
        .map(|entry| (entry.session_id.as_str(), entry))
        .collect();
    let mut json = String::from("{");
    for (index, (session_id, entry)) in sorted.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push('"');
        json.push_str(session_id);
        json.push_str("\":{\"");
        json.push_str(UID_KEY);
        json.push_str("\":");
        json.push_str(&entry.uid.to_string());
        json.push_str(",\"");
        json.push_str(USERNAME_KEY);
        json.push_str("\":\"");
        json.push_str(&entry.username);
        json.push_str("\"}");
    }
    json.push('}');
    json
}

/// Writes `content` to a temporary file with mode 0600 in the same directory,
/// then renames it over `path`. Like `ImportantFileWriter::WriteFileAtomically`,
/// the temporary file is flushed to disk before the rename. The directory is
/// not flushed.
fn write_file_atomically(path: &Path, content: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let directory = path.parent().unwrap_or(Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp_path = directory.join(format!(
        "{file_name}.tmp.{}.{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));

    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp_path)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)
    })();
    if result.is_err() {
        // Best effort: the temporary file may not exist.
        let _ = fs::remove_file(&temp_path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn entry(session_id: &str, username: &str, uid: u32) -> Entry {
        Entry {
            session_id: session_id.to_string(),
            username: username.to_string(),
            uid,
        }
    }

    /// A temporary directory, removed when dropped. It stands in for
    /// `base::ScopedTempDir`.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "created-session-tracker-test-{}-{}-{nanos}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create temporary directory");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, Permissions::from_mode(mode)).expect("set permissions");
    }

    fn regular_file_mode(path: &Path) -> u32 {
        let metadata = fs::symlink_metadata(path).expect("lstat");
        assert!(metadata.file_type().is_file());
        metadata.mode() & 0o7777
    }

    struct Fixture {
        temp_dir: TempDir,
        state_dir: PathBuf,
        state_file: PathBuf,
        current_uid: u32,
    }

    impl Fixture {
        fn new() -> Self {
            let temp_dir = TempDir::new();
            let state_dir = temp_dir.path.join("chrome-remote-desktop");
            let state_file = state_dir.join("created_sessions.json");
            // The directory is created by the daemon process in production.
            fs::create_dir_all(&state_dir).expect("create state directory");
            set_mode(&state_dir, 0o700);
            let current_uid = fs::metadata(&state_dir).expect("stat").uid();
            Self {
                temp_dir,
                state_dir,
                state_file,
                current_uid,
            }
        }

        fn tracker(&self) -> CreatedSessionTracker {
            CreatedSessionTracker::with_file_path(self.state_file.clone(), self.current_uid)
        }

        fn write_state_file(&self, content: &str, file_mode: u32) {
            fs::write(&self.state_file, content).expect("write state file");
            set_mode(&self.state_file, file_mode);
        }

        fn write_state_file_0600(&self, content: &str) {
            self.write_state_file(content, 0o600);
        }

        fn read_state_file(&self) -> String {
            fs::read_to_string(&self.state_file).expect("read state file")
        }

        /// Replaces the state directory with a symlink to a new directory, and
        /// returns the new directory.
        fn replace_state_directory_with_symlink(&self) -> PathBuf {
            let real_dir = self.temp_dir.path.join("real");
            fs::remove_dir_all(&self.state_dir).expect("remove state directory");
            fs::create_dir_all(&real_dir).expect("create real directory");
            symlink(&real_dir, &self.state_dir).expect("create symlink");
            real_dir
        }
    }

    #[test]
    fn directory_of_a_bare_file_name_is_the_current_directory() {
        let tracker =
            CreatedSessionTracker::with_file_path(PathBuf::from("created_sessions.json"), 0);
        assert_eq!(tracker.directory(), Path::new("."));
        let tracker =
            CreatedSessionTracker::with_file_path(PathBuf::from("/run/x/created_sessions.json"), 0);
        assert_eq!(tracker.directory(), Path::new("/run/x"));
    }

    #[test]
    fn default_file_path() {
        assert_eq!(
            CreatedSessionTracker::get_default_file_path(),
            PathBuf::from("/run/chrome-remote-desktop/created_sessions.json")
        );
    }

    #[test]
    fn load_returns_empty_if_directory_is_missing() {
        let fixture = Fixture::new();
        fs::remove_dir_all(&fixture.state_dir).expect("remove state directory");
        let entries = fixture.tracker().load().expect("load");
        assert!(entries.is_empty());
    }

    #[test]
    fn load_returns_empty_if_file_is_missing() {
        let fixture = Fixture::new();
        let entries = fixture.tracker().load().expect("load");
        assert!(entries.is_empty());
    }

    #[test]
    fn add_then_load() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker.add(&entry("3", "alice", 1000)).expect("add");
        tracker.add(&entry("c2", "bob", 1001)).expect("add");

        let entries = tracker.load().expect("load");
        assert_eq!(
            entries,
            vec![entry("3", "alice", 1000), entry("c2", "bob", 1001)]
        );
    }

    #[test]
    fn entries_persist_across_instances() {
        let fixture = Fixture::new();
        fixture
            .tracker()
            .add(&entry("3", "alice", 1000))
            .expect("add");

        let entries = fixture.tracker().load().expect("load");
        assert_eq!(entries, vec![entry("3", "alice", 1000)]);
    }

    #[test]
    fn add_writes_expected_format() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker.add(&entry("3", "alice", 1000)).expect("add");
        tracker
            .add(&entry("c2", "bob", 4_000_000_000))
            .expect("add");

        // UIDs are written as plain integers, even when they exceed INT_MAX.
        assert_eq!(
            fixture.read_state_file(),
            r#"{"3":{"uid":1000,"username":"alice"},"c2":{"uid":4000000000,"username":"bob"}}"#
        );
        assert_eq!(regular_file_mode(&fixture.state_file), 0o600);
    }

    #[test]
    fn add_replaces_entry_with_same_session_id() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker.add(&entry("3", "alice", 1000)).expect("add");
        tracker.add(&entry("3", "bob", 1001)).expect("add");

        let entries = tracker.load().expect("load");
        assert_eq!(entries, vec![entry("3", "bob", 1001)]);
    }

    #[test]
    fn add_supports_uids_above_int32_max() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker
            .add(&entry("3", "alice", 4_294_967_294))
            .expect("add");

        let entries = tracker.load().expect("load");
        assert_eq!(entries, vec![entry("3", "alice", 4_294_967_294)]);
    }

    #[test]
    fn add_rejects_invalid_entries() {
        let invalid_entries = [
            entry("", "alice", 1000),
            entry("3/../4", "alice", 1000),
            entry(&"1".repeat(65), "alice", 1000),
            entry("3", "", 1000),
            entry("3", "-alice", 1000),
            entry("3", "al ice", 1000),
            entry("3", &"a".repeat(257), 1000),
            entry("3", "alice", u32::MAX),
        ];
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        for invalid in &invalid_entries {
            assert!(tracker.add(invalid).is_err(), "{invalid:?}");
        }
        assert!(!fixture.state_file.exists());
    }

    #[test]
    fn add_accepts_max_length_fields() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        let max_entry = entry(&"1".repeat(64), &"a".repeat(256), 1000);
        tracker.add(&max_entry).expect("add");

        let entries = tracker.load().expect("load");
        assert_eq!(entries, vec![max_entry]);
    }

    #[test]
    fn add_fails_without_changes_if_file_would_be_too_large() {
        // Write a state file that is as large as possible without exceeding the
        // 64 KiB limit, using the same compact JSON format and field lengths as
        // the entry added below, so that adding it is guaranteed to exceed the
        // limit.
        let username = "a".repeat(256);
        let entry_json =
            |index: usize| format!(r#""{index:04}":{{"uid":1000,"username":"{username}"}}"#);
        let mut sessions = String::new();
        let mut entry_count = 0usize;
        loop {
            let next = format!(
                "{}{}",
                if entry_count > 0 { "," } else { "" },
                entry_json(entry_count)
            );
            // Plus 2 for the enclosing braces.
            if sessions.len() + next.len() + 2 > MAX_STATE_FILE_SIZE_BYTES {
                break;
            }
            sessions.push_str(&next);
            entry_count += 1;
        }
        let fixture = Fixture::new();
        fixture.write_state_file_0600(&format!("{{{sessions}}}"));

        let tracker = fixture.tracker();
        assert_eq!(tracker.load().expect("load").len(), entry_count);

        assert!(tracker.add(&entry("9999", &username, 1000)).is_err());

        // The existing file must still be readable and updatable.
        assert_eq!(tracker.load().expect("load").len(), entry_count);
        tracker.remove(&["0000".to_string()]).expect("remove");
        assert_eq!(tracker.load().expect("load").len(), entry_count - 1);
    }

    #[test]
    fn add_replaces_malformed_file() {
        let fixture = Fixture::new();
        fixture.write_state_file_0600("not json");

        let tracker = fixture.tracker();
        tracker.add(&entry("3", "alice", 1000)).expect("add");

        let entries = tracker.load().expect("load");
        assert_eq!(entries, vec![entry("3", "alice", 1000)]);
    }

    #[test]
    fn add_fails_if_directory_is_missing() {
        let fixture = Fixture::new();
        fs::remove_dir_all(&fixture.state_dir).expect("remove state directory");

        assert!(fixture.tracker().add(&entry("3", "alice", 1000)).is_err());
        assert!(!fixture.state_dir.exists());
    }

    #[test]
    fn add_fails_if_directory_is_symlink() {
        let fixture = Fixture::new();
        let real_dir = fixture.replace_state_directory_with_symlink();

        assert!(fixture.tracker().add(&entry("3", "alice", 1000)).is_err());
        assert!(!real_dir.join("created_sessions.json").exists());
    }

    #[test]
    fn add_fails_if_directory_has_wrong_owner() {
        let fixture = Fixture::new();
        let tracker = CreatedSessionTracker::with_file_path(
            fixture.state_file.clone(),
            fixture.current_uid.wrapping_add(1),
        );
        assert!(tracker.add(&entry("3", "alice", 1000)).is_err());
        assert!(!fixture.state_file.exists());
    }

    #[test]
    fn add_fails_if_directory_is_writable_by_others() {
        let fixture = Fixture::new();
        set_mode(&fixture.state_dir, 0o777);

        assert!(fixture.tracker().add(&entry("3", "alice", 1000)).is_err());
        assert!(!fixture.state_file.exists());
    }

    #[test]
    fn add_fails_if_state_file_is_symlink() {
        let fixture = Fixture::new();
        let target = fixture.temp_dir.path.join("target.json");
        let target_content = "unchanged";
        fs::write(&target, target_content).expect("write target");
        symlink(&target, &fixture.state_file).expect("create symlink");

        assert!(fixture.tracker().add(&entry("3", "alice", 1000)).is_err());

        assert_eq!(
            fs::read_to_string(&target).expect("read target"),
            target_content
        );
        assert!(fs::symlink_metadata(&fixture.state_file)
            .expect("lstat")
            .file_type()
            .is_symlink());
    }

    #[test]
    fn add_fails_if_state_file_is_group_writable() {
        let fixture = Fixture::new();
        let content = r#"{"1": {"username": "bob", "uid": 1001}}"#;
        fixture.write_state_file(content, 0o620);

        assert!(fixture.tracker().add(&entry("3", "alice", 1000)).is_err());
        assert_eq!(fixture.read_state_file(), content);
    }

    #[test]
    fn remove_removes_only_given_session_ids() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker.add(&entry("1", "alice", 1000)).expect("add");
        tracker.add(&entry("2", "bob", 1001)).expect("add");
        tracker.add(&entry("3", "carol", 1002)).expect("add");

        let to_remove = ["1", "3", "unknown"].map(str::to_string);
        tracker.remove(&to_remove).expect("remove");

        let entries = tracker.load().expect("load");
        assert_eq!(entries, vec![entry("2", "bob", 1001)]);
    }

    #[test]
    fn remove_unknown_session_id_keeps_entries() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker.add(&entry("1", "alice", 1000)).expect("add");

        tracker.remove(&["2".to_string()]).expect("remove");

        let entries = tracker.load().expect("load");
        assert_eq!(entries, vec![entry("1", "alice", 1000)]);
    }

    #[test]
    fn removing_last_entry_deletes_file() {
        let fixture = Fixture::new();
        let tracker = fixture.tracker();
        tracker.add(&entry("1", "alice", 1000)).expect("add");
        assert!(fixture.state_file.exists());

        tracker.remove(&["1".to_string()]).expect("remove");

        assert!(!fixture.state_file.exists());
    }

    #[test]
    fn remove_succeeds_if_directory_is_missing() {
        let fixture = Fixture::new();
        fs::remove_dir_all(&fixture.state_dir).expect("remove state directory");

        assert!(fixture.tracker().remove(&["1".to_string()]).is_ok());
        assert!(!fixture.state_dir.exists());
    }

    #[test]
    fn remove_deletes_malformed_file() {
        let fixture = Fixture::new();
        fixture.write_state_file_0600(r#"{"1": "not a dict"}"#);

        fixture
            .tracker()
            .remove(&["2".to_string()])
            .expect("remove");

        assert!(!fixture.state_file.exists());
    }

    #[test]
    fn remove_fails_if_directory_is_symlink() {
        let fixture = Fixture::new();
        let real_dir = fixture.replace_state_directory_with_symlink();
        let real_file = real_dir.join("created_sessions.json");
        fs::write(&real_file, r#"{"1": {"username": "alice", "uid": 1000}}"#)
            .expect("write real file");

        assert!(fixture.tracker().remove(&["1".to_string()]).is_err());
        assert!(real_file.exists());
    }

    #[test]
    fn remove_fails_if_directory_has_wrong_owner() {
        let fixture = Fixture::new();
        fixture.write_state_file_0600(r#"{"1": {"username": "alice", "uid": 1000}}"#);

        let tracker = CreatedSessionTracker::with_file_path(
            fixture.state_file.clone(),
            fixture.current_uid.wrapping_add(1),
        );
        assert!(tracker.remove(&["1".to_string()]).is_err());
        assert!(fixture.state_file.exists());
    }

    #[test]
    fn load_accepts_valid_files() {
        let fixture = Fixture::new();
        fixture.write_state_file_0600(
            r#"{"c1": {"username": "alice.b", "uid": 1000},
                "2": {"username": "bob", "uid": 4294967294.0}}"#,
        );

        let entries = fixture.tracker().load().expect("load");
        assert_eq!(
            entries,
            vec![
                entry("2", "bob", 4_294_967_294),
                entry("c1", "alice.b", 1000)
            ]
        );

        fixture.write_state_file_0600("{}");
        assert!(fixture.tracker().load().expect("load").is_empty());
    }

    #[test]
    fn load_rejects_malformed_files() {
        let malformed_files = [
            "not json",
            "[]",
            r#"{"3": "alice"}"#,
            r#"{"3": {"username": "alice"}}"#,
            r#"{"3": {"uid": 1000}}"#,
            r#"{"3": {"username": "alice", "uid": "1000"}}"#,
            r#"{"3": {"username": "alice", "uid": 1000.5}}"#,
            r#"{"3": {"username": "alice", "uid": -1}}"#,
            r#"{"3": {"username": "alice", "uid": 4294967295}}"#,
            r#"{"3": {"username": "alice", "uid": 4294967296}}"#,
            r#"{"": {"username": "alice", "uid": 1000}}"#,
            r#"{"3/4": {"username": "alice", "uid": 1000}}"#,
            r#"{"3": {"username": "../alice", "uid": 1000}}"#,
        ];
        let fixture = Fixture::new();
        for content in malformed_files {
            fixture.write_state_file_0600(content);
            assert!(fixture.tracker().load().is_err(), "{content}");
        }
    }

    #[test]
    fn load_rejects_insecure_file() {
        // The security checks are covered by the tests of `secure_file_reader`.
        // This verifies that `load` uses them.
        let fixture = Fixture::new();
        fixture.write_state_file(r#"{"1": {"username": "alice", "uid": 1000}}"#, 0o620);
        assert!(fixture.tracker().load().is_err());
    }
}
