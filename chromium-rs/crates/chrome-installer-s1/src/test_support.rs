// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only stand-ins for the Windows calls in [`WindowsApi`].
//!
//! The registry is in memory. It has keys and values, the `REG_SZ` and
//! `REG_MULTI_SZ` types, and the pending file moves that `MoveFileEx` writes.
//! Files are the real files of the test's temporary directory, and their
//! identity is a number per canonical path. A short name is an alias set by
//! the test. Every test has its own registry, so tests do not share state.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::windows_api::{
    FileIdentity, RootKey, WindowsApi, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
    FILE_ATTRIBUTE_DIRECTORY, MOVEFILE_DELAY_UNTIL_REBOOT, REG_MULTI_SZ, REG_SZ,
};

/// The registry path that the pending moves live in.
const SESSION_MANAGER: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager";
/// The value name of the pending moves.
const PENDING: &str = "PendingFileRenameOperations";

/// An open key of the fake registry.
/// The root, key path and value name of a value.
type ValueKey = (RootKey, String, String);

/// The registry type and bytes of a value.
type ValueData = (u32, Vec<u8>);

#[derive(Debug)]
pub struct FakeKey {
    root: RootKey,
    /// The normalized path.
    path: String,
}

/// The in-memory Windows calls.
#[derive(Default)]
pub struct FakeWindows {
    /// Keys, as (root, normalized path).
    keys: RefCell<BTreeSet<(RootKey, String)>>,
    /// Values, as (root, normalized key, normalized name) to (type, bytes).
    values: RefCell<BTreeMap<ValueKey, ValueData>>,
    /// Short names, as short path to long path.
    aliases: RefCell<BTreeMap<String, String>>,
    /// The identity of each canonical path that was opened.
    identities: RefCell<BTreeMap<String, u32>>,
}

/// The Windows registry is case-insensitive, and `\` and `/` are not used
/// alike in it. Keys are compared with this form.
fn normalize(path: &str) -> String {
    path.to_ascii_lowercase()
}

/// Makes `path` and its parents keys, as `RegKey::Create` does.
fn add_key_with_parents(keys: &mut BTreeSet<(RootKey, String)>, root: RootKey, path: &str) {
    let mut current = String::new();
    for part in path.split('\\').filter(|part| !part.is_empty()) {
        if !current.is_empty() {
            current.push('\\');
        }
        current.push_str(&normalize(part));
        keys.insert((root, current.clone()));
    }
}

/// `UTF-16LE` bytes of a string, with a terminating NUL.
fn reg_sz_bytes(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

/// Decodes a `REG_SZ` value: the UTF-16 units up to the first NUL.
fn reg_sz_string(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// The fake's own encoding of pending moves, for the value that `MoveFileEx`
/// adds to. It is independent of the port's codec.
fn pending_bytes(moves: &[(String, String)]) -> Vec<u8> {
    let mut units: Vec<u16> = Vec::new();
    for (from, to) in moves {
        units.extend(from.encode_utf16());
        units.push(0);
        units.extend(to.encode_utf16());
        units.push(0);
    }
    units.push(0);
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// Reads the pending moves that `pending_bytes` wrote.
fn read_pending(bytes: &[u8]) -> Vec<(String, String)> {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    // The pieces are the sources and destinations in turn, then the empty
    // piece after the final NUL.
    let mut strings: Vec<String> = units
        .split(|&unit| unit == 0)
        .map(String::from_utf16_lossy)
        .collect();
    strings.pop();
    strings
        .chunks(2)
        .filter_map(|pair| match pair {
            [from, to] => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect()
}

impl FakeWindows {
    /// Creates an empty registry and no files.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the key and its parents, as `RegKey(root, path, KEY_SET_VALUE)`
    /// does in the tests.
    pub fn create_key(&self, root: RootKey, path: &str) {
        add_key_with_parents(&mut self.keys.borrow_mut(), root, path);
    }

    /// Whether the key exists.
    pub fn key_exists(&self, root: RootKey, path: &str) -> bool {
        self.keys.borrow().contains(&(root, normalize(path)))
    }

    /// Writes a `REG_SZ` value, creating the key first. A `None` name is the
    /// default value.
    pub fn write_string(&self, root: RootKey, path: &str, name: Option<&str>, value: &str) {
        self.create_key(root, path);
        self.values.borrow_mut().insert(
            (root, normalize(path), normalize(name.unwrap_or(""))),
            (REG_SZ, reg_sz_bytes(value)),
        );
    }

    /// Whether the value exists. A `None` name is the default value.
    pub fn value_exists(&self, root: RootKey, path: &str, name: Option<&str>) -> bool {
        self.values
            .borrow()
            .contains_key(&(root, normalize(path), normalize(name.unwrap_or(""))))
    }

    /// Makes `short` the short name of the file `long`.
    pub fn set_short_name(&self, long: &str, short: &str) {
        self.aliases
            .borrow_mut()
            .insert(short.to_string(), long.to_string());
    }

    /// The pending moves in the session manager key, as the port reads them.
    pub fn pending_moves(&self) -> Vec<(String, String)> {
        let values = self.values.borrow();
        let key = (
            RootKey::LocalMachine,
            normalize(SESSION_MANAGER),
            normalize(PENDING),
        );
        match values.get(&key) {
            Some((_, bytes)) => read_pending(bytes),
            None => Vec::new(),
        }
    }

    /// The path that an alias or the path itself refers to.
    fn resolve(&self, path: &str) -> String {
        match self.aliases.borrow().get(path) {
            Some(long) => long.clone(),
            None => path.to_string(),
        }
    }
}

impl WindowsApi for FakeWindows {
    type Key = FakeKey;
    type File = FileIdentity;

    fn reg_open(&self, root: RootKey, path: &str, _access: u32) -> Result<FakeKey, u32> {
        let normalized = normalize(path);
        if self.keys.borrow().contains(&(root, normalized.clone())) {
            Ok(FakeKey {
                root,
                path: normalized,
            })
        } else {
            Err(ERROR_FILE_NOT_FOUND)
        }
    }

    fn reg_create(&self, root: RootKey, path: &str, _access: u32) -> Result<FakeKey, u32> {
        add_key_with_parents(&mut self.keys.borrow_mut(), root, path);
        Ok(FakeKey {
            root,
            path: normalize(path),
        })
    }

    fn reg_delete_subkey(&self, key: &FakeKey, name: &str) -> u32 {
        let target = if name.is_empty() {
            key.path.clone()
        } else {
            format!("{}\\{}", key.path, normalize(name))
        };
        let prefix = format!("{target}\\");
        let mut keys = self.keys.borrow_mut();
        let found = keys.contains(&(key.root, target.clone()));
        if !found {
            return ERROR_FILE_NOT_FOUND;
        }
        // The whole tree goes, as `SHDeleteKey` removes it.
        keys.retain(|(root, path)| {
            !(*root == key.root && (path == &target || path.starts_with(&prefix)))
        });
        self.values.borrow_mut().retain(|(root, path, _), _| {
            !(*root == key.root && (path == &target || path.starts_with(&prefix)))
        });
        ERROR_SUCCESS
    }

    fn reg_delete_value(&self, key: &FakeKey, value_name: Option<&str>) -> u32 {
        let name = normalize(value_name.unwrap_or(""));
        match self
            .values
            .borrow_mut()
            .remove(&(key.root, key.path.clone(), name))
        {
            Some(_) => ERROR_SUCCESS,
            None => ERROR_FILE_NOT_FOUND,
        }
    }

    fn reg_read_string(&self, key: &FakeKey, value_name: Option<&str>) -> Result<String, u32> {
        let name = normalize(value_name.unwrap_or(""));
        match self
            .values
            .borrow()
            .get(&(key.root, key.path.clone(), name))
        {
            Some((REG_SZ, bytes)) => Ok(reg_sz_string(bytes)),
            Some(_) => Err(ERROR_FILE_NOT_FOUND),
            None => Err(ERROR_FILE_NOT_FOUND),
        }
    }

    fn reg_query_value(&self, key: &FakeKey, value_name: &str) -> Result<(u32, Vec<u8>), u32> {
        match self
            .values
            .borrow()
            .get(&(key.root, key.path.clone(), normalize(value_name)))
        {
            Some((reg_type, bytes)) => Ok((*reg_type, bytes.clone())),
            None => Err(ERROR_FILE_NOT_FOUND),
        }
    }

    fn reg_write_value(&self, key: &FakeKey, value_name: &str, data: &[u8], reg_type: u32) -> u32 {
        self.values.borrow_mut().insert(
            (key.root, key.path.clone(), normalize(value_name)),
            (reg_type, data.to_vec()),
        );
        ERROR_SUCCESS
    }

    fn file_attributes(&self, path: &str) -> Result<u32, u32> {
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => Ok(FILE_ATTRIBUTE_DIRECTORY),
            Ok(_) => Ok(0x80),
            Err(_) => Err(ERROR_FILE_NOT_FOUND),
        }
    }

    fn move_file_ex_delete(&self, path: &str, flags: u32) -> bool {
        if fs::metadata(path).is_err() {
            return false;
        }
        if flags & MOVEFILE_DELAY_UNTIL_REBOOT != 0 {
            // The deletion is written to the pending moves, with no destination.
            self.create_key(RootKey::LocalMachine, SESSION_MANAGER);
            let mut moves = self.pending_moves();
            moves.push((path.to_string(), String::new()));
            self.values.borrow_mut().insert(
                (
                    RootKey::LocalMachine,
                    normalize(SESSION_MANAGER),
                    normalize(PENDING),
                ),
                (REG_MULTI_SZ, pending_bytes(&moves)),
            );
        }
        true
    }

    fn short_path_name(&self, path: &str) -> Option<String> {
        self.aliases
            .borrow()
            .iter()
            .find(|(_, long)| long.as_str() == path)
            .map(|(short, _)| short.clone())
    }

    fn compare_string_ignore_case(&self, a: &[u16], b: &[u16]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(&x, &y)| {
                let fold = |unit: u16| {
                    if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) {
                        unit + 32
                    } else {
                        unit
                    }
                };
                fold(x) == fold(y)
            })
    }

    fn open_file_for_info(&self, path: &str) -> Option<FileIdentity> {
        let target = self.resolve(path);
        let canonical: PathBuf = fs::canonicalize(Path::new(&target)).ok()?;
        let key = canonical.to_string_lossy().into_owned();
        let mut identities = self.identities.borrow_mut();
        let next = u32::try_from(identities.len())
            .unwrap_or(u32::MAX)
            .saturating_add(1);
        let index = *identities.entry(key).or_insert(next);
        Some(FileIdentity {
            volume_serial_number: 1,
            file_index_high: 0,
            file_index_low: index,
        })
    }

    fn file_info(&self, file: &FileIdentity) -> Option<FileIdentity> {
        Some(*file)
    }
}

/// A temporary directory that is removed when dropped.
pub struct TempDir {
    path: PathBuf,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

impl TempDir {
    /// Creates a new empty directory under the system temporary directory.
    pub fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "chrome-installer-s1-{}-{}-{}",
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::create_dir_all(&path);
        Self { path }
    }

    /// The directory, as a `&str`.
    pub fn path(&self) -> &str {
        self.path.to_str().unwrap_or("")
    }

    /// Removes the directory and its contents now. Returns whether it is gone.
    pub fn delete(&self) -> bool {
        let _ = fs::remove_dir_all(&self.path);
        !self.path.exists()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
