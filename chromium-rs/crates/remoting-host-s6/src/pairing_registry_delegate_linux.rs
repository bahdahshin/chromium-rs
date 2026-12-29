// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stores paired clients as JSON files on Linux. Ports
//! `remoting/host/pairing_registry_delegate_linux.{h,cc}`.
//!
//! Logging is not ported. The C++ code logs each warning and error that is
//! described below.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::value::{JsonOptions, List, Value};
use remoting_base_s1::branding::get_config_dir;
use remoting_base_s1::passwd_utils::get_passwd_user_info;
use remoting_base_s1::username::{get_network_process_username, get_username};
use remoting_protocol_s1::pairing_registry::{
    get_canonical_client_id, Delegate, Pairing, CLIENT_ID_KEY, SHARED_SECRET_KEY,
};

/// The pairing registry path relative to the configuration directory.
pub const REGISTRY_DIRECTORY: &str = "paired-clients";

/// The suffix of the file that has the shared secret.
const PRIVILEGED_SUFFIX: &str = ".json";
/// The suffix of the file that has no shared secret.
const UNPRIVILEGED_SUFFIX: &str = ".unprivileged.json";

/// The reasons why a JSON file could not be read, as the error codes of
/// `JSONFileValueDeserializer`. On POSIX, that class never reports access denied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadError {
    /// The file exists, but it cannot be read (`JSON_CANNOT_READ_FILE`).
    CannotReadFile,
    /// The file does not exist (`JSON_NO_SUCH_FILE`).
    NoSuchFile,
    /// The file is not valid JSON, or it is not UTF-8.
    Parse,
}

/// Reads and parses the JSON file at `path`. The file is parsed with
/// `JSON_PARSE_CHROMIUM_EXTENSIONS`, the default of `JSONFileValueDeserializer`.
fn read_json_file(path: &Path) -> Result<Value, ReadError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => {
            return Err(if path.exists() {
                ReadError::CannotReadFile
            } else {
                ReadError::NoSuchFile
            });
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| ReadError::Parse)?;
    Value::from_json_with(&text, JsonOptions::CHROMIUM_EXTENSIONS).ok_or(ReadError::Parse)
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `data` to `path` through a temporary file in the same directory, as
/// `base::ImportantFileWriter::WriteFileAtomically`. The temporary file is
/// created with mode 0600 and a name that is unique, so that it cannot be
/// guessed or reused.
fn write_file_atomically(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("the path has no directory"))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("the file name is not UTF-8"))?;
    for _ in 0..100 {
        let nonce = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let temp_path = dir.join(format!(
            ".{name}.{}.{stamp}.{nonce}.tmp",
            std::process::id()
        ));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let written = file.write_all(data).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }
        if let Err(error) = fs::rename(&temp_path, path) {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no unused temporary file name",
    ))
}

/// `base::DeleteFile`: deletes the file, or an empty directory. A path that does
/// not exist counts as deleted.
fn delete_file(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(error) => error.kind() == io::ErrorKind::NotFound,
        Ok(metadata) if metadata.is_dir() => fs::remove_dir(path).is_ok(),
        Ok(_) => fs::remove_file(path).is_ok(),
    }
}

/// Sets the permissions of `path`. Failure is ignored, as the C++ code only logs it.
fn set_mode(path: &Path, mode: u32) -> bool {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).is_ok()
}

/// Stores pairing information in the pairing registry directory. The privileged
/// file of a client has the shared secret. If `use_unprivileged_file` is set,
/// an unprivileged file without the shared secret is also written, for the
/// processes that are not allowed to read the privileged file.
pub struct PairingRegistryDelegateLinux {
    registry_path: PathBuf,
    use_unprivileged_file: bool,
}

impl PairingRegistryDelegateLinux {
    /// Determines the registry path and whether unprivileged files should be used
    /// based on the current user.
    pub fn new() -> Self {
        Self::with_registry_path(
            get_default_registry_path(),
            get_username() == get_network_process_username(),
        )
    }

    /// Uses `registry_path`. `.unprivileged.json` files which do not have the
    /// shared secret are only created or read if `use_unprivileged_file` is true.
    pub fn with_registry_path(registry_path: PathBuf, use_unprivileged_file: bool) -> Self {
        Self {
            registry_path,
            use_unprivileged_file,
        }
    }

    /// The names of the files that match `*.json` (`kPairingFilenamePattern`) in
    /// the registry directory. Directories and names that are not UTF-8 are left
    /// out.
    fn pairing_filenames(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.registry_path) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| !entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(PRIVILEGED_SUFFIX))
            .collect()
    }

    fn privileged_path(&self, canonical_id: &str) -> PathBuf {
        self.registry_path
            .join(format!("{canonical_id}{PRIVILEGED_SUFFIX}"))
    }

    fn unprivileged_path(&self, canonical_id: &str) -> PathBuf {
        self.registry_path
            .join(format!("{canonical_id}{UNPRIVILEGED_SUFFIX}"))
    }
}

impl Default for PairingRegistryDelegateLinux {
    fn default() -> Self {
        Self::new()
    }
}

impl Delegate for PairingRegistryDelegateLinux {
    fn load_all(&mut self) -> List {
        // The set is sorted, as the C++ std::set is.
        let mut client_ids = BTreeSet::new();
        for filename in self.pairing_filenames() {
            let client_id = if let Some(prefix) = filename.strip_suffix(UNPRIVILEGED_SUFFIX) {
                if !self.use_unprivileged_file {
                    // Ignored: the unprivileged file is not used by this process.
                    continue;
                }
                prefix
            } else if let Some(prefix) = filename.strip_suffix(PRIVILEGED_SUFFIX) {
                prefix
            } else {
                continue;
            };
            match get_canonical_client_id(client_id) {
                Some(canonical_id) if canonical_id == client_id => {
                    client_ids.insert(canonical_id);
                }
                // Ignored: the client ID is not canonical or not valid.
                _ => continue,
            }
        }
        let mut pairings = List::new();
        for client_id in client_ids {
            let pairing = self.load(&client_id);
            if pairing.is_valid() {
                pairings.push(Value::Dict(pairing.to_value()));
            }
        }
        pairings
    }

    fn delete_all(&mut self) -> bool {
        let mut success = true;
        for filename in self.pairing_filenames() {
            let deleted = delete_file(&self.registry_path.join(filename));
            success = deleted && success;
        }
        success
    }

    fn load(&mut self, client_id: &str) -> Pairing {
        let Some(canonical_id) = get_canonical_client_id(client_id) else {
            // Refused: the client ID is not valid.
            return Pairing::default();
        };
        // Try reading the privileged pairing file first.
        let mut result = read_json_file(&self.privileged_path(&canonical_id));
        if let Err(ReadError::CannotReadFile | ReadError::NoSuchFile) = result {
            if self.use_unprivileged_file {
                // If it is not readable, then try the unprivileged pairing file.
                result = read_json_file(&self.unprivileged_path(&canonical_id));
            }
        }
        let Ok(Value::Dict(dict)) = result else {
            // Failed to load, or the content is not a dictionary.
            return Pairing::default();
        };
        let loaded_pairing = Pairing::create_from_value(&dict);
        // Verify payload consistency (defense-in-depth).
        match get_canonical_client_id(loaded_pairing.client_id()) {
            Some(loaded_canonical_id) if loaded_canonical_id == canonical_id => {}
            _ => return Pairing::default(),
        }
        // Ensure the returned Pairing has the canonical lowercase ID.
        if loaded_pairing.client_id() != canonical_id {
            return Pairing::new(
                loaded_pairing.created_time(),
                loaded_pairing.client_name(),
                &canonical_id,
                loaded_pairing.shared_secret(),
            );
        }
        loaded_pairing
    }

    fn save(&mut self, pairing: &Pairing) -> bool {
        let Some(canonical_id) = get_canonical_client_id(pairing.client_id()) else {
            // Refused: the client ID is not valid.
            return false;
        };
        if fs::create_dir_all(&self.registry_path).is_err() {
            return false;
        }
        // Force the serialized clientId to be the canonical lowercase UUID.
        let mut pairing_value = pairing.to_value();
        pairing_value.insert(
            CLIENT_ID_KEY.to_string(),
            Value::from(canonical_id.as_str()),
        );
        let pairing_json = Value::Dict(pairing_value.clone()).to_json();
        if write_file_atomically(
            &self.privileged_path(&canonical_id),
            pairing_json.as_bytes(),
        )
        .is_err()
        {
            return false;
        }
        // The file is created with mode 0600. The mode is set again, as the C++
        // code does, since that is not documented.
        set_mode(&self.privileged_path(&canonical_id), 0o600);
        if self.use_unprivileged_file {
            pairing_value.remove(SHARED_SECRET_KEY);
            let unprivileged_json = Value::Dict(pairing_value).to_json();
            let unprivileged_path = self.unprivileged_path(&canonical_id);
            if write_file_atomically(&unprivileged_path, unprivileged_json.as_bytes()).is_err() {
                return false;
            }
            set_mode(&unprivileged_path, 0o644);
        }
        true
    }

    fn delete(&mut self, client_id: &str) -> bool {
        let Some(canonical_id) = get_canonical_client_id(client_id) else {
            // Refused: the client ID is not valid.
            return false;
        };
        let deleted_privileged = delete_file(&self.privileged_path(&canonical_id));
        let deleted_unprivileged = delete_file(&self.unprivileged_path(&canonical_id));
        deleted_unprivileged && deleted_privileged
    }
}

/// Creates the delegate that the pairing registry uses on Linux,
/// `CreatePairingRegistryDelegate`.
pub fn create_pairing_registry_delegate() -> Box<dyn Delegate> {
    Box::new(PairingRegistryDelegateLinux::new())
}

/// Returns the default path to the directory used for loading and saving
/// paired clients.
pub fn get_default_registry_path() -> PathBuf {
    get_config_dir().join(REGISTRY_DIRECTORY)
}

/// Creates the pairing registry directory and sets the correct owner and
/// permissions for the multi-process host. Must be run as root. Returns false
/// on failure.
pub fn setup_multi_process_pairing_registry() -> bool {
    // The pairing directory is under the config directory, which is owned by
    // root, so the pairing directory is created here and its owner is changed to
    // the network process user.
    let pairing_dir = get_default_registry_path();
    if fs::create_dir_all(&pairing_dir).is_err() {
        return false;
    }
    // Set the owner to the network process user.
    let Ok(user_info) = get_passwd_user_info(get_network_process_username()) else {
        return false;
    };
    if std::os::unix::fs::chown(&pairing_dir, Some(user_info.uid), Some(user_info.gid)).is_err() {
        return false;
    }
    // Set permissions to 755 to allow any users to read the unprivileged pairing
    // files.
    set_mode(&pairing_dir, 0o755)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use chromium_base::value::Dict;
    use std::sync::atomic::AtomicUsize;

    const CLIENT_ID_1: &str = "00000000-0000-0000-0000-000000000001";
    const CLIENT_ID_2: &str = "00000000-0000-0000-0000-00000000000a";

    /// A directory that is removed when the test ends. Each test has its own.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "chromoting-test-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create the test directory");
            Self { path }
        }

        /// The registry directory. It does not exist yet, so that saving creates it.
        fn registry(&self) -> PathBuf {
            self.path.join("paired-clients")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn pairing(name: &str, client_id: &str, secret: &str) -> Pairing {
        Pairing::new(Time::from_time_t(1_700_000_000), name, client_id, secret)
    }

    fn write(path: &Path, text: &str) {
        fs::write(path, text).expect("write a test file");
    }

    fn json_without_secret(pairing: &Pairing) -> String {
        let mut value = pairing.to_value();
        value.remove(SHARED_SECRET_KEY);
        Value::Dict(value).to_json()
    }

    #[test]
    fn save_and_load() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        // Check that registry is initially empty.
        assert!(delegate.load_all().is_empty());
        let pairing1 = pairing("xxx", CLIENT_ID_1, "xxx");
        let pairing2 = pairing("yyy", CLIENT_ID_2, "yyy");
        assert!(delegate.save(&pairing1));
        assert!(delegate.save(&pairing2));
        // Verify that there are two pairings in the store now.
        assert_eq!(delegate.load_all().len(), 2);
        // Verify that they can be retrieved.
        assert_eq!(delegate.load(pairing1.client_id()), pairing1);
        assert_eq!(delegate.load(pairing2.client_id()), pairing2);
        // Delete the first pairing.
        assert!(delegate.delete(pairing1.client_id()));
        // Verify that there is only one pairing left.
        assert_eq!(delegate.load(pairing1.client_id()), Pairing::default());
        assert_eq!(delegate.load(pairing2.client_id()), pairing2);
        // Verify that the only value that left is |pairing2|.
        let pairings = delegate.load_all();
        assert_eq!(pairings.len(), 1);
        let Some(Value::Dict(first)) = pairings.first() else {
            panic!("the pairing is not a dictionary");
        };
        assert_eq!(Pairing::create_from_value(first), pairing2);
        // Delete the rest and verify.
        assert!(delegate.delete_all());
        assert!(delegate.load_all().is_empty());
    }

    // Verifies that the delegate is stateless by using two different instances.
    #[test]
    fn stateless() {
        let dir = TempDir::new();
        let mut save_delegate =
            PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        let mut load_delegate =
            PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        let pairing = pairing("xxx", CLIENT_ID_1, "xxx");
        assert!(save_delegate.save(&pairing));
        assert_eq!(load_delegate.load(pairing.client_id()), pairing);
    }

    #[test]
    fn save_with_unprivileged() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), true);
        let pairing = pairing("client_name", CLIENT_ID_1, "secret");
        assert!(delegate.save(&pairing));
        // Verify both files exist.
        assert!(dir.registry().join(format!("{CLIENT_ID_1}.json")).exists());
        let unprivileged = dir
            .registry()
            .join(format!("{CLIENT_ID_1}.unprivileged.json"));
        assert!(unprivileged.exists());
        // Verify unprivileged file content.
        let text = fs::read_to_string(&unprivileged).expect("read the unprivileged file");
        let Some(Value::Dict(dict)) = Value::from_json(&text) else {
            panic!("the unprivileged file is not a dictionary");
        };
        assert!(!dict.contains_key(SHARED_SECRET_KEY));
    }

    #[test]
    fn privileged_file_permissions() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        let pairing = pairing("client_name", CLIENT_ID_1, "secret");
        assert!(delegate.save(&pairing));
        let mode = fs::metadata(dir.registry().join(format!("{CLIENT_ID_1}.json")))
            .expect("stat the privileged file")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    // The C++ test makes the privileged file unreadable with mode 0000. As root,
    // every file can be read, so the privileged file is made unreadable here by
    // making it a directory. Both fail to read with CANNOT_READ_FILE.
    #[test]
    fn load_unprivileged_fallback() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), true);
        let pairing = pairing("client_name", CLIENT_ID_1, "secret");
        fs::create_dir_all(dir.registry()).expect("create the registry");
        write(
            &dir.registry()
                .join(format!("{CLIENT_ID_1}.unprivileged.json")),
            &json_without_secret(&pairing),
        );
        fs::create_dir_all(dir.registry().join(format!("{CLIENT_ID_1}.json")))
            .expect("make the privileged file unreadable");

        let loaded = delegate.load(CLIENT_ID_1);
        assert!(loaded.is_valid());
        assert_eq!(loaded.client_id(), CLIENT_ID_1);
        assert_eq!(loaded.shared_secret(), "");
    }

    #[test]
    fn load_unprivileged_no_fallback_if_disabled() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        let pairing = pairing("client_name", CLIENT_ID_1, "secret");
        fs::create_dir_all(dir.registry()).expect("create the registry");
        write(
            &dir.registry()
                .join(format!("{CLIENT_ID_1}.unprivileged.json")),
            &json_without_secret(&pairing),
        );
        // Load should fail even if unprivileged file exists.
        assert!(!delegate.load(CLIENT_ID_1).is_valid());
    }

    #[test]
    fn load_all_with_unprivileged_fallback() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), true);
        // Pairing 1: Privileged is unreadable, should fall back to unprivileged.
        let pairing1 = pairing("name1", CLIENT_ID_1, "secret1");
        fs::create_dir_all(dir.registry()).expect("create the registry");
        write(
            &dir.registry()
                .join(format!("{CLIENT_ID_1}.unprivileged.json")),
            &json_without_secret(&pairing1),
        );
        fs::create_dir_all(dir.registry().join(format!("{CLIENT_ID_1}.json")))
            .expect("make the privileged file unreadable");
        // Pairing 2: Both exist and are readable, should prioritize privileged.
        let pairing2 = pairing("name2", CLIENT_ID_2, "secret2");
        assert!(delegate.save(&pairing2));
        write(
            &dir.registry()
                .join(format!("{CLIENT_ID_2}.unprivileged.json")),
            &json_without_secret(&pairing2),
        );

        let pairings = delegate.load_all();
        assert_eq!(pairings.len(), 2);
        let mut found_id1 = false;
        let mut found_id2 = false;
        for pairing_value in &pairings {
            let Value::Dict(dict) = pairing_value else {
                panic!("the pairing is not a dictionary");
            };
            let p = Pairing::create_from_value(dict);
            if p.client_id() == CLIENT_ID_1 {
                found_id1 = true;
                assert_eq!(p.shared_secret(), "");
            } else if p.client_id() == CLIENT_ID_2 {
                found_id2 = true;
                assert_eq!(p.shared_secret(), "secret2");
            }
        }
        assert!(found_id1);
        assert!(found_id2);
    }

    #[test]
    fn invalid_client_id() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), true);
        let bad_pairing = pairing("xxx", "invalid_uuid", "xxx");
        assert!(!delegate.save(&bad_pairing));
        assert!(!dir.registry().join("invalid_uuid.json").exists());
        assert!(!dir
            .registry()
            .join("invalid_uuid.unprivileged.json")
            .exists());
        assert!(!delegate.load("invalid_uuid").is_valid());
        assert!(!delegate.delete("invalid_uuid"));
    }

    #[test]
    fn load_all_filters_invalid_filenames() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), true);
        fs::create_dir_all(dir.registry()).expect("create the registry");
        // Write a valid pairing.
        let pairing1 = pairing("name", CLIENT_ID_1, "secret");
        assert!(delegate.save(&pairing1));
        // Write an invalid pairing file (invalid UUID).
        write(&dir.registry().join("invalid_uuid.json"), "{}");
        // Write a non-canonical pairing file (uppercase UUID) with valid content.
        let pairing2 = pairing("name2", CLIENT_ID_2, "secret2");
        let uppercase = CLIENT_ID_2.to_uppercase();
        write(
            &dir.registry().join(format!("{uppercase}.json")),
            &Value::Dict(pairing2.to_value()).to_json(),
        );
        // Write a file with wrong extension.
        write(&dir.registry().join(format!("{CLIENT_ID_2}.txt")), "{}");

        // Load all and verify only the valid lowercase one is returned.
        let pairings = delegate.load_all();
        assert_eq!(pairings.len(), 1);
        let Some(Value::Dict(first)) = pairings.first() else {
            panic!("the pairing is not a dictionary");
        };
        assert_eq!(Pairing::create_from_value(first).client_id(), CLIENT_ID_1);
    }

    #[test]
    fn load_payload_consistency_check() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        fs::create_dir_all(dir.registry()).expect("create the registry");
        // Create a pairing with client ID 1, but change the internal ID to client ID 2.
        let pairing = pairing("name", CLIENT_ID_1, "secret");
        let mut value: Dict = pairing.to_value();
        value.insert(CLIENT_ID_KEY.to_string(), Value::from(CLIENT_ID_2));
        // Write to the file for client ID 1.
        write(
            &dir.registry().join(format!("{CLIENT_ID_1}.json")),
            &Value::Dict(value).to_json(),
        );
        // Attempt to load client ID 1. It should fail because of mismatched payload.
        assert!(!delegate.load(CLIENT_ID_1).is_valid());
    }

    // `JSONFileValueDeserializer` parses with JSON_PARSE_CHROMIUM_EXTENSIONS by
    // default, so a comment in a pairing file is accepted.
    #[test]
    fn load_accepts_chromium_json_extensions() {
        let dir = TempDir::new();
        let mut delegate = PairingRegistryDelegateLinux::with_registry_path(dir.registry(), false);
        fs::create_dir_all(dir.registry()).expect("create the registry");
        let pairing = pairing("name", CLIENT_ID_1, "secret");
        write(
            &dir.registry().join(format!("{CLIENT_ID_1}.json")),
            &format!(
                "// written by hand\n{}",
                Value::Dict(pairing.to_value()).to_json()
            ),
        );
        assert_eq!(delegate.load(CLIENT_ID_1), pairing);
    }
}
