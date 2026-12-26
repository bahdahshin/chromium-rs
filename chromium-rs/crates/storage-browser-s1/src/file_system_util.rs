// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/common/file_system/file_system_util.{h,cc}`.
//!
//! The strings of the C++ `std::string` are bytes here, since they can hold any
//! bytes. A URL is ASCII, so a `String` that is made from a `GURL` spec or from
//! a percent-escaped string is exact.

use chromium_base::escape::{escape_path, unescape_binary_url_component, unescape_rule};
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use net_base_s2::net_errors::{
    ERR_ABORTED, ERR_ACCESS_DENIED, ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE,
    ERR_CONNECTION_ABORTED, ERR_FILE_EXISTS, ERR_FILE_NOT_FOUND, ERR_FILE_NO_SPACE,
    ERR_INSUFFICIENT_RESOURCES, ERR_INVALID_ARGUMENT, ERR_INVALID_HANDLE, ERR_INVALID_URL,
    ERR_OUT_OF_MEMORY, OK,
};
use sql_s1::database_identifier::get_identifier_from_gurl;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::file_path::FilePath;
use crate::file_system_types::{FileSystemType, WebFileSystemType};

/// `kPersistentDir`.
pub const PERSISTENT_DIR: &[u8] = b"/persistent";
/// `kTemporaryDir`.
pub const TEMPORARY_DIR: &[u8] = b"/temporary";
/// `kIsolatedDir`.
pub const ISOLATED_DIR: &[u8] = b"/isolated";
/// `kExternalDir`.
pub const EXTERNAL_DIR: &[u8] = b"/external";
/// `kTestDir`.
pub const TEST_DIR: &[u8] = b"/test";

/// `VirtualPath`: operations on the paths of a virtual file system. Use these
/// instead of the `FilePath` methods, which treat `:` and drive letters
/// specially on Windows.
pub struct VirtualPath;

impl VirtualPath {
    /// `VirtualPath::kRoot`.
    pub const ROOT: &'static [u8] = b"/";
    /// `VirtualPath::kSeparator`.
    pub const SEPARATOR: u8 = b'/';

    /// `VirtualPath::BaseName`: the last component. A path that is one
    /// separator is left alone, and the separators at the end are dropped.
    pub fn base_name(virtual_path: &FilePath) -> FilePath {
        let mut path = virtual_path.value().to_vec();
        // Keep everything after the final separator, but if the pathname is only
        // one character and it's a separator, leave it alone.
        while path.len() > 1 && path.last().is_some_and(|&b| b == Self::SEPARATOR) {
            path.pop();
        }
        if let Some(last_separator) = path.iter().rposition(|&b| b == Self::SEPARATOR) {
            if last_separator + 1 < path.len() {
                path.drain(..=last_separator);
            }
        }
        FilePath::from_bytes(path)
    }

    /// `VirtualPath::DirName`: the path without its last component. The parent
    /// of a path with no separator is `.`, and the parent of a root is the root.
    pub fn dir_name(virtual_path: &FilePath) -> FilePath {
        let mut path = virtual_path.value().to_vec();
        // The logic is that of `FilePath::DirName`, except that this version
        // never cares about `//` or drive letters.
        // Strip trailing separators.
        while path.len() > 1 && path.last().is_some_and(|&b| b == Self::SEPARATOR) {
            path.pop();
        }
        let Some(last_separator) = path.iter().rposition(|&b| b == Self::SEPARATOR) else {
            // The path is in the current directory.
            return FilePath::from_utf8_unsafe(".");
        };
        if last_separator == 0 {
            // The path is in the root directory.
            return FilePath::from_bytes(path.get(..1).unwrap_or_default().to_vec());
        }
        // The path is somewhere else, so trim the basename.
        path.truncate(last_separator);
        // Strip trailing separators.
        while path.len() > 1 && path.last().is_some_and(|&b| b == Self::SEPARATOR) {
            path.pop();
        }
        if path.is_empty() {
            return FilePath::from_utf8_unsafe(".");
        }
        FilePath::from_bytes(path)
    }

    /// `VirtualPath::GetComponents`: the components of the path. Empty components
    /// and `.` are dropped. It does not evaluate `..`.
    pub fn get_components(path: &FilePath) -> Vec<Vec<u8>> {
        let bytes = path.value();
        let mut components: Vec<Vec<u8>> = Vec::new();
        if bytes.is_empty() {
            return components;
        }
        let mut begin: usize = 0;
        let mut end: Option<usize> = Some(0);
        while begin < bytes.len() && end.is_some() {
            end = bytes
                .get(begin..)
                .and_then(|rest| rest.iter().position(|&b| b == Self::SEPARATOR))
                .map(|offset| begin + offset);
            let component = bytes
                .get(begin..end.unwrap_or(bytes.len()))
                .unwrap_or_default();
            if !component.is_empty() && component != b"." {
                components.push(component.to_vec());
            }
            begin = end.map_or(bytes.len(), |e| e + 1);
        }
        components
    }

    /// `VirtualPath::GetComponentsUTF8Unsafe`: the same components. The bytes
    /// are not checked as UTF-8.
    pub fn get_components_utf8_unsafe(path: &FilePath) -> Vec<Vec<u8>> {
        Self::get_components(path)
    }

    /// `VirtualPath::GetNormalizedFilePath`: the path, with a leading `/` if it
    /// has none. On POSIX the separators are already `/`.
    pub fn get_normalized_file_path(path: &FilePath) -> Vec<u8> {
        let normalized_path = path.value().to_vec();
        if Self::is_absolute(&normalized_path) {
            return normalized_path;
        }
        let mut result = Self::ROOT.to_vec();
        result.extend_from_slice(&normalized_path);
        result
    }

    /// `VirtualPath::IsAbsolute`: whether the path begins with `/`.
    pub fn is_absolute(path: &[u8]) -> bool {
        path.starts_with(Self::ROOT)
    }

    /// `VirtualPath::IsRootPath`: whether the path points to the root.
    pub fn is_root_path(path: &FilePath) -> bool {
        let components = Self::get_components(path);
        path.is_empty()
            || components.is_empty()
            || (components.len() == 1 && components.first().is_some_and(|c| c == Self::ROOT))
    }
}

/// `ParseFileSystemSchemeURL`: parses a `filesystem:` URL into its origin, its
/// type and its virtual path. The C++ `DCHECK` that the URL has an inner URL is
/// a `false` result here.
///
/// Example: for `filesystem:http://foo.com/temporary/foo/bar`, the origin is
/// `http://foo.com`, the type is `Temporary`, and the virtual path is `foo/bar`.
pub fn parse_file_system_scheme_url(
    url: &GURL,
    origin_url: Option<&mut GURL>,
    file_system_type: Option<&mut FileSystemType>,
    virtual_path: Option<&mut FilePath>,
) -> bool {
    let deps = Url::default();
    if !url.is_valid() || !url.scheme_is_file_system() {
        return false;
    }
    const VALID_TYPES: [(FileSystemType, &[u8]); 5] = [
        (FileSystemType::Persistent, PERSISTENT_DIR),
        (FileSystemType::Temporary, TEMPORARY_DIR),
        (FileSystemType::Isolated, ISOLATED_DIR),
        (FileSystemType::External, EXTERNAL_DIR),
        (FileSystemType::Test, TEST_DIR),
    ];
    // A path of the inner_url contains only mount type part (e.g. "/temporary").
    let Some(inner_url) = url.inner_url() else {
        return false;
    };
    let inner_path = inner_url.path();
    let Some(&(parsed_type, _)) = VALID_TYPES.iter().find(|(_, dir)| *dir == inner_path) else {
        return false;
    };

    let mut path = unescape_binary_url_component(url.path(), unescape_rule::NORMAL);
    // Ensure the path is relative.
    let start = path.iter().position(|&b| b != b'/').unwrap_or(path.len());
    path.drain(..start);
    let converted_path = FilePath::from_bytes(path);
    // All parent references should have been resolved in the renderer.
    if converted_path.references_parent() {
        return false;
    }
    if let Some(origin_url) = origin_url {
        *origin_url = url.deprecated_get_origin_as_url(&deps);
    }
    if let Some(file_system_type) = file_system_type {
        *file_system_type = parsed_type;
    }
    if let Some(virtual_path) = virtual_path {
        *virtual_path = converted_path
            .normalize_path_separators()
            .strip_trailing_separators();
    }
    true
}

/// `GetFileSystemRootURI`: the root URI of the file system of `origin_url` and
/// `file_system_type`. `file_system_type` must be a public type, so that the
/// URI can be given to the renderer. An internal type gives an empty URL, where
/// the C++ calls `NOTREACHED()`.
///
/// `origin_url` is an origin, such as `http://foo.com`, not a `filesystem:` URL.
/// For an isolated file system this is the common root, without the file system
/// ID.
pub fn get_file_system_root_uri(origin_url: &GURL, file_system_type: FileSystemType) -> GURL {
    debug_assert!(!origin_url.scheme_is_file_system());
    let dir: &[u8] = match file_system_type {
        FileSystemType::Temporary => b"temporary",
        FileSystemType::Persistent => b"persistent",
        FileSystemType::External => b"external",
        FileSystemType::Isolated => b"isolated",
        FileSystemType::Test => b"test",
        _ => return GURL::default(),
    };
    let empty_path = origin_url.get_with_empty_path();
    let mut url: Vec<u8> = b"filesystem:".to_vec();
    url.extend_from_slice(empty_path.spec());
    url.extend_from_slice(dir);
    url.push(b'/');
    GURL::from_bytes(&Url::default(), &url)
}

/// `GetFileSystemName`: the name of the file system of `origin_url` and `type`,
/// such as `http_www.example.host_80:Temporary`. The name is neither significant
/// nor a formal identifier.
pub fn get_file_system_name(origin_url: &GURL, file_system_type: FileSystemType) -> Vec<u8> {
    let mut name = get_identifier_from_gurl(origin_url);
    name.push(b':');
    name.extend_from_slice(get_file_system_type_string(file_system_type).as_bytes());
    name
}

/// `GetFileSystemTypeString`: the name of the type, such as `Temporary`.
pub fn get_file_system_type_string(file_system_type: FileSystemType) -> &'static str {
    match file_system_type {
        FileSystemType::Temporary => "Temporary",
        FileSystemType::Persistent => "Persistent",
        FileSystemType::Isolated => "Isolated",
        FileSystemType::External => "External",
        FileSystemType::Test => "Test",
        FileSystemType::Local => "Local",
        FileSystemType::Dragged => "Dragged",
        FileSystemType::LocalMedia => "LocalMedia",
        FileSystemType::DeviceMedia => "DeviceMedia",
        FileSystemType::Syncable | FileSystemType::SyncableForInternalSync => "Syncable",
        FileSystemType::LocalForPlatformApp => "LocalForPlatformApp",
        FileSystemType::Provided => "Provided",
        FileSystemType::DeviceMediaAsFileStorage => "DeviceMediaStorage",
        FileSystemType::ArcContent => "ArcContent",
        FileSystemType::ArcDocumentsProvider => "ArcDocumentsProvider",
        FileSystemType::DriveFs => "DriveFs",
        FileSystemType::SmbFs => "SmbFs",
        FileSystemType::FuseBox => "FuseBox",
        FileSystemType::InMemory => "InMemory",
        FileSystemType::Unknown => "Unknown",
    }
}

/// `FilePathToString`: the bytes of the path. On POSIX this is `value()`, and
/// it is not checked as UTF-8.
pub fn file_path_to_string(file_path: &FilePath) -> Vec<u8> {
    file_path.value().to_vec()
}

/// `StringToFilePath`: the path with these bytes. The inverse of
/// [`file_path_to_string`].
pub fn string_to_file_path(file_path_string: &[u8]) -> FilePath {
    FilePath::from_bytes(file_path_string.to_vec())
}

/// `GetFileSystemPublicType`: sets `file_system_type` to the public type that
/// corresponds to `type_string`. Returns false, and leaves `file_system_type`
/// as it was, if the string is not one of the four public names. The C++ calls
/// `NOTREACHED()` in that case.
pub fn get_file_system_public_type(
    type_string: &[u8],
    file_system_type: &mut WebFileSystemType,
) -> bool {
    let public_type = match type_string {
        b"Temporary" => WebFileSystemType::Temporary,
        b"Persistent" => WebFileSystemType::Persistent,
        b"Isolated" => WebFileSystemType::Isolated,
        b"External" => WebFileSystemType::External,
        _ => return false,
    };
    *file_system_type = public_type;
    true
}

/// `GetIsolatedFileSystemName`: the name of an isolated file system, for the
/// platform apps. It is `{origin}:Isolated_{filesystem_id}`.
pub fn get_isolated_file_system_name(origin_url: &GURL, filesystem_id: &[u8]) -> Vec<u8> {
    let mut name = get_file_system_name(origin_url, FileSystemType::Isolated);
    name.push(b'_');
    name.extend_from_slice(filesystem_id);
    name
}

/// Returns the first position of `needle` in `haystack`, as `std::string::find`.
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// `CrackIsolatedFileSystemName`: the file system ID from `filesystem_name`,
/// which has the form `{origin}:isolated_{filesystem_id}`. The match of
/// `Isolated` is not case sensitive. Returns false if the name is not of that
/// form, or has no ID. Like the C++, the ID is set before the empty check.
pub fn crack_isolated_file_system_name(
    filesystem_name: &[u8],
    filesystem_id: &mut Vec<u8>,
) -> bool {
    // The token is ":Isolated_", which is upper-cased for the comparison.
    let start_token: Vec<u8> = b":Isolated_".to_ascii_uppercase();
    // WebKit uses different case in its constant for isolated file system names,
    // so we do a case insensitive compare by converting both strings to
    // uppercase.
    let filesystem_name_upper = filesystem_name.to_ascii_uppercase();
    let Some(pos) = find_bytes(&filesystem_name_upper, &start_token) else {
        return false;
    };
    if pos == 0 {
        return false;
    }
    *filesystem_id = filesystem_name
        .get(pos + start_token.len()..)
        .unwrap_or_default()
        .to_vec();
    !filesystem_id.is_empty()
}

/// `ValidateIsolatedFileSystemId`: whether the ID is 32 upper-case hexadecimal
/// digits.
pub fn validate_isolated_file_system_id(filesystem_id: &[u8]) -> bool {
    const EXPECTED_FILE_SYSTEM_ID_SIZE: usize = 32;
    filesystem_id.len() == EXPECTED_FILE_SYSTEM_ID_SIZE
        && filesystem_id
            .iter()
            .all(|byte| b"ABCDEF0123456789".contains(byte))
}

/// `GetIsolatedFileSystemRootURIString`: the root URI of the isolated file
/// system `filesystem_id`. If `optional_root_name` is not empty, the URI is for
/// the folder in it. An ID or name that references the parent gives an empty
/// string.
pub fn get_isolated_file_system_root_uri_string(
    origin_url: &GURL,
    filesystem_id: &[u8],
    optional_root_name: &[u8],
) -> String {
    let mut root = spec_string(&get_file_system_root_uri(
        origin_url,
        FileSystemType::Isolated,
    ));
    if FilePath::from_bytes(filesystem_id.to_vec()).references_parent() {
        return String::new();
    }
    root.push_str(&escape_path(filesystem_id));
    root.push('/');
    if !optional_root_name.is_empty() {
        if FilePath::from_bytes(optional_root_name.to_vec()).references_parent() {
            return String::new();
        }
        root.push_str(&escape_path(optional_root_name));
        root.push('/');
    }
    root
}

/// `GetExternalFileSystemRootURIString`: the root URI of the external file
/// system `mount_name`. A name that references the parent gives an empty string.
pub fn get_external_file_system_root_uri_string(origin_url: &GURL, mount_name: &[u8]) -> String {
    let mut root = spec_string(&get_file_system_root_uri(
        origin_url,
        FileSystemType::External,
    ));
    if FilePath::from_bytes(mount_name.to_vec()).references_parent() {
        return String::new();
    }
    root.push_str(&escape_path(mount_name));
    root.push('/');
    root
}

/// The spec of a URL as a string. A spec is ASCII, so this is exact.
pub(crate) fn spec_string(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `NetErrorToFileError`: the file error of a net error. An error that has no
/// file error is `FILE_ERROR_FAILED`.
pub fn net_error_to_file_error(error: i32) -> FileError {
    match error {
        OK => FileError::OK,
        ERR_ADDRESS_IN_USE => FileError::IN_USE,
        ERR_FILE_EXISTS => FileError::EXISTS,
        ERR_FILE_NOT_FOUND => FileError::NOT_FOUND,
        ERR_ACCESS_DENIED => FileError::ACCESS_DENIED,
        ERR_INSUFFICIENT_RESOURCES => FileError::TOO_MANY_OPENED,
        ERR_OUT_OF_MEMORY => FileError::NO_MEMORY,
        ERR_FILE_NO_SPACE => FileError::NO_SPACE,
        ERR_INVALID_ARGUMENT | ERR_INVALID_HANDLE => FileError::INVALID_OPERATION,
        ERR_ABORTED | ERR_CONNECTION_ABORTED => FileError::ABORT,
        ERR_ADDRESS_INVALID | ERR_INVALID_URL => FileError::INVALID_URL,
        _ => FileError::FAILED,
    }
}

/// A `GURL` from its spec bytes, for the callers in this module.
pub(crate) fn gurl_from_bytes(spec: &[u8]) -> GURL {
    GURL::from_bytes(&Url::default(), spec)
}
