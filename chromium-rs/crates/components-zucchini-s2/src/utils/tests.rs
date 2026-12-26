// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/update_client/utils_unittest.cc`, for the Linux side.

use std::fs::{self, File, FileTimes};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};
use crypto_s1::reference::ReferencePrimitives;
use url_parse_s1::gurl;

use super::*;

/// A scratch directory under the system temporary directory, removed on drop.
struct TempDir(PathBuf);

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let name = format!(
            "{prefix}{}_{}_{}",
            std::process::id(),
            TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed),
            nanos
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).expect("creates the test directory");
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes `contents` to `path`, creating the parent directories.
fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("creates the parent directory");
    }
    fs::write(path, contents).expect("writes the file");
}

/// `base::TouchFile`: sets the access and modification times of `path`, which can
/// be a directory.
fn touch_file(path: &Path, time: SystemTime) {
    let file = File::open(path).expect("opens for touching");
    file.set_times(FileTimes::new().set_accessed(time).set_modified(time))
        .expect("sets the times");
}

/// The `base::Time` as a `SystemTime`, for `touch_file`.
fn time_to_system_time(time: Time) -> SystemTime {
    let micros = (time - Time::UNIX_EPOCH).in_micros();
    if micros >= 0 {
        UNIX_EPOCH + std::time::Duration::from_micros(micros.unsigned_abs())
    } else {
        UNIX_EPOCH - std::time::Duration::from_micros(micros.unsigned_abs())
    }
}

/// A symbolic link to a directory, removed on drop. `ScopedDirLink` in C++.
struct ScopedDirLink(PathBuf);

impl ScopedDirLink {
    fn create(link_path: &Path, target: &Path) -> Option<Self> {
        symlink(target, link_path).ok()?;
        Some(ScopedDirLink(link_path.to_path_buf()))
    }
}

impl Drop for ScopedDirLink {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The CRX ID functions of `components/crx_file/id_util.cc`, for the tests. The
/// ID is the first 16 bytes of the hash, written as hex, with each hex digit
/// shifted into the letters `a` to `p`.
struct CrxFileIdUtil;

impl CrxIdUtil for CrxFileIdUtil {
    fn generate_id_from_hash(&self, hash: &[u8]) -> String {
        hash.iter()
            .take(16)
            .flat_map(|byte| [byte >> 4, byte & 0x0f])
            .map(|nibble| char::from(b'a' + nibble))
            .collect()
    }

    fn id_is_valid(&self, id: &str) -> bool {
        id.len() == 32
            && id
                .bytes()
                .all(|ch| (b'a'..=b'p').contains(&ch.to_ascii_lowercase()))
    }
}

#[test]
fn elapsed_milliseconds_since_test() {
    let clock = TestClock::default();
    let start = clock.now_ticks();
    assert_eq!(super::elapsed_milliseconds_since(&clock, start), 0);
    clock.advance(TimeDelta::from_micros(1999));
    assert_eq!(super::elapsed_milliseconds_since(&clock, start), 1);
    clock.advance(TimeDelta::from_secs(2));
    assert_eq!(super::elapsed_milliseconds_since(&clock, start), 2001);
    assert_eq!(
        super::elapsed_milliseconds_since(&clock, clock.now_ticks() + TimeDelta::from_hours(1)),
        0
    );
    assert_eq!(super::elapsed_milliseconds_since(&clock, TimeTicks::MAX), 0);
    assert_eq!(
        super::elapsed_milliseconds_since(&clock, TimeTicks::from_origin(TimeDelta::MIN)),
        i64::MAX as u64
    );
}

/// The first part of `VerifyFileHash256`. The C++ test also checks a `.crx` file
/// that is not in the source tree, so that check is not here.
#[test]
fn verify_file_hash256_test() {
    let dir = TempDir::new("_utils_unittest_");
    let empty_file = dir.path().join("empty_file");
    write_file(&empty_file, "");
    let primitives = ReferencePrimitives;

    assert!(verify_file_hash256(
        &primitives,
        &empty_file,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    ));

    assert!(!verify_file_hash256(&primitives, &empty_file, ""));
    assert!(!verify_file_hash256(&primitives, &empty_file, "abcd"));
    assert!(!verify_file_hash256(
        &primitives,
        &empty_file,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    ));
}

#[test]
fn is_http_server_error_test() {
    assert!(!super::is_http_server_error(0));
    assert!(!super::is_http_server_error(200));
    assert!(!super::is_http_server_error(499));
    assert!(super::is_http_server_error(500));
    assert!(super::is_http_server_error(599));
    assert!(!super::is_http_server_error(600));
}

#[test]
fn is_http_client_error_test() {
    assert!(!super::is_http_client_error(0));
    assert!(!super::is_http_client_error(200));
    assert!(!super::is_http_client_error(399));
    assert!(super::is_http_client_error(400));
    assert!(super::is_http_client_error(403));
    assert!(super::is_http_client_error(416));
    assert!(super::is_http_client_error(499));
    assert!(!super::is_http_client_error(500));
}

/// The brand matches `^[a-zA-Z]{4}?$`.
#[test]
fn is_valid_brand_test() {
    assert!(super::is_valid_brand(b""));
    assert!(super::is_valid_brand(b"TEST"));
    assert!(super::is_valid_brand(b"test"));
    assert!(super::is_valid_brand(b"TEst"));

    assert!(!super::is_valid_brand(b"T"));
    assert!(!super::is_valid_brand(b"TE"));
    assert!(!super::is_valid_brand(b"TES"));
    assert!(!super::is_valid_brand(b"TESTS"));
    assert!(!super::is_valid_brand(b"TES1"));
    assert!(!super::is_valid_brand(b" TES"));
    assert!(!super::is_valid_brand(b"TES "));
    assert!(!super::is_valid_brand(b"T ES"));
    assert!(!super::is_valid_brand(b"<TE"));
    assert!(!super::is_valid_brand(b"TE>"));
    assert!(!super::is_valid_brand(b"\""));
    assert!(!super::is_valid_brand(b"\\"));
    assert!(!super::is_valid_brand(b"\xaa"));
}

#[test]
fn get_crx_component_id_test() {
    static HASH: [u8; 16] = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd,
        0xef,
    ];
    let component = CrxComponent {
        app_id: String::new(),
        pk_hash: HASH.to_vec(),
    };
    assert_eq!(
        "abcdefghijklmnopabcdefghijklmnop",
        super::get_crx_component_id(&CrxFileIdUtil, &component)
    );
}

#[test]
fn get_crx_id_from_public_key_hash_test() {
    static HASH: [u8; 16] = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd,
        0xef,
    ];
    assert_eq!(
        "abcdefghijklmnopabcdefghijklmnop",
        super::get_crx_id_from_public_key_hash(&CrxFileIdUtil, &HASH)
    );
}

/// An installer attribute with the given name and value, as bytes.
fn attr(name: &[u8], value: &[u8]) -> InstallerAttribute {
    (name.to_vec(), value.to_vec())
}

/// The name of an installer attribute matches `^[-_a-zA-Z0-9]{1,256}$`.
#[test]
fn is_valid_installer_attribute_name_test() {
    assert!(!super::is_valid_installer_attribute(&attr(&[], b"value")));
    assert!(super::is_valid_installer_attribute(&attr(b"a", b"value")));
    assert!(super::is_valid_installer_attribute(&attr(
        &[b'a'; 256],
        b"value"
    )));
    assert!(!super::is_valid_installer_attribute(&attr(
        &[b'a'; 257],
        b"value"
    )));

    for name in ["A", "Z", "a", "a-b", "A_B", "z", "0", "9", "-_"] {
        assert!(super::is_valid_installer_attribute(&attr(
            name.as_bytes(),
            b"value"
        )));
    }

    let invalid_names: [&[u8]; 14] = [
        b"", b"a=1", b" name", b"name ", b"na me", b"<name", b"name>", b"\"", b"\\", b"\xaa", b".",
        b",", b";", b"+",
    ];
    for name in invalid_names {
        assert!(!super::is_valid_installer_attribute(&attr(name, b"value")));
    }
}

/// The value of an installer attribute matches `^[-.,;+_=$a-zA-Z0-9]{0,256}$`.
#[test]
fn is_valid_installer_attribute_value_test() {
    assert!(super::is_valid_installer_attribute(&attr(b"name", &[])));
    assert!(super::is_valid_installer_attribute(&attr(
        b"name",
        &[b'a'; 256]
    )));
    assert!(!super::is_valid_installer_attribute(&attr(
        b"name",
        &[b'a'; 257]
    )));

    for value in ["", "a=1", "A", "Z", "a", "z", "0", "9", "-.,;+_=$"] {
        assert!(super::is_valid_installer_attribute(&attr(
            b"name",
            value.as_bytes()
        )));
    }

    let invalid_values: [&[u8]; 8] = [
        b" ap", b"ap ", b"a p", b"<ap", b"ap>", b"\"", b"\\", b"\xaa",
    ];
    for value in invalid_values {
        assert!(!super::is_valid_installer_attribute(&attr(b"name", value)));
    }
}

#[test]
fn remove_unsecure_urls_test() {
    let mut urls = vec![gurl("http://foo"), gurl("https://foo")];
    super::remove_unsecure_urls(&mut urls);
    assert_eq!(urls, vec![gurl("https://foo")]);

    let mut urls = vec![gurl("https://foo"), gurl("http://foo")];
    super::remove_unsecure_urls(&mut urls);
    assert_eq!(urls, vec![gurl("https://foo")]);

    let mut urls = vec![gurl("https://foo"), gurl("https://bar")];
    super::remove_unsecure_urls(&mut urls);
    assert_eq!(urls, vec![gurl("https://foo"), gurl("https://bar")]);

    let mut urls = vec![gurl("http://foo")];
    super::remove_unsecure_urls(&mut urls);
    assert!(urls.is_empty());

    let mut urls = vec![gurl("http://foo"), gurl("http://bar")];
    super::remove_unsecure_urls(&mut urls);
    assert!(urls.is_empty());
}

/// `GetArchitecture` has no check on Linux. It is called, so that a panic shows.
#[test]
fn get_architecture_test() {
    let _ = super::get_architecture();
}

#[test]
fn retry_file_operation_test() {
    let dir = TempDir::new("Test_RetryFileOperation");
    let temp = dir.path().join("tree");
    write_file(&temp.join("file"), "data");

    // Deleting with retries works.
    assert!(super::retry_file_operation(
        &mut delete_path_recursively,
        &temp,
        RETRY_FILE_OPERATION_TRIES,
        RETRY_FILE_OPERATION_SLEEP
    ));
    assert!(!temp.exists());
}

/// `RetryFileOperation` with the C++ result for each count. The operation counts
/// its calls, and it fails for the first `failures` calls.
fn retry_with(tries: usize, failures: usize) -> (bool, usize) {
    let mut calls = 0;
    let mut operation = |_: &Path| {
        calls += 1;
        calls > failures
    };
    let result =
        super::retry_file_operation(&mut operation, Path::new("unused"), tries, TimeDelta::ZERO);
    (result, calls)
}

/// The C++ loop `while (!op() && --tries) sleep;` returns `tries != 0`. A first
/// success with `tries` 0 gives false, and a failure with 0 wraps around.
#[test]
fn retry_file_operation_counts_test() {
    // Succeeds at once: one call, and the unchanged count is returned.
    assert_eq!(retry_with(5, 0), (true, 1));
    // Fails twice, then succeeds on the third try.
    assert_eq!(retry_with(5, 2), (true, 3));
    // Fails every time: `tries` calls, then false.
    assert_eq!(retry_with(2, usize::MAX), (false, 2));
    assert_eq!(retry_with(1, usize::MAX), (false, 1));
    // `tries` of 0 and a first success: one call, and the unchanged 0 is false.
    assert_eq!(retry_with(0, 0), (false, 1));
    // `tries` of 0 and one failure: the count wraps and the next try succeeds.
    assert_eq!(retry_with(0, 1), (true, 2));
}

/// A directory with a socket is not empty, since a socket is not a symbolic link.
/// A directory with only a symbolic link counts as empty, so the delete is tried.
/// It fails, because the link is still in the directory, as the C++ `rmdir` does.
#[test]
fn delete_empty_directory_counts_entries_test() {
    let dir = TempDir::new("_utils_unittest_");

    let with_socket = dir.path().join("with_socket");
    fs::create_dir_all(&with_socket).expect("creates");
    let _listener =
        std::os::unix::net::UnixListener::bind(with_socket.join("sock")).expect("binds a socket");
    assert!(super::delete_empty_directory(&with_socket));
    assert!(with_socket.is_dir());

    let with_link = dir.path().join("with_link");
    fs::create_dir_all(&with_link).expect("creates");
    symlink(dir.path().join("missing_target"), with_link.join("link")).expect("links");
    assert!(!super::delete_empty_directory(&with_link));
    assert!(with_link.is_dir());
}

/// The temporary directory is made with mode 0700, as `mkdtemp` makes it.
#[test]
fn create_temp_directory_mode_test() {
    use std::os::unix::fs::PermissionsExt;

    let created = super::create_temp_directory("_utils_unittest_").expect("creates");
    let mode = fs::metadata(&created)
        .expect("reads the mode")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(super::retry_file_operation(
        &mut delete_path_recursively,
        &created,
        RETRY_FILE_OPERATION_TRIES,
        RETRY_FILE_OPERATION_SLEEP
    ));
}

/// The Windows-only `CleanupDirectoriesOlderThan` test is not ported. It sets the
/// creation time of a directory on Windows.
#[test]
fn retains_recent_downloads_test() {
    let download_dir = TempDir::new("_utils_unittest_");
    write_file(&download_dir.path().join("test_file.txt"), "Hello, World!");

    let temp_dir = super::get_temp_directory().expect("a temporary directory");
    super::cleanup_directories_older_than(
        &SystemClock,
        &temp_dir,
        "_utils_unittest_*",
        TimeDelta::from_days(3),
    );
    assert!(download_dir.path().is_dir());
}

#[test]
fn get_temp_directory_test() {
    let temp_dir = super::get_temp_directory();
    let Some(temp_dir) = temp_dir else {
        panic!("no temporary directory");
    };
    assert!(temp_dir.is_dir());

    let created_dir = super::create_temp_directory("_utils_unittest_").expect("creates");
    assert_eq!(created_dir.parent(), Some(temp_dir.as_path()));
    assert!(super::retry_file_operation(
        &mut delete_path_recursively,
        &created_dir,
        RETRY_FILE_OPERATION_TRIES,
        RETRY_FILE_OPERATION_SLEEP
    ));
}

#[test]
fn utf8_string_type_test() {
    // Each case is the file name and its UTF-8 bytes. Here both are the same
    // text, as on Linux.
    let cases = [
        ("foo.txt", "foo.txt"),
        // "aeo" with accents.
        ("\u{e0}\u{e8}\u{f2}.txt", "\u{e0}\u{e8}\u{f2}.txt"),
        // Full-width "ABC".
        (
            "\u{ff21}\u{ff22}\u{ff23}.txt",
            "\u{ff21}\u{ff22}\u{ff23}.txt",
        ),
    ];
    for (stringtype, utf8) in cases {
        assert_eq!(super::utf8_to_string_type(utf8), stringtype);
        assert_eq!(super::string_type_to_utf8(stringtype), utf8);
    }
}

#[test]
fn get_partial_download_app_dir_test() {
    let primitives = ReferencePrimitives;
    let cache_root = Path::new("/cache");
    assert!(
        super::get_partial_download_app_dir(&primitives, Path::new(""), "app_id")
            .as_os_str()
            .is_empty()
    );
    assert!(
        super::get_partial_download_app_dir(&primitives, cache_root, "")
            .as_os_str()
            .is_empty()
    );

    let expected_root = cache_root.join(URL_FETCHER_PARTIAL_DIR);
    for app_id in [
        "app_id", "0123abcd", "CON", "NUL", "../app1", "a/b", "a\\b", "C:foo", "foo. ", "a<b>c",
    ] {
        let dir = super::get_partial_download_app_dir(&primitives, cache_root, app_id);
        assert_eq!(dir.parent(), Some(expected_root.as_path()), "{app_id}");
        let base_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        assert_eq!(base_name.len(), 32, "{app_id}");
        assert!(
            base_name
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
            "{app_id}"
        );
    }

    assert_eq!(
        super::get_partial_download_app_dir(&primitives, cache_root, "app_id"),
        super::get_partial_download_app_dir(&primitives, cache_root, "app_id")
    );
    assert_ne!(
        super::get_partial_download_app_dir(&primitives, cache_root, "AppId"),
        super::get_partial_download_app_dir(&primitives, cache_root, "appid")
    );
}

#[test]
fn get_partial_download_dir_test() {
    let primitives = ReferencePrimitives;
    let cache_root = Path::new("/cache");
    let upper_hash = "A".repeat(64);
    let lower_hash = "a".repeat(64);

    assert!(
        super::get_partial_download_dir(&primitives, Path::new(""), "app_id", &lower_hash)
            .as_os_str()
            .is_empty()
    );
    assert!(
        super::get_partial_download_dir(&primitives, cache_root, "", &lower_hash)
            .as_os_str()
            .is_empty()
    );
    assert!(
        super::get_partial_download_dir(&primitives, cache_root, "app_id", "")
            .as_os_str()
            .is_empty()
    );
    assert!(
        super::get_partial_download_dir(&primitives, cache_root, "app_id", &"a".repeat(63))
            .as_os_str()
            .is_empty()
    );
    assert!(
        super::get_partial_download_dir(&primitives, cache_root, "app_id", &"a".repeat(65))
            .as_os_str()
            .is_empty()
    );
    assert!(
        super::get_partial_download_dir(&primitives, cache_root, "app_id", &"g".repeat(64))
            .as_os_str()
            .is_empty()
    );

    let dir = super::get_partial_download_dir(&primitives, cache_root, "app_id", &upper_hash);
    assert_eq!(
        dir,
        super::get_partial_download_app_dir(&primitives, cache_root, "app_id").join(&lower_hash)
    );
    assert_eq!(
        dir.parent(),
        Some(super::get_partial_download_app_dir(&primitives, cache_root, "app_id").as_path())
    );
}

#[test]
fn purge_partial_downloads_test() {
    let primitives = ReferencePrimitives;
    let cache_dir = TempDir::new("_utils_unittest_");
    let cache_root = cache_dir.path().to_path_buf();

    let app1_part = super::get_partial_download_app_dir(&primitives, &cache_root, "app1")
        .join("h1")
        .join(PARTIAL_PAYLOAD_FILE_NAME);
    let app2_part = super::get_partial_download_app_dir(&primitives, &cache_root, "app2")
        .join("h2")
        .join(PARTIAL_PAYLOAD_FILE_NAME);
    write_file(&app1_part, "partial1");
    write_file(&app2_part, "partial2");

    // Empty or unrelated app IDs leave existing cache entries untouched.
    super::purge_partial_downloads(&primitives, &cache_root, "");
    super::purge_partial_downloads(&primitives, &cache_root, "../app1");
    assert!(app1_part.exists());

    // Purging `app1` removes only its subtree and preserves `app2`.
    super::purge_partial_downloads(&primitives, &cache_root, "app1");
    assert!(!super::get_partial_download_app_dir(&primitives, &cache_root, "app1").exists());
    assert!(app2_part.exists());

    // Purging the last app also prunes the `url_fetcher_partial` root directory.
    super::purge_partial_downloads(&primitives, &cache_root, "app2");
    assert!(!cache_root.join(URL_FETCHER_PARTIAL_DIR).exists());
}

#[test]
fn purge_partial_downloads_links_test() {
    let primitives = ReferencePrimitives;
    // Purging does nothing when `url_fetcher_partial` itself is a link.
    {
        let cache_dir = TempDir::new("_utils_unittest_");
        let external_dir = TempDir::new("_utils_unittest_");
        let cache_root = cache_dir.path().to_path_buf();
        let partial_root = cache_root.join(URL_FETCHER_PARTIAL_DIR);
        let external_app_part = external_dir
            .path()
            .join(
                super::get_partial_download_app_dir(&primitives, &cache_root, "app1")
                    .file_name()
                    .unwrap_or_default(),
            )
            .join("h1")
            .join(PARTIAL_PAYLOAD_FILE_NAME);
        write_file(&external_app_part, "external");

        let root_link = ScopedDirLink::create(&partial_root, external_dir.path());
        assert!(root_link.is_some());

        super::purge_partial_downloads(&primitives, &cache_root, "app1");
        assert!(is_link(&partial_root));
        assert!(external_app_part.exists());
    }

    // Purging a linked app directory removes only the link without following it.
    {
        let cache_dir2 = TempDir::new("_utils_unittest_");
        let external_dir2 = TempDir::new("_utils_unittest_");
        let cache_root2 = cache_dir2.path().to_path_buf();
        let external_sub2 = external_dir2.path().join("sub");
        let external_keep2 = external_sub2.join("keep.txt");
        write_file(&external_keep2, "keep");

        let app_dir = super::get_partial_download_app_dir(&primitives, &cache_root2, "app1");
        fs::create_dir_all(app_dir.parent().unwrap_or(Path::new("."))).expect("creates");
        let app_link = ScopedDirLink::create(&app_dir, external_dir2.path());
        assert!(app_link.is_some());

        super::purge_partial_downloads(&primitives, &cache_root2, "app1");
        assert!(!is_link(&app_dir));
        assert!(!app_dir.exists());
        assert!(!cache_root2.join(URL_FETCHER_PARTIAL_DIR).exists());
        assert!(external_keep2.exists());
    }
}

#[test]
fn cleanup_stale_partial_downloads_test() {
    let primitives = ReferencePrimitives;
    let cache_dir = TempDir::new("_utils_unittest_");
    let cache_root = cache_dir.path().to_path_buf();
    let partial_root = cache_root.join(URL_FETCHER_PARTIAL_DIR);
    let cutoff = time_now() - PARTIAL_DOWNLOAD_TTL;
    let expired_time = time_to_system_time(cutoff - TimeDelta::from_hours(1));

    let app_dir =
        |app_id: &str| super::get_partial_download_app_dir(&primitives, &cache_root, app_id);
    let part = |dir: PathBuf, hash: &str| dir.join(hash).join(PARTIAL_PAYLOAD_FILE_NAME);

    let mixed_app_dir = app_dir("app_mixed");
    let fresh_part = part(mixed_app_dir.clone(), "h_fresh");
    let expired_in_mixed = part(mixed_app_dir.clone(), "h_expired");
    let expired_empty_part = part(app_dir("app_empty_expired"), "h3");
    let fresh_empty_part = part(app_dir("app_empty_fresh"), "h4");
    let expired_missing_part_dir = app_dir("app_missing_expired").join("h5");
    let fresh_missing_part_dir = app_dir("app_missing_fresh").join("h6");
    let dir_named_part = part(app_dir("app_dir_named"), "h7");
    let stray_root_file = partial_root.join("stray_root");
    let stray_app_file = mixed_app_dir.join("stray_app");
    let stray_only_app_dir = app_dir("app_stray_only");
    let stray_only_file = stray_only_app_dir.join("file");

    write_file(&fresh_part, "fresh");
    write_file(&expired_in_mixed, "expired");
    write_file(&expired_empty_part, "");
    write_file(&fresh_empty_part, "");
    fs::create_dir_all(&expired_missing_part_dir).expect("creates");
    fs::create_dir_all(&fresh_missing_part_dir).expect("creates");
    fs::create_dir_all(&dir_named_part).expect("creates");
    write_file(&stray_root_file, "stray");
    write_file(&stray_app_file, "stray");
    write_file(&stray_only_file, "stray");

    touch_file(&expired_in_mixed, expired_time);
    touch_file(&expired_empty_part, expired_time);
    touch_file(&expired_missing_part_dir, expired_time);

    let external_dir = TempDir::new("_utils_unittest_");
    let external_sub = external_dir.path().join("sub");
    let external_keep = external_sub.join("keep.txt");
    write_file(&external_keep, "keep");
    let root_symlink = partial_root.join("symlink_app");
    let hash_symlink = app_dir("app_symlink_hash").join("h_sym");
    let part_symlink = part(app_dir("app_symlink_part"), "h_part");
    fs::create_dir_all(hash_symlink.parent().unwrap_or(Path::new("."))).expect("creates");
    fs::create_dir_all(part_symlink.parent().unwrap_or(Path::new("."))).expect("creates");
    let root_link = ScopedDirLink::create(&root_symlink, external_dir.path());
    let hash_link = ScopedDirLink::create(&hash_symlink, external_dir.path());
    let part_link = ScopedDirLink::create(&part_symlink, external_dir.path());
    assert!(root_link.is_some());
    assert!(hash_link.is_some());
    assert!(part_link.is_some());

    super::cleanup_stale_partial_downloads(&cache_root, cutoff);

    // The mixed app keeps its fresh hash dir and app dir, and removes the expired
    // hash dir and the stray file.
    assert!(fresh_part.exists());
    assert!(mixed_app_dir.is_dir());
    assert!(!expired_in_mixed.parent().is_some_and(Path::exists));
    assert!(!stray_app_file.exists());

    // Fresh empty and missing dirs are kept. Expired and invalid ones are
    // deleted.
    assert!(fresh_empty_part.exists());
    assert!(fresh_missing_part_dir.is_dir());
    assert!(!expired_empty_part
        .parent()
        .and_then(Path::parent)
        .is_some_and(Path::exists));
    assert!(!expired_missing_part_dir.parent().is_some_and(Path::exists));
    assert!(!dir_named_part
        .parent()
        .and_then(Path::parent)
        .is_some_and(Path::exists));

    // Stray files are removed, and the parents that are no longer needed too.
    assert!(!stray_root_file.exists());
    assert!(!stray_only_app_dir.exists());

    assert!(!is_link(&root_symlink));
    assert!(!root_symlink.exists());
    assert!(!hash_symlink.parent().is_some_and(Path::exists));
    assert!(!part_symlink
        .parent()
        .and_then(Path::parent)
        .is_some_and(Path::exists));
    assert!(external_keep.exists());

    // Once all the remaining entries have expired, `url_fetcher_partial` itself
    // is pruned.
    assert!(partial_root.is_dir());
    super::cleanup_stale_partial_downloads(&cache_root, time_now() + TimeDelta::from_hours(1));
    assert!(!partial_root.exists());
}

/// The C++ test changes the current directory to a temporary one, and checks that
/// an empty root does nothing there. The port does not change the directory,
/// since the tests run in parallel. So this checks only that an empty root does
/// not touch a stray file in a temporary directory. It does not check the
/// current directory, so it is weaker than the C++ test.
#[test]
fn cleanup_stale_partial_downloads_empty_cache_root_does_nothing_test() {
    let temp_dir = TempDir::new("_utils_unittest_");
    let stray_file = temp_dir
        .path()
        .join(URL_FETCHER_PARTIAL_DIR)
        .join("stray.txt");
    write_file(&stray_file, "stray");

    super::cleanup_stale_partial_downloads(Path::new(""), Time::MAX);
    assert!(stray_file.exists());
}

#[test]
fn cleanup_stale_partial_downloads_skips_linked_root_test() {
    let cache_dir = TempDir::new("_utils_unittest_");
    let external_dir = TempDir::new("_utils_unittest_");
    let cache_root = cache_dir.path().to_path_buf();
    let partial_root = cache_root.join(URL_FETCHER_PARTIAL_DIR);
    let cutoff = time_now() - PARTIAL_DOWNLOAD_TTL;
    let expired_time = time_to_system_time(cutoff - TimeDelta::from_hours(1));

    let external_part = external_dir
        .path()
        .join("app")
        .join("h1")
        .join(PARTIAL_PAYLOAD_FILE_NAME);
    write_file(&external_part, "expired");
    touch_file(&external_part, expired_time);

    let root_link = ScopedDirLink::create(&partial_root, external_dir.path());
    assert!(root_link.is_some());

    super::cleanup_stale_partial_downloads(&cache_root, cutoff);
    assert!(is_link(&partial_root));
    assert!(external_part.exists());
}

/// The wall-clock time now.
fn time_now() -> Time {
    SystemClock.now()
}

/// Whether `path` is a symbolic link.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}
