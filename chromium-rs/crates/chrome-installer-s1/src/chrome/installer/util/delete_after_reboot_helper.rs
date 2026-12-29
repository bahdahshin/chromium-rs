// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/util/delete_after_reboot_helper.h` and `.cc`.
//!
//! Files that cannot be deleted now are scheduled for deletion at the next
//! reboot. The schedule is kept in the `PendingFileRenameOperations` value of
//! the session manager key, as a `REG_MULTI_SZ`. The registry, `MoveFileEx`
//! and `GetShortPathName` go through [`WindowsApi`].
//!
//! The strings of a `REG_MULTI_SZ` are UTF-16. A value with an unpaired
//! surrogate is rejected with `E_INVALIDARG`, because paths are `String`s here.

use std::path::Path;

use crate::windows_api::{
    RootKey, WindowsApi, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, FILE_ATTRIBUTE_DIRECTORY,
    KEY_CREATE_SUB_KEY, KEY_QUERY_VALUE, KEY_SET_VALUE, MOVEFILE_DELAY_UNTIL_REBOOT,
    MOVEFILE_REPLACE_EXISTING, REG_MULTI_SZ,
};

/// `kSessionManagerKey`.
pub const SESSION_MANAGER_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager";
/// `kPendingFileRenameOps`.
pub const PENDING_FILE_RENAME_OPS: &str = "PendingFileRenameOperations";

/// `PendingMove`: a source path and a destination path. An empty destination
/// deletes the source at the reboot.
pub type PendingMove = (String, String);

/// `HRESULT`.
pub type Hresult = u32;
/// `S_OK`.
pub const S_OK: Hresult = 0;
/// `E_INVALIDARG`.
pub const E_INVALIDARG: Hresult = 0x8007_0057;
/// `E_UNEXPECTED`.
pub const E_UNEXPECTED: Hresult = 0x8000_FFFF;

/// `HRESULT_FROM_WIN32(code)`.
fn hresult_from_win32(code: u32) -> Hresult {
    if code == 0 {
        S_OK
    } else {
        (code & 0xFFFF) | 0x8007_0000
    }
}

/// `IsSafeDirectoryNameForDeletion`. The name is checked up to its first NUL,
/// as `c_str()` would read it. A name with `..` in it, or with a colon that is
/// not followed by a normal character, is not safe.
fn is_safe_directory_name_for_deletion(dir_name: &str) -> bool {
    if dir_name.is_empty() {
        return false;
    }

    let bytes: Vec<u8> = dir_name.bytes().take_while(|&c| c != 0).collect();
    let mut ok = false;
    for (i, &c) in bytes.iter().enumerate() {
        if c != b'\\' && c != b'/' && c != b':' && c != b'.' {
            ok = true;
        }
        if c == b'.' && i > 0 && bytes.get(i - 1) == Some(&b'.') {
            return false;
        }
        if c == b':' {
            ok = false;
        }
    }
    ok
}

/// `DirectoryExists(path)`: the attributes are readable and mark a directory.
fn directory_exists(api: &impl WindowsApi, path: &str) -> bool {
    matches!(api.file_attributes(path), Ok(attributes) if attributes & FILE_ATTRIBUTE_DIRECTORY != 0)
}

/// `ScheduleFileSystemEntityForDeletion(path)`: schedules one file or empty
/// directory for deletion at the reboot. An existing file is replaced.
///
/// The C++ code in debug builds also opens the file to log whether it is in
/// use. That is left out, as it only logs.
pub fn schedule_file_system_entity_for_deletion(api: &impl WindowsApi, path: &str) -> bool {
    if api.file_attributes(path).is_err() {
        // The file does not exist, or its attributes cannot be read.
        return false;
    }

    let mut flags = MOVEFILE_DELAY_UNTIL_REBOOT;
    if !directory_exists(api, path) {
        flags |= MOVEFILE_REPLACE_EXISTING;
    }

    api.move_file_ex_delete(path, flags)
}

/// `ScheduleDirectoryForDeletion(dir_name)`: schedules the files and
/// subdirectories of a directory, then the directory itself. A missing
/// directory counts as scheduled. A name that is not UTF-8 cannot be
/// scheduled, and that fails.
pub fn schedule_directory_for_deletion(api: &impl WindowsApi, dir_name: &str) -> bool {
    if !is_safe_directory_name_for_deletion(dir_name) {
        return false;
    }

    let dir_attributes = match api.file_attributes(dir_name) {
        Ok(attributes) => attributes,
        // Ok if the directory is missing.
        Err(ERROR_FILE_NOT_FOUND) => return true,
        Err(_) => return false,
    };
    if dir_attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return false;
    }

    // The files first.
    for entry in directory_entries(dir_name) {
        let Some((path, is_dir)) = entry else {
            return false;
        };
        if !is_dir && !schedule_file_system_entity_for_deletion(api, &path) {
            return false;
        }
    }

    // Then the subdirectories, each with its own contents.
    for entry in directory_entries(dir_name) {
        let Some((path, is_dir)) = entry else {
            return false;
        };
        if is_dir && !schedule_directory_for_deletion(api, &path) {
            return false;
        }
    }

    // A failure to schedule the directory itself is only logged in C++.
    let _ = schedule_file_system_entity_for_deletion(api, dir_name);
    true
}

/// The entries of a directory that the C++ `FileEnumerator` lists without
/// recursion: each is `(path, is_directory)`. An entry whose name is not UTF-8
/// is `None`. A directory that cannot be read has no entries, as with the C++
/// enumerator.
fn directory_entries(dir_name: &str) -> Vec<Option<(String, bool)>> {
    let Ok(read_dir) = std::fs::read_dir(Path::new(dir_name)) else {
        return Vec::new();
    };
    read_dir
        .flatten()
        .map(|entry| {
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            entry.path().to_str().map(|path| (path.to_string(), is_dir))
        })
        .collect()
}

/// `MultiSZBytesToStringArray(buffer, byte_count, value)`. The bytes are read
/// as UTF-16LE units, and an odd last byte is ignored. The value is a list of
/// pairs, each a source and a destination, and it must end with two NULs.
pub fn multi_sz_bytes_to_string_array(buffer: &[u8]) -> Result<Vec<PendingMove>, Hresult> {
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes(pair.try_into().unwrap_or([0, 0])))
        .collect();
    let data_len = units.len();
    let mut value = Vec::new();

    if data_len > 1 {
        if units.last() != Some(&0) || units.get(data_len - 2) != Some(&0) {
            return Err(E_INVALIDARG);
        }

        let mut pos = 0;
        while pos < data_len {
            let (str_from, next) = read_nul_terminated(&units, pos)?;
            pos = next;
            if pos < data_len {
                let (str_to, next) = read_nul_terminated(&units, pos)?;
                pos = next;
                value.push((str_from, str_to));
            }
        }
    }
    Ok(value)
}

/// Reads the NUL-terminated string at `pos`. Returns the string and the
/// position after its NUL.
fn read_nul_terminated(units: &[u16], pos: usize) -> Result<(String, usize), Hresult> {
    let rest = units.get(pos..).unwrap_or(&[]);
    let length = rest
        .iter()
        .position(|&unit| unit == 0)
        .ok_or(E_INVALIDARG)?;
    let text = String::from_utf16(rest.get(..length).unwrap_or(&[])).map_err(|_| E_INVALIDARG)?;
    Ok((text, pos + length + 1))
}

/// `StringArrayToMultiSZBytes(strings, buffer)`. Each pair is written as its
/// source and its destination, each followed by a NUL, and a final NUL ends
/// the value. An empty list gives an empty buffer.
pub fn string_array_to_multi_sz_bytes(strings: &[PendingMove]) -> Vec<u8> {
    if strings.is_empty() {
        return Vec::new();
    }

    let mut units: Vec<u16> = Vec::new();
    for (from, to) in strings {
        units.extend(from.encode_utf16());
        units.push(0);
        units.extend(to.encode_utf16());
        units.push(0);
    }
    units.push(0);

    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// `GetShortPathName(path)`. When the short name cannot be had, the path is
/// returned as it is.
pub fn get_short_path_name(api: &impl WindowsApi, path: &str) -> String {
    api.short_path_name(path)
        .unwrap_or_else(|| path.to_string())
}

/// `GetPendingMovesValue(pending_moves)`. A missing key or value gives
/// `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)`.
///
/// The C++ code reads the value with two `RegQueryValueEx` calls. Here the
/// value is read in one call. A value with no bytes is the case where the
/// first C++ call succeeds, and then the result is `S_OK` with no moves.
pub fn get_pending_moves_value(api: &impl WindowsApi) -> Result<Vec<PendingMove>, Hresult> {
    let key = api
        .reg_open(RootKey::LocalMachine, SESSION_MANAGER_KEY, KEY_QUERY_VALUE)
        .map_err(|_| hresult_from_win32(ERROR_FILE_NOT_FOUND))?;

    let (reg_type, data) = match api.reg_query_value(&key, PENDING_FILE_RENAME_OPS) {
        Err(error) => return Err(hresult_from_win32(error)),
        Ok((_, data)) if data.is_empty() => return Ok(Vec::new()),
        Ok(value) => value,
    };
    if reg_type != REG_MULTI_SZ {
        return Err(E_UNEXPECTED);
    }
    if data.len() % 2 != 0 {
        return Err(E_UNEXPECTED);
    }
    multi_sz_bytes_to_string_array(&data)
}

/// `MatchPendingDeletePath(short_form_needle, reg_path)`: whether the pending
/// move `reg_path` is for the path `short_form_needle`. A `*` and a digit
/// before the path, and the `\??\` prefix, are removed first. The comparison
/// is case-insensitive, on the first characters of the needle's length.
pub fn match_pending_delete_path(
    api: &impl WindowsApi,
    short_form_needle: &str,
    reg_path: &str,
) -> bool {
    let mut match_path = reg_path;
    let bytes = match_path.as_bytes();
    if bytes.len() >= 2
        && bytes.first() == Some(&b'*')
        && bytes.get(1).is_some_and(u8::is_ascii_digit)
    {
        match_path = match_path.get(2..).unwrap_or("");
    }

    const NT_PREFIX: &str = "\\??\\";
    if let Some(rest) = match_path.strip_prefix(NT_PREFIX) {
        match_path = rest;
    }

    let short_match_path = get_short_path_name(api, match_path);
    let needle: Vec<u16> = short_form_needle.encode_utf16().collect();
    let short_match: Vec<u16> = short_match_path.encode_utf16().collect();
    if short_match.len() < needle.len() {
        return false;
    }
    let prefix = short_match.get(..needle.len()).unwrap_or(&[]);
    api.compare_string_ignore_case(prefix, &needle)
}

/// `RemoveFromMovesPendingReboot(directory)`: removes the pending moves of
/// `directory` and its contents from the schedule.
pub fn remove_from_moves_pending_reboot(api: &impl WindowsApi, directory: &str) -> bool {
    let pending_moves = match get_pending_moves_value(api) {
        Ok(pending_moves) => pending_moves,
        Err(hr) if hr == hresult_from_win32(ERROR_FILE_NOT_FOUND) => return true,
        Err(_) => return false,
    };

    let short_directory = get_short_path_name(api, directory);

    let mut strings_to_keep: Vec<PendingMove> = Vec::new();
    for pending_move in &pending_moves {
        if !match_pending_delete_path(api, &short_directory, &pending_move.0) {
            strings_to_keep.push(pending_move.clone());
        }
    }

    if strings_to_keep.len() == pending_moves.len() {
        return true;
    }

    // The C++ `RegKey` constructor creates the key when the access is for writing.
    let session_manager_key = match api.reg_create(
        RootKey::LocalMachine,
        SESSION_MANAGER_KEY,
        KEY_CREATE_SUB_KEY | KEY_SET_VALUE,
    ) {
        Ok(key) => key,
        // "Failed to open session manager key for writing."
        Err(_) => return false,
    };

    if strings_to_keep.len() <= 1 {
        return api.reg_delete_value(&session_manager_key, Some(PENDING_FILE_RENAME_OPS))
            == ERROR_SUCCESS;
    }

    let buffer = string_array_to_multi_sz_bytes(&strings_to_keep);
    if buffer.is_empty() {
        return false;
    }
    api.reg_write_value(
        &session_manager_key,
        PENDING_FILE_RENAME_OPS,
        &buffer,
        REG_MULTI_SZ,
    ) == ERROR_SUCCESS
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::test_support::{FakeWindows, TempDir};

    /// The UTF-16LE bytes of a string that holds NULs.
    fn wide_bytes(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect()
    }

    #[test]
    fn test_string_list_to_multi_sz_conversions() {
        // (name, bytes, number of pairs)
        let tests: [(&str, Vec<u8>, usize); 3] = [
            ("basic", wide_bytes("foo\0bar\0fee\0bee\0boo\0bong\0\0"), 3),
            ("empty", wide_bytes("\0\0"), 1),
            ("deletes", wide_bytes("foo\0\0bar\0\0bizz\0\0"), 3),
        ];

        for (name, bytes, count) in tests {
            let string_list = multi_sz_bytes_to_string_array(&bytes);
            assert!(string_list.is_ok(), "{name}");
            let string_list = string_list.unwrap_or_default();
            assert_eq!(count, string_list.len(), "{name}");
            let buffer = string_array_to_multi_sz_bytes(&string_list);
            assert!(buffer.len() >= bytes.len(), "{name}");
            assert_eq!(
                bytes.as_slice(),
                buffer.get(..bytes.len()).unwrap_or(&[]),
                "{name}"
            );
        }

        // The C++ test has an odd byte count and an unterminated value.
        let malformed = multi_sz_bytes_to_string_array(b"oddnumb\0\0");
        assert_eq!(malformed, Err(E_INVALIDARG));
    }

    /// Makes a directory with a file, and a subdirectory with a file.
    struct Fixture {
        root: TempDir,
        temp_dir: String,
        temp_file: String,
        temp_subdir: String,
        temp_subdir_file: String,
    }

    impl Fixture {
        fn new() -> Self {
            let root = TempDir::new();
            let temp_dir = Path::new(root.path()).join("dir");
            let temp_subdir = temp_dir.join("subdir");
            let temp_file = temp_dir.join("file.txt");
            let temp_subdir_file = temp_subdir.join("subfile.txt");
            let _ = std::fs::create_dir_all(&temp_subdir);
            let _ = std::fs::write(&temp_file, b"x");
            let _ = std::fs::write(&temp_subdir_file, b"y");
            Self {
                root,
                temp_dir: path_string(&temp_dir),
                temp_file: path_string(&temp_file),
                temp_subdir: path_string(&temp_subdir),
                temp_subdir_file: path_string(&temp_subdir_file),
            }
        }
    }

    fn path_string(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    /// Checks the scheduled deletes: the file, the file in the subdirectory,
    /// the subdirectory and the directory, in that order.
    fn check_scheduled_order(api: &FakeWindows, fixture: &Fixture, pending: &[PendingMove]) {
        let short_temp_file = get_short_path_name(api, &fixture.temp_file);
        let Some(first) = pending.iter().position(|pending_move| {
            match_pending_delete_path(api, &short_temp_file, &pending_move.0)
        }) else {
            panic!("the file is not scheduled");
        };
        let expected = [
            &fixture.temp_file,
            &fixture.temp_subdir_file,
            &fixture.temp_subdir,
            &fixture.temp_dir,
        ];
        for (offset, expected_path) in expected.iter().enumerate() {
            let short = get_short_path_name(api, expected_path);
            let entry = pending.get(first + offset);
            assert!(
                entry.is_some(),
                "missing scheduled delete for {expected_path}"
            );
            if let Some(entry) = entry {
                assert!(
                    match_pending_delete_path(api, &short, &entry.0),
                    "{expected_path}"
                );
            }
        }
    }

    #[test]
    fn test_file_delete_schedule_and_unschedule() {
        let api = FakeWindows::new();
        let fixture = Fixture::new();

        assert!(schedule_directory_for_deletion(&api, &fixture.temp_dir));

        let pending = get_pending_moves_value(&api);
        assert!(pending.is_ok());
        let pending = pending.unwrap_or_default();
        assert!(pending.len() > 3);
        check_scheduled_order(&api, &fixture, &pending);

        // The pending deletes of the directory can be removed.
        assert!(remove_from_moves_pending_reboot(&api, &fixture.temp_dir));
        match get_pending_moves_value(&api) {
            Ok(moves) => assert!(moves.is_empty()),
            Err(hr) => assert_eq!(hr, hresult_from_win32(ERROR_FILE_NOT_FOUND)),
        }
        let short_temp_file = get_short_path_name(&api, &fixture.temp_file);
        for pending_move in api.pending_moves() {
            assert!(!match_pending_delete_path(
                &api,
                &short_temp_file,
                &pending_move.0
            ));
        }
        drop(fixture.root);
    }

    #[test]
    fn test_file_delete_scheduling_with_actual_deletes() {
        let api = FakeWindows::new();
        let fixture = Fixture::new();

        let initial = get_pending_moves_value(&api).unwrap_or_default();

        assert!(schedule_directory_for_deletion(&api, &fixture.temp_dir));

        let pending = get_pending_moves_value(&api);
        assert!(pending.is_ok());
        let pending = pending.unwrap_or_default();
        assert!(pending.len() > 3);
        check_scheduled_order(&api, &fixture, &pending);

        // Delete the directory now, as the C++ test does.
        let _ = std::fs::remove_dir_all(&fixture.temp_dir);

        assert!(remove_from_moves_pending_reboot(&api, &fixture.temp_dir));
        let after = get_pending_moves_value(&api).unwrap_or_default();
        assert_eq!(initial.len(), after.len());
        let short_temp_file = get_short_path_name(&api, &fixture.temp_file);
        for pending_move in &after {
            assert!(!match_pending_delete_path(
                &api,
                &short_temp_file,
                &pending_move.0
            ));
        }
    }
}
