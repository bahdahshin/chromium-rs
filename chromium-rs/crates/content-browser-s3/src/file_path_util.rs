// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/file_path_util.{h,cc}`: the names of the
//! files and directories that IndexedDB uses on disk.
//!
//! `base::FilePath` is [`net_base_s6::file_path::FilePath`], which has only the
//! bytes and a few accessors. The path operations that this file needs are in
//! [`PathExt`]. The operations that the C++ code gets from the operating system
//! or from other components are traits or parameters here:
//!
//! - `base32_encode` from `components_autofill_s13::base32` needs a
//!   [`Base32Rs`] encoder, and SHA-256 needs a [`Primitives`].
//! - `GetMaximumPathComponentLength` is [`PathComponentLimit`].
//! - `base::FileEnumerator` is [`DirectoryLister`].
//!
//! The C++ `DPLOG(WARNING)` and the `FILE_PATH_LITERAL` wide-string forms are
//! not kept, because on POSIX a path is bytes.

use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;
use components_autofill_s13::base32::{base32_decode, base32_encode, Base32EncodePolicy, Base32Rs};
use components_services_s1::storage::buckets::bucket_locator::BucketLocator;
use crypto_s1::hash::{digest_size_for_hash_kind, sha256, HashKind};
use crypto_s1::primitives::Primitives;
use net_base_s6::file_path::FilePath;
use url_s2::url_util::UrlFunctions;

/// `kLevelDBExtension`.
pub const LEVEL_DB_EXTENSION: &str = ".leveldb";
/// `kIndexedDBExtension`.
pub const INDEXED_DB_EXTENSION: &str = ".indexeddb";
/// `kIndexedDBFile`.
pub const INDEXED_DB_FILE: &str = "indexeddb";

/// The extension of the blob store file. It is not in the header.
const BLOB_EXTENSION: &str = ".blob";
/// The file name of the database whose name is empty.
const SQLITE_EMPTY_DATABASE_NAME_FILE_NAME: &str = "0";
/// The limit of a file name when the query gives no answer (`limit < 0`) on
/// Linux. The C++ code uses it when `BUILDFLAG(IS_CHROMEOS)` is false.
pub const LINUX_UNKNOWN_PATH_COMPONENT_LIMIT: usize = 255;

/// The limit of a file name when the query gives no answer (`limit < 0`) on
/// ChromeOS, where `BUILDFLAG(IS_CHROMEOS)` is true.
pub const CHROMEOS_UNKNOWN_PATH_COMPONENT_LIMIT: usize = 143;

/// `FilePath::StripTrailingSeparatorsInternal()` on a POSIX path: the trailing
/// separators go, but a path that is only the root keeps its separator.
fn strip_trailing_separators(value: &[u8]) -> &[u8] {
    let mut end = value.len();
    while end > 1 && value[end - 1] == b'/' {
        end -= 1;
    }
    &value[..end]
}

/// `IsEmptyOrSpecialCase`: the empty name, `.` and `..`.
fn is_empty_or_special_case(name: &[u8]) -> bool {
    name.is_empty() || name == b"." || name == b".."
}

/// The path operations of `base::FilePath` that this file uses, on the bytes
/// of a POSIX path.
pub trait PathExt {
    /// `FilePath::AppendASCII`: the path with `component` after a separator.
    fn append_ascii(&self, component: &str) -> FilePath;
    /// `FilePath::Append` for bytes, such as the identifier of an origin.
    fn append_bytes(&self, component: &[u8]) -> FilePath;
    /// `FilePath::AddExtension`. The path is empty when its base name is empty,
    /// `.` or `..`. An empty extension, or `.`, gives the path back. A dot is
    /// added before an extension that does not start with one.
    fn add_extension(&self, extension: &str) -> FilePath;
    /// `FilePath::BaseName`: the part after the last separator, with the
    /// trailing separators left out.
    fn base_name(&self) -> FilePath;
    /// `FilePath::DirName`: the part before the last separator, with the
    /// separators that end it left out, or `.`.
    fn dir_name(&self) -> FilePath;
    /// `FilePath::IsAbsolute`.
    fn is_absolute(&self) -> bool;
}

impl PathExt for FilePath {
    fn append_ascii(&self, component: &str) -> FilePath {
        self.append_bytes(component.as_bytes())
    }

    fn append_bytes(&self, component: &[u8]) -> FilePath {
        // The component ends at its first NUL, as `FilePath::Append` cuts it.
        let component = component.split(|&b| b == 0).next().unwrap_or_default();
        // Appending to `.` gives the component alone.
        if self.value() == b"." && !component.is_empty() {
            return FilePath::new(component.to_vec());
        }
        let mut out = strip_trailing_separators(self.value()).to_vec();
        // No separator goes after an empty path, or before an empty component.
        if !component.is_empty() && !out.is_empty() && out.last() != Some(&b'/') {
            out.push(b'/');
        }
        out.extend_from_slice(component);
        FilePath::new(out)
    }

    fn add_extension(&self, extension: &str) -> FilePath {
        if is_empty_or_special_case(self.base_name().value()) {
            return FilePath::default();
        }
        // An empty extension, or `.`, gives the path back.
        if extension.is_empty() || extension == "." {
            return self.clone();
        }
        let extension = extension.as_bytes();
        let value = self.value();
        let needs_separator =
            extension[0] != b'.' && !value.is_empty() && value.last() != Some(&b'.');
        let mut out = value.to_vec();
        if needs_separator {
            out.push(b'.');
        }
        out.extend_from_slice(extension);
        FilePath::new(out)
    }

    fn base_name(&self) -> FilePath {
        let stripped = strip_trailing_separators(self.value());
        let start = match stripped.iter().rposition(|&b| b == b'/') {
            Some(i) if i + 1 < stripped.len() => i + 1,
            _ => 0,
        };
        FilePath::new(stripped[start..].to_vec())
    }

    fn dir_name(&self) -> FilePath {
        let stripped = strip_trailing_separators(self.value());
        match stripped.iter().rposition(|&b| b == b'/') {
            None => FilePath::new(b".".to_vec()),
            Some(i) => FilePath::new(strip_trailing_separators(&stripped[..=i]).to_vec()),
        }
    }

    fn is_absolute(&self) -> bool {
        self.value().first() == Some(&b'/')
    }
}

/// `GetMaximumPathComponentLength`, which asks the file system how long a
/// file name in `directory` may be. A negative answer means that the limit is
/// unknown.
pub trait PathComponentLimit {
    fn maximum_path_component_length(&self, directory: &FilePath) -> i32;
}

/// `base::FileEnumerator` with `FILES` and no recursion: the files of
/// `directory`, each as the path of the file in that directory.
pub trait DirectoryLister {
    fn list_files(&self, directory: &FilePath) -> Vec<FilePath>;
}

/// The real file system. The standard library has no
/// `GetMaximumPathComponentLength`, so the limit is unknown here and
/// [`is_path_too_long`] uses its default.
pub struct StdFileSystem;

impl PathComponentLimit for StdFileSystem {
    fn maximum_path_component_length(&self, _directory: &FilePath) -> i32 {
        -1
    }
}

impl DirectoryLister for StdFileSystem {
    fn list_files(&self, directory: &FilePath) -> Vec<FilePath> {
        let Ok(path) = std::str::from_utf8(directory.value()) else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(path) else {
            return Vec::new();
        };
        let mut files = Vec::new();
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                files.push(FilePath::new(
                    directory
                        .append_bytes(entry.file_name().as_encoded_bytes())
                        .value()
                        .to_vec(),
                ));
            }
        }
        files
    }
}

/// `ShouldUseLegacyFilePath`: the default bucket of a first-party context keeps
/// the file names of the origin. `IsFirstPartyContext()` is read from the
/// ancestor chain bit, which is the only field it depends on.
pub fn should_use_legacy_file_path(bucket_locator: &BucketLocator) -> bool {
    is_first_party_context(&bucket_locator.storage_key) && bucket_locator.is_default
}

/// `blink::StorageKey::IsFirstPartyContext()`, on the mojom fields.
fn is_first_party_context(key: &StorageKey) -> bool {
    key.ancestor_chain_bit == AncestorChainBit::kSameSite
}

/// The identifier of the origin of `bucket_locator`, as the legacy file names
/// use it.
fn origin_identifier<D: UrlFunctions>(deps: &D, bucket_locator: &BucketLocator) -> Vec<u8> {
    let origin = storage_browser_s1::storage_key::origin_of(&bucket_locator.storage_key);
    sql_s1::database_identifier::get_identifier_from_origin(deps, &origin)
}

/// `GetBlobStoreFileName`.
pub fn get_blob_store_file_name<D: UrlFunctions>(
    deps: &D,
    bucket_locator: &BucketLocator,
) -> FilePath {
    if should_use_legacy_file_path(bucket_locator) {
        // First-party blob files, for legacy reasons, are stored at:
        // {{first_party_data_path}}/{{serialized_origin}}.indexeddb.blob
        return FilePath::default()
            .append_bytes(&origin_identifier(deps, bucket_locator))
            .add_extension(INDEXED_DB_EXTENSION)
            .add_extension(BLOB_EXTENSION);
    }
    // Third-party blob files are stored at:
    // {{third_party_data_path}}/{{bucket_id}}/IndexedDB/indexeddb.blob
    FilePath::new(INDEXED_DB_FILE.as_bytes().to_vec()).add_extension(BLOB_EXTENSION)
}

/// `GetLevelDBFileName`.
pub fn get_level_db_file_name<D: UrlFunctions>(
    deps: &D,
    bucket_locator: &BucketLocator,
) -> FilePath {
    if should_use_legacy_file_path(bucket_locator) {
        // First-party leveldb files, for legacy reasons, are stored at:
        // {{first_party_data_path}}/{{serialized_origin}}.indexeddb.leveldb
        return FilePath::default()
            .append_bytes(&origin_identifier(deps, bucket_locator))
            .add_extension(INDEXED_DB_EXTENSION)
            .add_extension(LEVEL_DB_EXTENSION);
    }
    // Third-party leveldb files are stored at:
    // {{third_party_data_path}}/{{bucket_id}}/IndexedDB/indexeddb.leveldb
    FilePath::new(INDEXED_DB_FILE.as_bytes().to_vec()).add_extension(LEVEL_DB_EXTENSION)
}

/// `GetBlobDirectoryName`: the directory of the blobs of a database, named by
/// its id in hexadecimal.
pub fn get_blob_directory_name(path_base: &FilePath, database_id: i64) -> FilePath {
    path_base.append_ascii(&format!("{:x}", database_id as u64))
}

/// `GetBlobDirectoryNameForKey`: the directory of a blob, which is named by
/// the second byte of its number.
pub fn get_blob_directory_name_for_key(
    path_base: &FilePath,
    database_id: i64,
    blob_number: i64,
) -> FilePath {
    let path = get_blob_directory_name(path_base, database_id);
    path.append_ascii(&format!(
        "{:02x}",
        (blob_number & 0x0000_0000_0000_ff00) >> 8
    ))
}

/// `GetBlobFileNameForKey`.
pub fn get_blob_file_name_for_key(
    path_base: &FilePath,
    database_id: i64,
    blob_number: i64,
) -> FilePath {
    get_blob_directory_name_for_key(path_base, database_id, blob_number)
        .append_ascii(&format!("{:x}", blob_number as u64))
}

/// `IsPathTooLong`: the base name of `path` is longer than the file system
/// allows in its directory. When the limit is unknown, `unknown_limit` is used:
/// [`LINUX_UNKNOWN_PATH_COMPONENT_LIMIT`] on Linux, and
/// [`CHROMEOS_UNKNOWN_PATH_COMPONENT_LIMIT`] on ChromeOS.
pub fn is_path_too_long(
    limits: &dyn PathComponentLimit,
    path: &FilePath,
    unknown_limit: usize,
) -> bool {
    let limit = match usize::try_from(limits.maximum_path_component_length(&path.dir_name())) {
        Ok(limit) => limit,
        Err(_) => unknown_limit,
    };
    path.base_name().value().len() > limit
}

/// `GetSqliteDbDirectory`: the directory of the SQLite databases of a bucket.
/// The legacy first-party default bucket gets a directory of its origin. Any
/// other bucket has its databases in its own base path, so the path is empty.
pub fn get_sqlite_db_directory<D: UrlFunctions>(
    deps: &D,
    bucket_locator: &BucketLocator,
) -> FilePath {
    if should_use_legacy_file_path(bucket_locator) {
        // All sites share a single data path for their default bucket. Append a
        // directory for this specific site.
        return FilePath::default().append_bytes(&origin_identifier(deps, bucket_locator));
    }
    // The base data path is already specific to the site and bucket. The SQLite
    // DB will be stored within it.
    FilePath::default()
}

/// `DatabaseNameToFileName`. The name is hashed with SHA-256 over its UTF-16
/// code units, in little-endian order, and the digest is encoded with base32
/// without padding. Base32 has no characters that differ by case, so the file
/// name is valid on case-insensitive file systems too. The empty name is `0`.
pub fn database_name_to_file_name<B: Base32Rs>(
    primitives: &dyn Primitives,
    rs: &B,
    db_name: &[u16],
) -> FilePath {
    if db_name.is_empty() {
        return FilePath::new(SQLITE_EMPTY_DATABASE_NAME_FILE_NAME.as_bytes().to_vec());
    }
    let bytes: Vec<u8> = db_name.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let digest = sha256(primitives, &bytes);
    let name = base32_encode(rs, &digest, Base32EncodePolicy::OmitPadding);
    FilePath::new(name.into_bytes())
}

/// `IsDatabaseFile`: the name is `0`, or it is the base32 of a SHA-256 digest.
/// Any other file, such as the `-wal` file of SQLite, is not a database.
fn is_database_file<B: Base32Rs>(rs: &B, path: &FilePath) -> bool {
    let base = path.base_name();
    if base.value() == SQLITE_EMPTY_DATABASE_NAME_FILE_NAME.as_bytes() {
        return true;
    }
    // `MaybeAsASCII` gives the empty string for a name that is not ASCII.
    let bytes = base.value();
    if bytes.is_empty() || !bytes.is_ascii() {
        return false;
    }
    base32_decode(rs, bytes).len() == digest_size_for_hash_kind(HashKind::Sha256)
}

/// `DoesAnyDatabaseExistInDirectory`.
pub fn does_any_database_exist_in_directory<B: Base32Rs>(
    lister: &dyn DirectoryLister,
    rs: &B,
    directory: &FilePath,
) -> bool {
    lister
        .list_files(directory)
        .iter()
        .any(|path| is_database_file(rs, path))
}

/// `EnumerateDatabasesInDirectory`: calls `callback` for each database file
/// of `directory`, with the path of the file.
pub fn enumerate_databases_in_directory<B: Base32Rs>(
    lister: &dyn DirectoryLister,
    rs: &B,
    directory: &FilePath,
    mut callback: impl FnMut(&FilePath),
) {
    for path in lister.list_files(directory) {
        if is_database_file(rs, &path) {
            callback(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit as Bit;
    use components_services_s1::storage::buckets::bucket_id::BucketId;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::RefCell;
    use storage_browser_s1::storage_key::create_from_string_for_testing;
    use url_parse_s1::Url;

    /// RFC 4648 base32, the encoder of `base32.rs`, which is not in the source
    /// tree. It stands in for the Rust encoder in these tests only.
    struct Rfc4648;

    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

    impl Base32Rs for Rfc4648 {
        fn base32_encode(&self, input: &[u8], policy: RustEncodePolicy, out: &mut String) {
            let mut buffer: u32 = 0;
            let mut bits = 0;
            let mut written = 0;
            for &byte in input {
                buffer = (buffer << 8) | u32::from(byte);
                bits += 8;
                while bits >= 5 {
                    bits -= 5;
                    out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
                    written += 1;
                }
            }
            if bits > 0 {
                out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
                written += 1;
            }
            if policy == RustEncodePolicy::IncludePadding {
                while written % 8 != 0 {
                    out.push('=');
                    written += 1;
                }
            }
        }

        fn base32_decode(&self, input: &[u8], out: &mut Vec<u8>) -> bool {
            let mut buffer: u32 = 0;
            let mut bits = 0;
            for &c in input {
                let Some(value) = ALPHABET.iter().position(|&a| a == c) else {
                    return false;
                };
                buffer = (buffer << 5) | value as u32;
                bits += 5;
                if bits >= 8 {
                    bits -= 8;
                    out.push(((buffer >> bits) & 0xff) as u8);
                }
            }
            true
        }
    }

    use components_autofill_s13::base32::RustEncodePolicy;

    /// The directory listing of the tests: fixed names, with their paths.
    struct FakeDirectory(Vec<&'static str>);

    impl DirectoryLister for FakeDirectory {
        fn list_files(&self, directory: &FilePath) -> Vec<FilePath> {
            self.0
                .iter()
                .map(|name| directory.append_ascii(name))
                .collect()
        }
    }

    struct FixedLimit(i32, RefCell<Vec<FilePath>>);

    impl PathComponentLimit for FixedLimit {
        fn maximum_path_component_length(&self, directory: &FilePath) -> i32 {
            self.1.borrow_mut().push(directory.clone());
            self.0
        }
    }

    fn bucket(id: u64, key: StorageKey, is_default: bool) -> BucketLocator {
        BucketLocator::new(BucketId::from_unsafe_value(id), key, is_default)
    }

    fn first_party_key() -> StorageKey {
        create_from_string_for_testing("https://example.com")
    }

    fn third_party_key() -> StorageKey {
        StorageKey {
            ancestor_chain_bit: Bit::kCrossSite,
            ..first_party_key()
        }
    }

    #[test]
    fn path_operations_match_file_path() {
        let path = FilePath::new(b"IndexedDB".to_vec());
        assert_eq!(path.append_ascii("x").value(), b"IndexedDB/x");
        assert_eq!(FilePath::default().append_ascii("x").value(), b"x");
        assert_eq!(path.add_extension(".blob").value(), b"IndexedDB.blob");
        assert_eq!(path.add_extension("").value(), b"IndexedDB");
        assert_eq!(FilePath::default().add_extension(".x"), FilePath::default());
        let nested = FilePath::new(b"/a/b.c".to_vec());
        assert_eq!(nested.base_name().value(), b"b.c");
        assert_eq!(nested.dir_name().value(), b"/a");
        assert_eq!(FilePath::new(b"b.c".to_vec()).dir_name().value(), b".");
        assert!(nested.is_absolute());
        assert!(!path.is_absolute());
    }

    #[test]
    fn sqlite_db_directory_depends_on_the_bucket() {
        let deps = Url::default();
        // First party, default bucket: the origin is appended.
        let default = bucket(1, first_party_key(), true);
        assert_eq!(
            get_sqlite_db_directory(&deps, &default).value(),
            b"https_example.com_0"
        );
        // Non-default bucket: no origin, as the base path has the bucket ID.
        let non_default = bucket(2, first_party_key(), false);
        assert!(get_sqlite_db_directory(&deps, &non_default).is_empty());
        // Third party bucket: no origin either.
        let third_party = bucket(3, third_party_key(), true);
        assert!(get_sqlite_db_directory(&deps, &third_party).is_empty());
    }

    #[test]
    fn legacy_and_bucket_file_names() {
        let deps = Url::default();
        let legacy = bucket(1, first_party_key(), true);
        assert_eq!(
            get_blob_store_file_name(&deps, &legacy).value(),
            b"https_example.com_0.indexeddb.blob"
        );
        assert_eq!(
            get_level_db_file_name(&deps, &legacy).value(),
            b"https_example.com_0.indexeddb.leveldb"
        );
        let third_party = bucket(3, third_party_key(), true);
        assert_eq!(
            get_blob_store_file_name(&deps, &third_party).value(),
            b"indexeddb.blob"
        );
        assert_eq!(
            get_level_db_file_name(&deps, &third_party).value(),
            b"indexeddb.leveldb"
        );
    }

    #[test]
    fn blob_paths_use_hexadecimal_numbers() {
        let base = FilePath::new(b"base".to_vec());
        assert_eq!(get_blob_directory_name(&base, 0x1f).value(), b"base/1f");
        assert_eq!(
            get_blob_directory_name_for_key(&base, 0x1f, 0xabcd).value(),
            b"base/1f/ab"
        );
        assert_eq!(
            get_blob_file_name_for_key(&base, 0x1f, 0xabcd).value(),
            b"base/1f/ab/abcd"
        );
        // Only the second byte chooses the directory.
        assert_eq!(
            get_blob_directory_name_for_key(&base, 1, 0x1_0000).value(),
            b"base/1/00"
        );
    }

    #[test]
    fn long_names_are_checked_against_the_directory_limit() {
        let name = "a".repeat(20);
        let path = FilePath::new(b"dir".to_vec()).append_ascii(&name);
        let limits = FixedLimit(20, RefCell::new(Vec::new()));
        assert!(!is_path_too_long(
            &limits,
            &path,
            LINUX_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
        let limits = FixedLimit(19, RefCell::new(Vec::new()));
        assert!(is_path_too_long(
            &limits,
            &path,
            LINUX_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
        // The query was about the directory of the file.
        assert_eq!(limits.1.borrow()[0].value(), b"dir");
        // An unknown limit is the default of 255.
        let unknown = FixedLimit(-1, RefCell::new(Vec::new()));
        assert!(!is_path_too_long(
            &unknown,
            &path,
            LINUX_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
        let long = FilePath::new(b"dir".to_vec()).append_ascii(&"b".repeat(256));
        assert!(is_path_too_long(
            &unknown,
            &long,
            LINUX_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
        // On ChromeOS the unknown limit is 143, so a 144-byte name is too long.
        let name_143 = FilePath::new(b"dir".to_vec()).append_ascii(&"c".repeat(143));
        let name_144 = FilePath::new(b"dir".to_vec()).append_ascii(&"c".repeat(144));
        assert!(!is_path_too_long(
            &unknown,
            &name_143,
            CHROMEOS_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
        assert!(is_path_too_long(
            &unknown,
            &name_144,
            CHROMEOS_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
        assert!(!is_path_too_long(
            &unknown,
            &name_144,
            LINUX_UNKNOWN_PATH_COMPONENT_LIMIT
        ));
    }

    #[test]
    fn path_operations_follow_base_file_path() {
        let path = |bytes: &[u8]| FilePath::new(bytes.to_vec());
        // Trailing separators are not part of a name, and the root is kept.
        assert_eq!(path(b"a/b/").dir_name().value(), b"a");
        assert_eq!(path(b"a/b/").base_name().value(), b"b");
        assert_eq!(path(b"a//b").dir_name().value(), b"a");
        assert_eq!(path(b"/").base_name().value(), b"/");
        assert_eq!(path(b"/").dir_name().value(), b"/");
        assert_eq!(path(b"/a").dir_name().value(), b"/");
        // Appending keeps one separator between the parts.
        assert_eq!(path(b"a/").append_ascii("b").value(), b"a/b");
        assert_eq!(path(b"/").append_ascii("b").value(), b"/b");
        assert_eq!(path(b".").append_ascii("b").value(), b"b");
        assert_eq!(path(b"a/").append_ascii("").value(), b"a");
        assert_eq!(path(b"a").append_bytes(b"b\0c").value(), b"a/b");
        // Adding an extension puts one dot between the name and the extension.
        assert_eq!(path(b"a").add_extension("x").value(), b"a.x");
        assert_eq!(path(b"a.").add_extension("x").value(), b"a.x");
        assert_eq!(path(b"a").add_extension(".").value(), b"a");
        assert_eq!(path(b"a").add_extension(".x").value(), b"a.x");
        assert_eq!(path(b".").add_extension(".x"), FilePath::default());
        assert_eq!(path(b"/").add_extension(".x").value(), b"/.x");
    }

    #[test]
    fn database_names_match_the_cpp_file_names() {
        let primitives = ReferencePrimitives;
        let rs = Rfc4648;
        let cases: [(&str, &str); 8] = [
            (
                "basic_name",
                "6ZV5AGIHZJWHPZ2UQ4IQUJJWBTQPYXGGRWTDQLBFA7AK4XTIXGCQ",
            ),
            (
                "BASIC_name",
                "PMOE3RT3OU4BAFK6RL7E4MHR7N5Q65X2POQZUH3CRZCE6IXHRXTA",
            ),
            ("", "0"),
            (
                "invalid/name",
                "EYZCOEWM37YXW6VHDSELIIN7IGHYYHWW2FHMD6PJJO7ROTVYRBRQ",
            ),
            (
                "invalid\\name",
                "J46FRRIBKKJPJYXWUUGN252JKBAI2HMZAP4TAU2NYPAM36S74OJQ",
            ),
            (
                "invalid name",
                "IGMS2QMW3GNPSJXWTHHFO5VSHBL6IMGXYDD5JSKAZSXH44T4SO6A",
            ),
            (
                "sneaky.text",
                "IE4ONQ2VLLMXKWXWB6B4HBN3JICQDPQBXBDYUUPBJX6UU26VD2SQ",
            ),
            (
                "\u{4f60}\u{597d} ",
                "NDE2443GY5Z36EMF2LPWR54H47YOVZ3EEF4V5J4JIAXO4O2RCS5A",
            ),
        ];
        for (name, expected) in cases {
            let units: Vec<u16> = name.encode_utf16().collect();
            let file = database_name_to_file_name(&primitives, &rs, &units);
            assert_eq!(file.value(), expected.as_bytes(), "name {name:?}");
            assert!(!file.is_absolute());
            assert_eq!(file.base_name(), file);
        }
    }

    #[test]
    fn long_names_with_unpaired_surrogates_are_hashed_as_code_units() {
        let primitives = ReferencePrimitives;
        let rs = Rfc4648;
        let mut units: Vec<u16> = "too_long_name_too_long_name_too_long_name_too_long_name"
            .encode_utf16()
            .collect();
        units.extend_from_slice(&[0xd800, 0x597d]);
        let file = database_name_to_file_name(&primitives, &rs, &units);
        assert_eq!(
            file.value(),
            b"IDYIO2S422KGRTC2OQ24OSGW3HSSSF6RWM3O64SKMLFIPZ5ICCZQ"
        );
    }

    #[test]
    fn unpaired_surrogates_are_hashed_as_code_units() {
        let primitives = ReferencePrimitives;
        let rs = Rfc4648;
        let units = [0xd800u16, 0x597d];
        let file = database_name_to_file_name(&primitives, &rs, &units);
        assert_eq!(
            file.value(),
            b"VYO3RQVZ43IVZ3MZLKNC7BOZULNVR2S4EPLOBM527U4WG5MISGZQ"
        );
    }

    #[test]
    fn only_database_names_are_enumerated() {
        let rs = Rfc4648;
        let name = "6ZV5AGIHZJWHPZ2UQ4IQUJJWBTQPYXGGRWTDQLBFA7AK4XTIXGCQ";
        let dir = FilePath::new(b"dir".to_vec());
        let listing = FakeDirectory(vec![name, "0", "-wal-file", "notes.txt", "short"]);
        assert!(does_any_database_exist_in_directory(&listing, &rs, &dir));
        let mut found = Vec::new();
        enumerate_databases_in_directory(&listing, &rs, &dir, |path| {
            found.push(path.base_name());
        });
        assert_eq!(
            found,
            vec![
                FilePath::new(name.as_bytes().to_vec()),
                FilePath::new(b"0".to_vec())
            ]
        );
    }

    #[test]
    fn an_empty_listing_has_no_database() {
        let rs = Rfc4648;
        let dir = FilePath::new(b"dir".to_vec());
        let listing = FakeDirectory(vec!["-wal", "x.y"]);
        assert!(!does_any_database_exist_in_directory(&listing, &rs, &dir));
    }

    #[test]
    fn the_standard_lister_reads_a_directory() {
        let dir = std::env::temp_dir().join(format!("file_path_util_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the test directory");
        std::fs::write(dir.join("0"), b"42").expect("write a file");
        std::fs::create_dir_all(dir.join("sub")).expect("create a subdirectory");
        let path = FilePath::new(dir.to_string_lossy().as_bytes().to_vec());
        let rs = Rfc4648;
        assert!(does_any_database_exist_in_directory(
            &StdFileSystem,
            &rs,
            &path
        ));
        let mut names = Vec::new();
        enumerate_databases_in_directory(&StdFileSystem, &rs, &path, |p| {
            names.push(p.base_name());
        });
        assert_eq!(names, vec![FilePath::new(b"0".to_vec())]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
