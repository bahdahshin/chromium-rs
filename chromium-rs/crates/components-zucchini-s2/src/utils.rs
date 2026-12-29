// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/update_client/utils.h` and `utils.cc`.
//!
//! This is the Linux and ChromeOS side. The Windows branches are left out.
//! `base::FilePath` is a `PathBuf`, and `base::FilePath::StringType` is a
//! `String`, since the UTF-8 conversions are the identity on Linux.
//!
//! Functions that the C++ takes from other parts of Chromium take a trait or a
//! reference instead: [`Primitives`] for SHA-256, [`CrxIdUtil`] for the
//! `crx_file::id_util` functions, and [`Clock`] for the current time. The
//! `LOG`s and `VLOG`s are left out.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use chromium_base::strings::{hex_decode, match_pattern};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use components_update_client_s1::update_client_errors::InstallError;
use crypto_s1::hash::{hash_file, sha256, FileLike, HashKind, SHA256_SIZE};
use crypto_s1::primitives::Primitives;
use url_s2::gurl::GURL;

/// `kArchAmd64`.
pub const ARCH_AMD64: &str = "x86_64";
/// `kArchIntel`.
pub const ARCH_INTEL: &str = "x86";
/// `kArchArm64`.
pub const ARCH_ARM64: &str = "arm64";
/// `kUrlFetcherPartialDir`.
pub const URL_FETCHER_PARTIAL_DIR: &str = "url_fetcher_partial";
/// `kPartialPayloadFileName`.
pub const PARTIAL_PAYLOAD_FILE_NAME: &str = "payload.part";
/// `kPartialDownloadTtl`.
pub const PARTIAL_DOWNLOAD_TTL: TimeDelta = TimeDelta::from_days(7);

/// The default number of tries of `RetryFileOperation`.
pub const RETRY_FILE_OPERATION_TRIES: usize = 5;
/// The default time between two tries of `RetryFileOperation`.
pub const RETRY_FILE_OPERATION_SLEEP: TimeDelta = TimeDelta::from_secs(1);

/// `InstallerAttribute`: a name and a value. Both are bytes, as in C++, since
/// they come from the server.
pub type InstallerAttribute = (Vec<u8>, Vec<u8>);

/// `update_client::CrxComponent`, with the fields that these functions use. The
/// C++ struct is in `update_client.h`, which is in no crate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrxComponent {
    /// The app ID, or empty.
    pub app_id: String,
    /// The SHA-256 hash of the public key.
    pub pk_hash: Vec<u8>,
}

/// `CrxInstaller::Result`, with the error that these functions use. The C++
/// class is in `update_client.h`, which is in no crate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrxInstallerResult {
    /// `error`.
    pub error: InstallError,
}

/// The functions of `components/crx_file/id_util.h` that these functions use.
/// `crx_file::id_util` is in no crate, so the caller provides them.
pub trait CrxIdUtil {
    /// `GenerateIdFromHash`: the CRX ID of the first 16 bytes of `hash`.
    fn generate_id_from_hash(&self, hash: &[u8]) -> String;

    /// `IdIsValid`: whether `id` is a valid CRX ID.
    fn id_is_valid(&self, id: &str) -> bool;
}

/// The real clock: `base::Clock` for the wall time and `base::TickClock` for the
/// monotonic time. The monotonic time starts at zero when it is first read.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

impl Clock for SystemClock {
    fn now(&self) -> Time {
        system_time_to_time(SystemTime::now())
    }

    fn now_ticks(&self) -> TimeTicks {
        let start = PROCESS_START.get_or_init(Instant::now);
        TimeTicks::from_origin(duration_to_delta(start.elapsed()))
    }
}

/// Converts a duration to a `TimeDelta`, saturating at the largest value.
fn duration_to_delta(duration: Duration) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
}

/// Converts a `TimeDelta` to a `Duration`. Negative and infinite values give zero.
fn delta_to_duration(delta: TimeDelta) -> Duration {
    Duration::from_micros(u64::try_from(delta.in_micros()).unwrap_or(0))
}

/// Converts a `SystemTime` to a `Time`.
pub fn system_time_to_time(time: SystemTime) -> Time {
    let since_unix_epoch = match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(duration) => duration_to_delta(duration),
        Err(error) => TimeDelta::ZERO - duration_to_delta(error.duration()),
    };
    Time::UNIX_EPOCH + since_unix_epoch
}

/// The modification time of a file, as `File::Info::last_modified`.
fn last_modified(metadata: &Metadata) -> Time {
    metadata
        .modified()
        .map_or_else(|_| Time::default(), system_time_to_time)
}

/// The creation time of a file, as `File::Info::creation_time` on Linux, which
/// is the time of the last status change.
fn creation_time(metadata: &Metadata) -> Time {
    let micros = metadata
        .ctime()
        .saturating_mul(1_000_000)
        .saturating_add(metadata.ctime_nsec() / 1_000);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `base::IsLink`: whether `path` is a symbolic link. Does not follow it.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// `base::FilePath::DirName`: the parent, or `.` for a relative name with none.
fn dir_name(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Lowercase hex encoding of `bytes`.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Returns true if the `status_code` represents a server error 5xx.
pub fn is_http_server_error(status_code: i32) -> bool {
    (500..600).contains(&status_code)
}

/// Returns true if the `status_code` represents a client error 4xx.
pub fn is_http_client_error(status_code: i32) -> bool {
    (400..500).contains(&status_code)
}

/// Returns the milliseconds elapsed since `start`, rounded down, or 0 if `start`
/// is later than now. Saturates at `i64::MAX` milliseconds.
pub fn elapsed_milliseconds_since(clock: &dyn Clock, start: TimeTicks) -> u64 {
    u64::try_from((clock.now_ticks() - start).in_millis()).unwrap_or(0)
}

/// `base::DeleteFile` (not recursive): deletes a file, a symbolic link or an
/// empty directory. A path that does not exist counts as deleted.
pub fn delete_file(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(error) => error.kind() == ErrorKind::NotFound,
        Ok(metadata) if metadata.is_dir() => fs::remove_dir(path).is_ok(),
        Ok(_) => fs::remove_file(path).is_ok(),
    }
}

/// `base::DeletePathRecursively`. A path that does not exist counts as deleted.
/// A symbolic link is removed without following it.
pub fn delete_path_recursively(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(error) => error.kind() == ErrorKind::NotFound,
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path).is_ok(),
        Ok(_) => fs::remove_file(path).is_ok(),
    }
}

/// `base::IsDirectoryEmpty`: true if no file or directory is in `dir_path`.
/// Symbolic links are not counted, since the enumerator does not show them. Any
/// other kind of entry counts, as the `FILES` type of the enumerator counts every
/// entry that is not a directory. A path that cannot be read counts as empty, as
/// in C++.
fn is_directory_empty(dir_path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir_path) else {
        return true;
    };
    !entries.flatten().any(|entry| {
        !entry
            .file_type()
            .is_ok_and(|file_type| file_type.is_symlink())
    })
}

/// Deletes the file and its directory, if the directory is empty. If the parent
/// directory is not empty, the function ignores deleting the directory.
/// Returns true if the file and the empty directory are deleted, or if the file
/// was deleted and the directory was not empty.
pub fn delete_file_and_empty_parent_directory(filepath: &Path) -> bool {
    if !retry_file_operation(
        &mut delete_file,
        filepath,
        RETRY_FILE_OPERATION_TRIES,
        RETRY_FILE_OPERATION_SLEEP,
    ) {
        return false;
    }

    delete_empty_directory(dir_name(filepath))
}

/// Deletes the given directory, if the directory is empty. If the directory is
/// not empty, the function ignores deleting it. Returns true if the directory is
/// not empty, or if it was empty and was deleted.
pub fn delete_empty_directory(dir_path: &Path) -> bool {
    if !is_directory_empty(dir_path) {
        return true;
    }

    retry_file_operation(
        &mut delete_file,
        dir_path,
        RETRY_FILE_OPERATION_TRIES,
        RETRY_FILE_OPERATION_SLEEP,
    )
}

/// Returns the component ID of `component`: its app ID, if set, or else the CRX
/// ID of its public key hash.
///
/// # Panics
///
/// Panics if `id_util` makes an ID that it does not consider valid, which
/// [`get_crx_id_from_public_key_hash`] checks.
pub fn get_crx_component_id(id_util: &dyn CrxIdUtil, component: &CrxComponent) -> String {
    if component.app_id.is_empty() {
        get_crx_id_from_public_key_hash(id_util, &component.pk_hash)
    } else {
        component.app_id.clone()
    }
}

/// Returns a CRX ID from a public key hash.
///
/// # Panics
///
/// Panics if `id_util` makes an ID that it does not consider valid (`CHECK`).
pub fn get_crx_id_from_public_key_hash(id_util: &dyn CrxIdUtil, pk_hash: &[u8]) -> String {
    let result = id_util.generate_id_from_hash(pk_hash);
    assert!(id_util.id_is_valid(&result), "invalid CRX ID: {result}");
    result
}

/// A file opened for reading, which [`hash_file`] can read.
struct OpenedFile(File);

impl FileLike for OpenedFile {
    fn is_valid(&self) -> bool {
        true
    }

    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize> {
        loop {
            match self.0.read(buffer) {
                Ok(bytes_read) => return Some(bytes_read),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
    }
}

/// `O_NOFOLLOW` on Linux. Its value differs between processor architectures.
const HAS_OWN_OPEN_FLAGS: bool = cfg!(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
));
const O_NOFOLLOW: i32 = if HAS_OWN_OPEN_FLAGS {
    0o100000
} else {
    0o400000
};

/// Returns true if the actual SHA-256 hash of `filepath` matches `expected_hash`,
/// a hexadecimal string. Does not follow symbolic links.
pub fn verify_file_hash256(
    primitives: &dyn Primitives,
    filepath: &Path,
    expected_hash: &str,
) -> bool {
    let Some(expected) = hex_decode(expected_hash).filter(|hash| hash.len() == SHA256_SIZE) else {
        return false;
    };

    let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW)
        .open(filepath)
    else {
        return false;
    };
    let mut file = OpenedFile(file);

    let mut hash = [0u8; SHA256_SIZE];
    if !hash_file(primitives, HashKind::Sha256, &mut file, &mut hash) {
        return false;
    }

    hash.as_slice() == expected.as_slice()
}

/// Returns true if the `brand` matches `^[a-zA-Z]{4}?$`. The brand is bytes, as in
/// C++.
pub fn is_valid_brand(brand: &[u8]) -> bool {
    const MAX_BRAND_SIZE: usize = 4;
    brand.is_empty() || (brand.len() == MAX_BRAND_SIZE && brand.iter().all(u8::is_ascii_alphabetic))
}

/// Returns true if `part` matches `^[<special_chars>a-zA-Z0-9]{min_length,max_length}$`.
fn is_valid_installer_attribute_part(
    part: &[u8],
    special_chars: &[u8],
    min_length: usize,
    max_length: usize,
) -> bool {
    part.len() >= min_length
        && part.len() <= max_length
        && part.iter().all(|&ch| {
            ch.is_ascii_alphabetic() || ch.is_ascii_digit() || special_chars.contains(&ch)
        })
}

/// Returns true if the name matches `^[-_a-zA-Z0-9]{1,256}$`.
fn is_valid_installer_attribute_name(name: &[u8]) -> bool {
    is_valid_installer_attribute_part(name, b"-_", 1, 256)
}

/// Returns true if the value matches `^[-.,;+_=$a-zA-Z0-9]{0,256}$`.
fn is_valid_installer_attribute_value(value: &[u8]) -> bool {
    is_valid_installer_attribute_part(value, b"-.,;+_=$", 0, 256)
}

/// Returns true if both parts of `attr` are valid.
pub fn is_valid_installer_attribute(attr: &InstallerAttribute) -> bool {
    is_valid_installer_attribute_name(&attr.0) && is_valid_installer_attribute_value(&attr.1)
}

/// Removes the URLs that are not cryptographic (not `https` and the like).
pub fn remove_unsecure_urls(urls: &mut Vec<GURL>) {
    urls.retain(GURL::scheme_is_cryptographic);
}

/// Adapter for the old definitions of `CrxInstaller::Install`, which return a
/// bool. The result is `None` for `true` and `GenericError` for `false`.
pub fn install_function_wrapper(callback: Box<dyn FnOnce() -> bool>) -> CrxInstallerResult {
    CrxInstallerResult {
        error: if callback() {
            InstallError::None
        } else {
            InstallError::GenericError
        },
    }
}

/// Deserializes the CRX manifest, `manifest.json` in `unpack_path`. The top
/// level must be a dictionary. Returns `None` if the file is missing or
/// malformed.
pub fn read_manifest(unpack_path: &Path) -> Option<Dict> {
    let manifest = unpack_path.join("manifest.json");
    if !manifest.exists() {
        return None;
    }
    let text = fs::read_to_string(&manifest).ok()?;
    match Value::from_json(&text)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// Returns the processor architecture. The C++ asks `uname`, and on Windows
/// checks for ARM64 emulation. Here the architecture is the one that the build
/// targets, with the names of `uname` for x86.
pub fn get_architecture() -> String {
    std::env::consts::ARCH.to_string()
}

/// Retries `file_operation` on `path` up to `tries` times, sleeping
/// `time_between_tries` between two tries. Returns true if one of them succeeded.
/// Used for deletes, which can fail while a file is locked, for example by
/// antivirus software.
///
/// This is the C++ loop `while (!file_operation(path) && --tries) sleep;`, and
/// its result is `tries != 0`. So a `tries` of 0 wraps around on a failure, as
/// `--tries` does, and a first attempt that succeeds gives false, as the C++
/// returns the unchanged 0.
pub fn retry_file_operation(
    file_operation: &mut dyn FnMut(&Path) -> bool,
    path: &Path,
    tries: usize,
    time_between_tries: TimeDelta,
) -> bool {
    let mut tries = tries;
    while !file_operation(path) {
        tries = tries.wrapping_sub(1);
        if tries == 0 {
            break;
        }
        std::thread::sleep(delta_to_duration(time_between_tries));
    }
    tries != 0
}

/// `GetChromeOSLargeTempDir`: the larger temporary directory of ChromeOS, if it
/// exists. `/tmp` can be too small for large downloads.
#[cfg(feature = "chromeos")]
fn get_chromeos_large_temp_dir() -> Option<PathBuf> {
    let larger_tmp_dir = PathBuf::from("/var/lib/odml/chrome_component_updater");
    if larger_tmp_dir.is_dir() {
        Some(larger_tmp_dir)
    } else {
        None
    }
}

/// `GetTempDir` of `base`: `$TMPDIR` if it is set and not empty, else `/tmp`.
fn get_temp_dir_unstripped() -> PathBuf {
    match std::env::var_os("TMPDIR") {
        Some(tmp) if !tmp.is_empty() => PathBuf::from(tmp),
        _ => PathBuf::from("/tmp"),
    }
}

/// `StripTrailingSeparators`: removes the trailing `/` characters, but keeps a
/// root directory.
fn strip_trailing_separators(path: PathBuf) -> PathBuf {
    let bytes = path.as_os_str().as_bytes();
    let trimmed_len = bytes
        .iter()
        .rposition(|&byte| byte != b'/')
        .map_or(0, |index| index + 1);
    if trimmed_len == 0 && !bytes.is_empty() {
        return PathBuf::from("/");
    }
    PathBuf::from(std::ffi::OsStr::from_bytes(
        bytes.get(..trimmed_len).unwrap_or(bytes),
    ))
}

/// Returns the parent directory where [`create_temp_directory`] makes temporary
/// directories, without creating anything. Returns `None` if the directory
/// cannot be found.
pub fn get_temp_directory() -> Option<PathBuf> {
    #[cfg(feature = "chromeos")]
    if let Some(larger_tmp_dir) = get_chromeos_large_temp_dir() {
        return Some(larger_tmp_dir);
    }
    Some(strip_trailing_separators(get_temp_dir_unstripped()))
}

/// A counter that makes each generated directory name different within the
/// process.
static NAME_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Creates a new directory in `base_dir`, named `prefix` followed by six
/// characters that are made up here. Returns its path.
fn create_temporary_dir_in_dir(base_dir: &Path, prefix: &str) -> Option<PathBuf> {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |duration| u64::from(duration.subsec_nanos()));
    for _ in 0..100 {
        let mut seed = NAME_COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add(u64::from(std::process::id()) << 32);
        let mut name = String::from(prefix);
        for _ in 0..6 {
            let index = usize::try_from(seed % ALPHABET.len() as u64).ok()?;
            name.push(char::from(*ALPHABET.get(index)?));
            seed /= ALPHABET.len() as u64;
            seed = seed.wrapping_add(0x2545_F491_4F6C_DD1D);
        }
        let path = base_dir.join(name);
        // `mkdtemp` makes the directory with mode 0700, so it is only for the
        // owner.
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Some(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// Creates a temporary directory whose name starts with `prefix`. On ChromeOS
/// the larger temporary directory is used, if it exists. Returns its path.
pub fn create_temp_directory(prefix: &str) -> Option<PathBuf> {
    #[cfg(feature = "chromeos")]
    if let Some(larger_tmp_dir) = get_chromeos_large_temp_dir() {
        return create_temporary_dir_in_dir(&larger_tmp_dir, prefix);
    }
    create_temporary_dir_in_dir(&get_temp_dir_unstripped(), prefix)
}

/// Returns the UTF-8 text as a file path string. The identity on Linux.
pub fn utf8_to_string_type(utf8: &str) -> String {
    utf8.to_string()
}

/// Returns the file path string as UTF-8. The identity on Linux.
pub fn string_type_to_utf8(stringtype: &str) -> String {
    stringtype.to_string()
}

/// Performs a best-effort cleanup of the directories under `dir` that match
/// `matcher` and are older than `older_than`. Only the directories are looked at,
/// not symbolic links. The age is the status-change time on Linux.
pub fn cleanup_directories_older_than(
    clock: &dyn Clock,
    dir: &Path,
    matcher: &str,
    older_than: TimeDelta,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        if !match_pattern(entry.file_name().as_bytes(), matcher.as_bytes()) {
            continue;
        }
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };

        // Delete the directories older than `older_than`.
        if creation_time(&metadata) + older_than < clock.now() {
            retry_file_operation(
                &mut delete_path_recursively,
                &path,
                RETRY_FILE_OPERATION_TRIES,
                RETRY_FILE_OPERATION_SLEEP,
            );
        }
    }
}

/// Returns `<cache_root>/url_fetcher_partial/<prefix>`, where `<prefix>` is the
/// first 16 bytes of the SHA-256 of `app_id`, as 32 lowercase hex characters. Gives
/// an empty path if `cache_root` or `app_id` is empty.
///
/// The hash makes any non-empty app ID a safe directory name on every platform.
pub fn get_partial_download_app_dir(
    primitives: &dyn Primitives,
    cache_root: &Path,
    app_id: &str,
) -> PathBuf {
    if cache_root.as_os_str().is_empty() || app_id.is_empty() {
        return PathBuf::new();
    }
    let digest = sha256(primitives, app_id.as_bytes());
    cache_root
        .join(URL_FETCHER_PARTIAL_DIR)
        .join(hex_encode_lower(&digest[..16]))
}

/// Returns `<app dir>/<lowercase_hash>`, or an empty path if `cache_root` or
/// `app_id` is empty, or if `expected_hash` is not a 64-character hexadecimal
/// SHA-256 string.
pub fn get_partial_download_dir(
    primitives: &dyn Primitives,
    cache_root: &Path,
    app_id: &str,
    expected_hash: &str,
) -> PathBuf {
    let app_dir = get_partial_download_app_dir(primitives, cache_root, app_id);
    if app_dir.as_os_str().is_empty()
        || expected_hash.len() != 64
        || !expected_hash.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return PathBuf::new();
    }
    app_dir.join(expected_hash.to_ascii_lowercase())
}

/// Deletes the directory of [`get_partial_download_app_dir`] for `app_id`, and
/// prunes `url_fetcher_partial` if it is empty. Does nothing if
/// `url_fetcher_partial` is a link. A linked app directory is removed without
/// being followed.
///
/// Callers must serialize this with the partial downloads under `cache_root`,
/// and `cache_root` must not be writable by less-privileged users.
pub fn purge_partial_downloads(primitives: &dyn Primitives, cache_root: &Path, app_id: &str) {
    let app_dir = get_partial_download_app_dir(primitives, cache_root, app_id);
    if app_dir.as_os_str().is_empty() {
        return;
    }
    let partial_root = cache_root.join(URL_FETCHER_PARTIAL_DIR);
    if is_link(&partial_root) {
        return;
    }
    if is_link(&app_dir) {
        retry_file_operation(
            &mut delete_file,
            &app_dir,
            RETRY_FILE_OPERATION_TRIES,
            RETRY_FILE_OPERATION_SLEEP,
        );
    } else if app_dir.exists() {
        retry_file_operation(
            &mut delete_path_recursively,
            &app_dir,
            RETRY_FILE_OPERATION_TRIES,
            RETRY_FILE_OPERATION_SLEEP,
        );
    }
    if partial_root.is_dir() {
        delete_empty_directory(&partial_root);
    }
}

/// Deletes the stale or invalid partial download entries under `cache_root`, and
/// prunes the empty app directories and `url_fetcher_partial`.
///
/// A download directory is stale when the modification time of `payload.part`
/// (or of the directory itself, if `payload.part` is missing) is older than
/// `cutoff`. A fresh directory without `payload.part` is kept. Links under
/// `url_fetcher_partial` are removed without being followed. Nothing is done if
/// `cache_root` is empty, or if `url_fetcher_partial` itself is a link.
///
/// Callers must serialize this with the partial downloads under `cache_root`,
/// and `cache_root` must not be writable by less-privileged users.
pub fn cleanup_stale_partial_downloads(cache_root: &Path, cutoff: Time) {
    if cache_root.as_os_str().is_empty() {
        return;
    }
    let partial_root = cache_root.join(URL_FETCHER_PARTIAL_DIR);
    if is_link(&partial_root) || !partial_root.is_dir() {
        return;
    }
    // A directory that cannot be read has no entries, as the C++ enumerator
    // gives none. The pruning below still runs.
    for app_entry in fs::read_dir(&partial_root).into_iter().flatten().flatten() {
        let app_path = app_entry.path();
        if is_link(&app_path) || !entry_is_directory(&app_entry) {
            delete_file(&app_path);
            continue;
        }
        for hash_entry in fs::read_dir(&app_path).into_iter().flatten().flatten() {
            let hash_path = hash_entry.path();
            if is_link(&hash_path) || !entry_is_directory(&hash_entry) {
                delete_file(&hash_path);
                continue;
            }
            let part_file = hash_path.join(PARTIAL_PAYLOAD_FILE_NAME);
            let should_delete = if is_link(&part_file) {
                true
            } else if let Ok(info) = fs::metadata(&part_file) {
                info.is_dir() || last_modified(&info) < cutoff
            } else {
                fs::metadata(&hash_path).map_or(true, |dir_info| last_modified(&dir_info) < cutoff)
            };
            if should_delete {
                delete_path_recursively(&hash_path);
            }
        }
        delete_empty_directory(&app_path);
    }
    delete_empty_directory(&partial_root);
}

/// Whether a directory entry is a directory, without following a link.
fn entry_is_directory(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|file_type| file_type.is_dir())
}

#[cfg(test)]
mod tests;
