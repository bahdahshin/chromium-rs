// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Windows calls that the installer files make, as a trait that the caller
//! supplies. There is no Windows API in std, so the logic around these calls is
//! ported and the calls themselves are not.
//!
//! The error values are the Win32 codes, such as `ERROR_FILE_NOT_FOUND` (2),
//! because the ported code compares them.
//!
//! Paths and registry strings are `&str`, the form in which the ported code
//! holds them. Strings that are compared the way `CompareString` does are
//! UTF-16 code units, as they are in Windows.

/// `ERROR_SUCCESS`.
pub const ERROR_SUCCESS: u32 = 0;
/// `ERROR_FILE_NOT_FOUND`.
pub const ERROR_FILE_NOT_FOUND: u32 = 2;
/// `ERROR_PATH_NOT_FOUND`.
pub const ERROR_PATH_NOT_FOUND: u32 = 3;
/// `ERROR_DIR_NOT_EMPTY`.
pub const ERROR_DIR_NOT_EMPTY: u32 = 145;
/// `ERROR_MORE_DATA`.
pub const ERROR_MORE_DATA: u32 = 234;

/// `KEY_QUERY_VALUE`.
pub const KEY_QUERY_VALUE: u32 = 0x0001;
/// `KEY_SET_VALUE`.
pub const KEY_SET_VALUE: u32 = 0x0002;
/// `KEY_CREATE_SUB_KEY`.
pub const KEY_CREATE_SUB_KEY: u32 = 0x0004;
/// `DELETE`.
pub const DELETE: u32 = 0x0001_0000;
/// `KEY_WOW64_32KEY`.
pub const KEY_WOW64_32KEY: u32 = 0x0200;
/// `KEY_WOW64_64KEY`.
pub const KEY_WOW64_64KEY: u32 = 0x0100;

/// `REG_SZ`.
pub const REG_SZ: u32 = 1;
/// `REG_MULTI_SZ`.
pub const REG_MULTI_SZ: u32 = 7;

/// `FILE_ATTRIBUTE_DIRECTORY`.
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// `INVALID_FILE_ATTRIBUTES`.
pub const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

/// `MAX_PATH`.
pub const MAX_PATH: usize = 260;
/// `MOVEFILE_REPLACE_EXISTING`.
pub const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
/// `MOVEFILE_DELAY_UNTIL_REBOOT`.
pub const MOVEFILE_DELAY_UNTIL_REBOOT: u32 = 0x4;

/// The root keys that the installer uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RootKey {
    /// `HKEY_CURRENT_USER`.
    CurrentUser,
    /// `HKEY_LOCAL_MACHINE`.
    LocalMachine,
}

/// The identity of an open file, from `BY_HANDLE_FILE_INFORMATION`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileIdentity {
    /// `dwVolumeSerialNumber`.
    pub volume_serial_number: u32,
    /// `nFileIndexHigh`.
    pub file_index_high: u32,
    /// `nFileIndexLow`.
    pub file_index_low: u32,
}

/// The Windows calls. Each one returns what the C++ call returns, with the
/// error codes above.
pub trait WindowsApi {
    /// An open registry key. Dropping it closes the key, as `RegKey` does.
    type Key;

    /// An open file, as `base::File`. Dropping it closes the file.
    type File;

    /// `RegKey::Open(root, path, access)`. `Err` is the error code.
    fn reg_open(&self, root: RootKey, path: &str, access: u32) -> Result<Self::Key, u32>;

    /// `RegKey(root, path, access)` when `access` has a write right: the key
    /// is created if it does not exist, as `RegKey::Create` does. `Err` is the
    /// error code.
    fn reg_create(&self, root: RootKey, path: &str, access: u32) -> Result<Self::Key, u32>;

    /// `RegKey::DeleteKey(name)`. Returns the error code.
    fn reg_delete_subkey(&self, key: &Self::Key, name: &str) -> u32;

    /// `RegKey::DeleteValue(name)`. A `None` name is the default value.
    /// Returns the error code.
    fn reg_delete_value(&self, key: &Self::Key, value_name: Option<&str>) -> u32;

    /// `RegKey::ReadValue(name, &string)` for a `REG_SZ` value. A `None`
    /// name is the default value. `Err` is the error code.
    fn reg_read_string(&self, key: &Self::Key, value_name: Option<&str>) -> Result<String, u32>;

    /// `RegQueryValueEx` for the whole value: its type and its bytes. `Err`
    /// is the error code.
    fn reg_query_value(&self, key: &Self::Key, value_name: &str) -> Result<(u32, Vec<u8>), u32>;

    /// `RegKey::WriteValue(name, data, type)`. Returns the error code.
    fn reg_write_value(&self, key: &Self::Key, value_name: &str, data: &[u8], reg_type: u32)
        -> u32;

    /// `GetFileAttributes(path)`. `Err` is `GetLastError()`.
    fn file_attributes(&self, path: &str) -> Result<u32, u32>;

    /// `MoveFileEx(path, nullptr, flags)`: deletes the file or directory at
    /// the next reboot, for the given flags. Returns whether the call
    /// succeeded.
    fn move_file_ex_delete(&self, path: &str, flags: u32) -> bool;

    /// `GetShortPathName(path)`. `None` when the call fails, or when the
    /// result would be longer than `MAX_PATH`. The caller then uses the path
    /// itself, as the C++ code does.
    fn short_path_name(&self, path: &str) -> Option<String>;

    /// `CompareString(LOCALE_USER_DEFAULT, NORM_IGNORECASE, a, b) ==
    /// CSTR_EQUAL`.
    fn compare_string_ignore_case(&self, a: &[u16], b: &[u16]) -> bool;

    /// `base::File::Initialize(path, FLAG_OPEN | FLAG_WIN_SHARE_DELETE)`
    /// followed by `IsValid()`. `None` when the file does not open.
    fn open_file_for_info(&self, path: &str) -> Option<Self::File>;

    /// `GetFileInformationByHandle(file)`. `None` when the call fails.
    fn file_info(&self, file: &Self::File) -> Option<FileIdentity>;
}
