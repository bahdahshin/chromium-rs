// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/updater/util/util.h` and `.cc`, and the POSIX and Linux functions
//! that `util.h` declares.
//!
//! The values that the C++ functions take from other files are parameters
//! here: the install directory (`GetInstallDirectory`), the product name and
//! the product id (branding macros), the updater version (`kUpdaterVersion`),
//! and the effective user. The logging and the thread pool of base are traits.
//! The functions that read the process command line take it as an argument.
//! See the crate documentation for what is still missing.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

use chrome_updater_6::tag::{parse, AppArgs, ErrorCode, TagArgs};
use chrome_updater_s1::constants::{
    APP_ARGS_SWITCH, EXECUTABLE_NAME, EXECUTABLE_SUFFIX, HANDOFF_SWITCH, INSTALL_SWITCH, UTF8_BOM,
};
use chrome_updater_s1::updater_scope::UpdaterScope;
use chromium_base::command_line::CommandLine;
use chromium_base::escape::{escape_query_param_value, unescape_binary_url_component_safe};
use chromium_base::strings::match_pattern;
use chromium_base::time::TimeDelta;
use components_update_client_s1::version::Version;
use components_zucchini_s2::utils::{delete_path_recursively, retry_file_operation};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The largest app id, in code units.
const MAX_APP_ID_LENGTH: usize = 256;

/// A code unit that can be checked by [`is_valid_app_id_impl`]: a byte or a
/// UTF-16 unit.
pub trait AppIdUnit: Copy + Into<u32> {}

impl AppIdUnit for u8 {}
impl AppIdUnit for u16 {}

/// `IsValidAppIdImpl`: non-empty, at most 256 printable ASCII code units, with
/// no slash or backslash, and not starting with a dot.
fn is_valid_app_id_impl<T: AppIdUnit>(app_id: &[T]) -> bool {
    let Some(&first) = app_id.first() else {
        return false;
    };
    let first_unit: u32 = first.into();
    app_id.len() <= MAX_APP_ID_LENGTH
        && app_id.iter().all(|&unit| {
            let unit: u32 = unit.into();
            // `base::IsAsciiPrintable`: the space through the tilde.
            (0x20..=0x7e).contains(&unit)
        })
        && !app_id.iter().any(|&unit| {
            let unit: u32 = unit.into();
            unit == u32::from(b'/') || unit == u32::from(b'\\')
        })
        && first_unit != u32::from(b'.')
}

/// `IsValidAppId(std::string_view)`.
pub fn is_valid_app_id(app_id: &[u8]) -> bool {
    is_valid_app_id_impl(app_id)
}

/// `IsValidAppId(std::wstring_view)`. A `wchar_t` of Windows is a UTF-16 code
/// unit.
pub fn is_valid_app_id_wide(app_id: &[u16]) -> bool {
    is_valid_app_id_impl(app_id)
}

/// The `operator<<` of `std::optional` in `util.h`. It writes `std::nullopt`
/// for an empty value, and the value otherwise.
pub struct OptionalDisplay<'a, T>(pub &'a Option<T>);

impl<T: fmt::Display> fmt::Display for OptionalDisplay<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => f.write_str("std::nullopt"),
            Some(value) => value.fmt(f),
        }
    }
}

/// The `operator<<` of an enum in `util.h`: writes the underlying value.
pub struct EnumDisplay<T: Copy + Into<i64>>(pub T);

impl<T: Copy + Into<i64>> fmt::Display for EnumDisplay<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value: i64 = self.0.into();
        write!(f, "{value}")
    }
}

/// An unsigned integer type that `to_signed_integral` accepts.
pub trait UnsignedIntegral: Copy {
    /// The signed type of the same width.
    type Signed;

    /// `value <= max(Signed) ? value : -1`.
    fn to_signed_or_minus_one(self) -> Self::Signed;
}

macro_rules! impl_unsigned_integral {
    ($($unsigned:ty => $signed:ty),* $(,)?) => {
        $(
            impl UnsignedIntegral for $unsigned {
                type Signed = $signed;

                fn to_signed_or_minus_one(self) -> $signed {
                    if self <= <$signed>::MAX as $unsigned {
                        self as $signed
                    } else {
                        -1
                    }
                }
            }
        )*
    };
}

impl_unsigned_integral!(u8 => i8, u16 => i16, u32 => i32, u64 => i64, usize => isize);

/// `ToSignedIntegral`: the signed value, or `-1` when it does not fit.
pub fn to_signed_integral<T: UnsignedIntegral>(value: T) -> T::Signed {
    value.to_signed_or_minus_one()
}

/// `CeilingDivide(m, n)`. The C++ template computes `ceil(m / n)` in double
/// precision, and this port does the same for `i64`.
pub fn ceiling_divide(m: i64, n: i64) -> i64 {
    (m as f64 / n as f64).ceil() as i64
}

/// `GetDownloadProgress`: the percentage of `downloaded_bytes` out of
/// `total_bytes`, clamped to 0 through 100, or `-1` when either is unknown or
/// the total is zero.
pub fn get_download_progress(downloaded_bytes: i64, total_bytes: i64) -> i32 {
    if downloaded_bytes == -1 || total_bytes == -1 || total_bytes == 0 {
        return -1;
    }
    let fraction = (downloaded_bytes as f64 / total_bytes as f64).clamp(0.0, 1.0);
    (100.0 * fraction) as i32
}

/// `GetFilesWithPredicate(dir, predicate)`: the files under `dir`, recursively,
/// that the predicate accepts. An empty `dir` gives no files.
///
/// Directories that cannot be read are skipped, as the C++ enumerator skips
/// them. Symbolic links are not followed, and they are not reported as files.
pub fn get_files_with_predicate(
    dir: &Path,
    mut predicate: impl FnMut(&Path) -> bool,
) -> Vec<PathBuf> {
    if dir.as_os_str().is_empty() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_files(dir, &mut predicate, &mut files);
    files
}

fn collect_files(dir: &Path, predicate: &mut impl FnMut(&Path) -> bool, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_files(&path, predicate, files);
        } else if file_type.is_file() && predicate(&path) {
            files.push(path);
        }
    }
}

/// `TagParsingResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagParsingResult {
    pub tag_args: Option<TagArgs>,
    pub error: ErrorCode,
}

impl Default for TagParsingResult {
    /// No tag args, and `kSuccess`, as the C++ default value.
    fn default() -> Self {
        Self {
            tag_args: None,
            error: ErrorCode::Success,
        }
    }
}

/// `GetTagArgsForCommandLine`: parses the `--install` tag, or the `--handoff`
/// tag, with the `--appargs` value. An empty tag gives no tag args.
pub fn get_tag_args_for_command_line(command_line: &CommandLine) -> TagParsingResult {
    let tag = if command_line.has_switch(INSTALL_SWITCH) {
        command_line.switch_value(INSTALL_SWITCH)
    } else {
        command_line.switch_value(HANDOFF_SWITCH)
    };
    if tag.is_empty() {
        return TagParsingResult::default();
    }
    let mut tag_args = TagArgs::default();
    let error = parse(
        tag,
        Some(command_line.switch_value(APP_ARGS_SWITCH)),
        &mut tag_args,
    );
    TagParsingResult {
        tag_args: Some(tag_args),
        error,
    }
}

/// `GetTagArgs()`. The C++ function reads the process command line, which the
/// caller passes here.
pub fn get_tag_args(command_line: &CommandLine) -> TagParsingResult {
    get_tag_args_for_command_line(command_line)
}

/// `GetAppArgs(app_id)`: the args of the app whose id matches without regard
/// to case. The C++ function reads the process command line, which the caller
/// passes here.
pub fn get_app_args(command_line: &CommandLine, app_id: &str) -> Option<AppArgs> {
    let tag_args = get_tag_args(command_line).tag_args?;
    tag_args
        .apps
        .iter()
        .find(|app_args| app_args.app_id.eq_ignore_ascii_case(app_id))
        .cloned()
}

/// `GetTagLanguage()`. The C++ function reads the process command line, which
/// the caller passes here.
pub fn get_tag_language(command_line: &CommandLine) -> String {
    get_tag_args(command_line)
        .tag_args
        .map(|tag_args| tag_args.language)
        .unwrap_or_default()
}

/// `GetDecodedInstallDataFromAppArgs(app_id)`: the installer data of the app,
/// unescaped. The data is bytes, so it is not a `String`. When the escaping is
/// invalid the C++ code gives an empty result, and so does the port.
pub fn get_decoded_install_data_from_app_args(command_line: &CommandLine, app_id: &str) -> Vec<u8> {
    let Some(app_args) = get_app_args(command_line, app_id) else {
        return Vec::new();
    };
    unescape_binary_url_component_safe(app_args.encoded_installer_data.as_bytes(), false)
        .unwrap_or_default()
}

/// `GetInstallDataIndexFromAppArgs(app_id)`. The C++ function reads the process
/// command line, which the caller passes here.
pub fn get_install_data_index_from_app_args(command_line: &CommandLine, app_id: &str) -> String {
    get_app_args(command_line, app_id)
        .map(|app_args| app_args.install_data_index)
        .unwrap_or_default()
}

/// `GetExecutableRelativePath()` (`linux_util.cc`): the name of the updater
/// executable in its install directory.
pub fn get_executable_relative_path() -> PathBuf {
    PathBuf::from(format!("{EXECUTABLE_NAME}{EXECUTABLE_SUFFIX}"))
}

/// `base::GetTempDir` on Linux: `$TMPDIR` when it is set and not empty, else
/// `/tmp`.
fn get_temp_dir() -> PathBuf {
    match std::env::var_os("TMPDIR") {
        Some(tmp) if !tmp.is_empty() => PathBuf::from(tmp),
        _ => PathBuf::from("/tmp"),
    }
}

/// `GetUpdaterTempDir()`. On Linux the C++ function is `base::GetTempDir`,
/// which always succeeds, so this always returns a path.
pub fn get_updater_temp_dir() -> Option<PathBuf> {
    Some(get_temp_dir())
}

/// `GetVersionedInstallDirectory(scope, version)`: the install directory of
/// `version`. The C++ function reads the directory with `GetInstallDirectory`
/// from `chrome/updater/util/path_util.h`, which is given here as
/// `install_directory`. The one-argument overload reads `kUpdaterVersion`, from
/// the generated `updater_version.h`, and is not ported.
pub fn get_versioned_install_directory(
    scope: UpdaterScope,
    version: &Version,
    install_directory: impl Fn(UpdaterScope) -> Option<PathBuf>,
) -> Option<PathBuf> {
    install_directory(scope).map(|path| path.join(version.get_string()))
}

/// `GetUpdaterExecutablePath(scope, version)`. See
/// [`get_versioned_install_directory`] for `install_directory`.
pub fn get_updater_executable_path(
    scope: UpdaterScope,
    version: &Version,
    install_directory: impl Fn(UpdaterScope) -> Option<PathBuf>,
) -> Option<PathBuf> {
    get_versioned_install_directory(scope, version, install_directory)
        .map(|path| path.join(get_executable_relative_path()))
}

/// `GetCrxCacheDirectory(scope)`: the `crx_cache` directory of the install
/// directory. See [`get_versioned_install_directory`] for `install_directory`.
pub fn get_crx_cache_directory(
    scope: UpdaterScope,
    install_directory: impl Fn(UpdaterScope) -> Option<PathBuf>,
) -> Option<PathBuf> {
    install_directory(scope).map(|path| path.join("crx_cache"))
}

/// `GetCrashDatabasePath(scope)`: the `Crashpad` directory of the version's
/// install directory. The C++ function reads `kUpdaterVersion`, which is passed
/// here as `version`. See [`get_versioned_install_directory`] for
/// `install_directory`.
pub fn get_crash_database_path(
    scope: UpdaterScope,
    version: &Version,
    install_directory: impl Fn(UpdaterScope) -> Option<PathBuf>,
) -> Option<PathBuf> {
    get_versioned_install_directory(scope, version, install_directory)
        .map(|path| path.join("Crashpad"))
}

/// `EnsureCrashDatabasePath(scope)`: [`get_crash_database_path`], created with
/// its parent directories, as `base::CreateDirectory` does. `None` when the
/// directory cannot be created.
pub fn ensure_crash_database_path(
    scope: UpdaterScope,
    version: &Version,
    install_directory: impl Fn(UpdaterScope) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let path = get_crash_database_path(scope, version, install_directory)?;
    fs::create_dir_all(&path).ok()?;
    Some(path)
}

/// The size at which `InitLogging` moves the log file aside: 1 MiB.
pub const LOG_ROTATE_AT_SIZE: i64 = 1024 * 1024;

/// The calls of `logging::InitLogging` and `logging::SetLogItems` that
/// `InitLogging` makes. `chromium-base` has no logging setup, so the caller
/// supplies them.
pub trait LoggingSetup {
    /// `logging::InitLogging(settings)` with `log_file_path` and `LOG_TO_ALL`.
    /// On Windows the system debug log is removed from the destinations, which
    /// is not ported.
    fn init_logging(&self, log_file_path: &Path);

    /// `logging::SetLogItems(enable_process_id, enable_thread_id,
    /// enable_timestamp, enable_tickcount)`.
    fn set_log_items(
        &self,
        enable_process_id: bool,
        enable_thread_id: bool,
        enable_timestamp: bool,
        enable_tickcount: bool,
    );
}

/// `InitLogging(updater_scope)`. `log_file` is the result of `GetLogFilePath`,
/// which is in `chrome/updater/util/path_util.h` and is passed here. When it is
/// `None` the C++ function logs an error and returns, and so does this one.
///
/// The directory of the log file is created, and the log file is renamed to
/// `<name>.old` when it is at least [`LOG_ROTATE_AT_SIZE`] bytes. Then logging
/// starts, with the process id, the thread id and the timestamp.
pub fn init_logging(log_file: Option<PathBuf>, logging: &impl LoggingSetup) {
    let Some(log_file) = log_file else {
        return;
    };
    if let Some(parent) = log_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // `base::GetFileSize` gives nothing when the file cannot be read.
    if let Ok(metadata) = fs::metadata(&log_file) {
        let size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
        if size >= LOG_ROTATE_AT_SIZE {
            let mut old = log_file.clone().into_os_string();
            old.push(".old");
            let _ = fs::rename(&log_file, PathBuf::from(old));
        }
    }
    logging.init_logging(&log_file);
    logging.set_log_items(true, true, true, false);
}

/// The calls of `base::ThreadPoolInstance` that `InitializeThreadPool` makes.
/// `chromium-base` has no thread pool, so the caller supplies them.
pub trait ThreadPoolSetup {
    /// `base::ThreadPoolInstance::Create(name)`.
    fn create(&self, name: &str);

    /// `base::ThreadPoolInstance::Get()->Start(init_params)`, with the given
    /// number of foreground threads and the default parameters otherwise.
    fn start(&self, max_num_foreground_threads: usize);
}

/// `InitializeThreadPool(name)`. The foreground thread count is the larger of
/// three and one less than the number of processors, as
/// `base::ThreadPoolInstance::StartWithDefaultParams` computes it.
/// `number_of_processors` is `base::SysInfo::NumberOfProcessors()`.
pub fn initialize_thread_pool(
    name: &str,
    number_of_processors: usize,
    pool: &impl ThreadPoolSetup,
) {
    pool.create(name);
    pool.start(std::cmp::max(3, number_of_processors.saturating_sub(1)));
}

/// `GetUpdaterUserAgent(updater_version)`. The C++ function takes
/// `PRODUCT_FULLNAME_STRING`, a branding macro, which is passed here as
/// `product_full_name`.
pub fn get_updater_user_agent(product_full_name: &str, updater_version: &Version) -> String {
    format!("{product_full_name} {}", updater_version.get_string())
}

/// `AppendQueryParameter(url, name, value)`: a new URL with `name=value`
/// appended to its query. A `&` separates it from a query that is present.
/// The name and the value are escaped as query parameter values. `deps` are
/// the URL functions of [`GURL`], as the C++ code takes them from its own build.
pub fn append_query_parameter<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    name: &str,
    value: &str,
) -> GURL {
    let mut query = url.get_query();
    if !query.is_empty() {
        query.push(b'&');
    }
    query.extend_from_slice(escape_query_param_value(name.as_bytes(), true).as_bytes());
    query.push(b'=');
    query.extend_from_slice(escape_query_param_value(value.as_bytes(), true).as_bytes());
    let mut replacements = Replacements::<u8>::default();
    replacements.set_query_str(query.as_slice());
    url.replace_components(deps, &replacements)
}

/// `WrongUser(scope)` (`posix_util.cc`). The C++ function reads `geteuid()`,
/// which this crate does not call, so the caller passes whether the effective
/// user is root.
pub fn wrong_user(scope: UpdaterScope, effective_user_is_root: bool) -> bool {
    (scope == UpdaterScope::System) != effective_user_is_root
}

/// `EulaAccepted(app_ids)` (`posix_util.cc`). On POSIX there is no way for an
/// app to mark the EULA as accepted, so this is always false.
pub fn eula_accepted(_app_ids: &[String]) -> bool {
    false
}

/// `MigrateLegacyUpdaters(scope, register_callback)` (`linux_util.cc`). Linux
/// has no legacy updater, so nothing is registered and the result is true. The
/// callback takes a `RegistrationRequest`, which no crate ports, so its
/// argument type is a parameter here.
pub fn migrate_legacy_updaters<R>(
    _scope: UpdaterScope,
    _register_callback: impl FnMut(&R),
) -> bool {
    true
}

/// A file in `directory` with an unused name, opened for writing and created
/// with mode 0600, as `mkstemp` does. The name is made from the process id, the
/// time and a counter.
fn create_and_open_temporary_file_in_dir(directory: &Path) -> Option<(PathBuf, fs::File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..100 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let count = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let path = directory.join(format!("tmp{:x}{nanos:x}{count:x}", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Some((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// `WriteInstallerDataToTempFile(directory, installer_data)`: writes the
/// installer data, with a UTF-8 byte order mark, to a new file in `directory`.
/// `None` when the directory does not exist, when the data is empty, or when
/// the file cannot be written.
pub fn write_installer_data_to_temp_file(
    directory: &Path,
    installer_data: &[u8],
) -> Option<PathBuf> {
    if !directory.is_dir() {
        return None;
    }
    if installer_data.is_empty() {
        return None;
    }
    let (path, mut file) = create_and_open_temporary_file_in_dir(directory)?;
    let mut contents = Vec::with_capacity(UTF8_BOM.len() + installer_data.len());
    contents.extend_from_slice(UTF8_BOM);
    contents.extend_from_slice(installer_data);
    file.write_all(&contents).ok()?;
    Some(path)
}

/// `DeleteExcept(except)`: deletes the other files and directories in the
/// directory of `except`, each with two tries 100 ms apart. Returns false only
/// when `except` is `None`, as the C++ function does: a failed delete is only
/// logged there. An entry is kept only when its path equals `except`.
pub fn delete_except(except: Option<&Path>) -> bool {
    let Some(except) = except else {
        return false;
    };
    let dir = match except.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            // The path is compared as the C++ compares its `FilePath`s: the
            // directory of a bare file name is `.`, so the entry is `./name`.
            let item = dir.join(entry.file_name());
            if item == except {
                continue;
            }
            let _deleted = retry_file_operation(
                &mut delete_path_recursively,
                &item,
                2,
                TimeDelta::from_millis(100),
            );
        }
    }
    true
}

/// `EnumerateUpdateClientTempDirectories(scope, callback)`: calls `callback` for
/// each directory in the temporary directory whose name matches one of the
/// update client patterns for the product. The C++ function uses `kProdId`, a
/// branding macro, which is passed as `prod_id`. The scope is not used on
/// Linux.
pub fn enumerate_update_client_temp_directories(
    _scope: UpdaterScope,
    prod_id: &str,
    callback: impl FnMut(&Path),
) {
    enumerate_update_client_temp_directories_in(&get_temp_dir(), prod_id, callback);
}

/// [`enumerate_update_client_temp_directories`] in the directory `temp_dir`
/// instead of the temporary directory.
pub fn enumerate_update_client_temp_directories_in(
    temp_dir: &Path,
    prod_id: &str,
    mut callback: impl FnMut(&Path),
) {
    for matcher in [
        "_chrome_url_fetcher_",
        "_chrome_Unpacker_BeginUnzipping",
        "_chrome_BITS_",
    ] {
        let pattern = format!("*{prod_id}{matcher}*");
        let Ok(entries) = fs::read_dir(temp_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let is_dir = entry.file_type().is_ok_and(|file_type| file_type.is_dir());
            if is_dir && match_pattern(entry.file_name().as_encoded_bytes(), pattern.as_bytes()) {
                callback(&entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_updater_s1::constants::{SESSION_ID_SWITCH, SILENT_SWITCH};
    use std::cell::RefCell;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// `Util.CeilingDivide`.
    #[test]
    fn ceiling_divide_test() {
        assert_eq!(ceiling_divide(0, 1), 0);
        assert_eq!(ceiling_divide(1, 2), 1);
        assert_eq!(ceiling_divide(1, 1), 1);
        assert_eq!(ceiling_divide(3, 2), 2);
        assert_eq!(ceiling_divide(5, 3), 2);
        assert_eq!(ceiling_divide(4, 2), 2);
        assert_eq!(ceiling_divide(-1, 2), 0);
        assert_eq!(ceiling_divide(-1, 1), -1);
        assert_eq!(ceiling_divide(-3, 2), -1);
        assert_eq!(ceiling_divide(-5, 3), -1);
        assert_eq!(ceiling_divide(-2, 1), -2);
        assert_eq!(ceiling_divide(-4, 2), -2);
        assert_eq!(ceiling_divide(1, -2), 0);
        assert_eq!(ceiling_divide(1, -1), -1);
        assert_eq!(ceiling_divide(3, -2), -1);
        assert_eq!(ceiling_divide(5, -3), -1);
        assert_eq!(ceiling_divide(2, -1), -2);
        assert_eq!(ceiling_divide(4, -2), -2);
        assert_eq!(ceiling_divide(-0, -1), 0);
        assert_eq!(ceiling_divide(-1, -2), 1);
        assert_eq!(ceiling_divide(-1, -1), 1);
        assert_eq!(ceiling_divide(-3, -2), 2);
        assert_eq!(ceiling_divide(-5, -3), 2);
        assert_eq!(ceiling_divide(-4, -2), 2);
    }

    /// `WinUtil.GetDownloadProgress`.
    #[test]
    fn get_download_progress_test() {
        assert_eq!(get_download_progress(0, 50), 0);
        assert_eq!(get_download_progress(12, 50), 24);
        assert_eq!(get_download_progress(25, 50), 50);
        assert_eq!(get_download_progress(50, 50), 100);
        assert_eq!(get_download_progress(0, -1), -1);
        assert_eq!(get_download_progress(-1, -1), -1);
        assert_eq!(get_download_progress(50, 0), -1);
    }

    /// `Util.ToSignedIntegral`.
    #[test]
    fn to_signed_integral_test() {
        assert_eq!(to_signed_integral(0u8), 0);
        assert_eq!(to_signed_integral(0x7Fu8), 0x7F);
        assert_eq!(to_signed_integral(0x80u8), -1);
        assert_eq!(to_signed_integral(0u32), 0);
        assert_eq!(to_signed_integral(1357u32), 1357);
        assert_eq!(to_signed_integral(0x7FFF_FFFFu32), 0x7FFF_FFFF);
        assert_eq!(to_signed_integral(0x8000_0000u32), -1);
        assert_eq!(to_signed_integral(0xFFFF_FFFFu32), -1);
        assert_eq!(
            to_signed_integral(0x7FFF_FFFF_FFFF_FFFFu64),
            0x7FFF_FFFF_FFFF_FFFF
        );
        assert_eq!(to_signed_integral(0x8000_0000_0000_0000u64), -1);
    }

    #[derive(Clone, Copy)]
    enum TestEnum {
        Value1 = 0,
        Value2 = 5,
        Value3 = 6,
    }

    impl From<TestEnum> for i64 {
        fn from(value: TestEnum) -> i64 {
            value as i64
        }
    }

    /// `Util.StreamEnumValue`.
    #[test]
    fn stream_enum_value() {
        let output = format!(
            "First: {}, second: {}, third: {}",
            EnumDisplay(TestEnum::Value1),
            EnumDisplay(TestEnum::Value2),
            EnumDisplay(TestEnum::Value3)
        );
        assert_eq!(output, "First: 0, second: 5, third: 6");
    }

    /// `Util.OptionalBaseInsertion`.
    #[test]
    fn optional_base_insertion() {
        let mut file_path: Option<String> = None;
        assert_eq!(OptionalDisplay(&file_path).to_string(), "std::nullopt");
        file_path = Some("test".to_owned());
        assert_eq!(OptionalDisplay(&file_path).to_string(), "test");
    }

    /// `Util.IsValidAppId`.
    #[test]
    fn is_valid_app_id_test() {
        for valid in [
            "COM.GOOGLE.CHROME",
            "{8A69F345-C564-463C-AFF1-A69D9E530F96}",
        ] {
            assert!(is_valid_app_id(valid.as_bytes()));
            let wide: Vec<u16> = valid.encode_utf16().collect();
            assert!(is_valid_app_id_wide(&wide));
        }
        let long_app_id = "a".repeat(257);
        let invalid = [
            "",
            long_app_id.as_str(),
            "a/b",
            "a\\b",
            "..",
            ".",
            "../a",
            "a/../b",
            "a\\..\\b",
            "/",
            "\\",
            "/a",
            "\\a",
            "a\tb",
            "a\nb",
            "a\rb",
            "a\x01b",
            "a\x7fb",
            "a\u{e9}b",
        ];
        for app_id in invalid {
            assert!(!is_valid_app_id(app_id.as_bytes()), "app id {app_id:?}");
            let wide: Vec<u16> = app_id.encode_utf16().collect();
            assert!(!is_valid_app_id_wide(&wide), "app id {app_id:?}");
        }
    }

    /// `UtilTagArgsTest.AppArgsAndAP`, for both the install and the handoff
    /// switch. The C++ test sets the process command line, which is passed here.
    #[test]
    fn app_args_and_ap() {
        for tag_switch in [INSTALL_SWITCH, HANDOFF_SWITCH] {
            let mut command_line = CommandLine::from_argv(["updater"]);
            command_line.append_switch(
                tag_switch,
                "appguid=8a69f345-c564-463c-aff1-a69d9e530f96&appname=TestApp&ap=TestAP",
            );
            assert_eq!(get_app_args(&command_line, "NonExistentAppId"), None);
            let app_args = get_app_args(&command_line, "8a69f345-c564-463c-aff1-a69d9e530f96")
                .expect("the app is in the tag");
            assert_eq!(app_args.app_id, "8a69f345-c564-463c-aff1-a69d9e530f96");
            assert_eq!(app_args.app_name, "TestApp");
        }
    }

    /// `UtilTagArgsTest.GetTagArgsForCommandLine`, for both the install and the
    /// handoff switch.
    #[test]
    fn get_tag_args_for_command_line_test() {
        for tag_switch in [INSTALL_SWITCH, HANDOFF_SWITCH] {
            let mut command_line = CommandLine::from_argv(["my.exe"]);
            command_line.append_switch(tag_switch, "appguid={8a69}&appname=Chrome");
            command_line.append_switch(
                APP_ARGS_SWITCH,
                "&appguid={8a69}&installerdata=%7B%22homepage%22%3A%22http%3A%2F%2Fwww.google.com%",
            );
            command_line.append_switch(SILENT_SWITCH, "");
            command_line.append_switch(SESSION_ID_SWITCH, "{123-456}");
            let result = get_tag_args_for_command_line(&command_line);
            assert_eq!(result.error, ErrorCode::Success);
            let tag_args = result.tag_args.expect("the tag is parsed");
            assert_eq!(tag_args.apps.len(), 1);
            assert_eq!(tag_args.apps[0].app_id, "{8a69}");
            assert_eq!(tag_args.apps[0].app_name, "Chrome");
            assert_eq!(
                tag_args.apps[0].encoded_installer_data,
                "%7B%22homepage%22%3A%22http%3A%2F%2Fwww.google.com%"
            );
        }
    }

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    /// A unique directory for one test.
    fn unique_temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "device-bluetooth-s4-util-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the test directory");
        dir
    }

    /// `FilePath::MatchesFinalExtension`: the final extension of `path`, with
    /// its dot, equals `extension` without regard to case. An empty extension
    /// matches a path with no final extension.
    fn matches_final_extension(path: &Path, extension: &str) -> bool {
        let final_extension = path
            .extension()
            .map(|ext| format!(".{}", ext.to_string_lossy()))
            .unwrap_or_default();
        final_extension.eq_ignore_ascii_case(extension)
    }

    /// `Util.GetFilesWithPredicate`: three files in the directory and in two
    /// subdirectories, each with the extension when there is one. The temporary
    /// file has a final extension of its own, as the C++ temporary file does,
    /// so an empty extension matches none of them.
    #[test]
    fn get_files_with_predicate_test() {
        assert!(get_files_with_predicate(Path::new(""), |_| true).is_empty());
        for extension in [".log", ""] {
            let root = unique_temp_dir();
            for dir in [root.clone(), root.join("SubDir1"), root.join("SubDir2")] {
                fs::create_dir_all(&dir).expect("create the subdirectory");
                let file = dir.join("org.chromium.Chromium.tmp");
                fs::write(&file, b"").expect("create the file");
                if !extension.is_empty() {
                    fs::write(
                        dir.join(format!("org.chromium.Chromium.tmp{extension}")),
                        b"",
                    )
                    .expect("create the file with the extension");
                }
            }
            let found =
                get_files_with_predicate(&root, |path| matches_final_extension(path, extension));
            let expected = if extension.is_empty() { 0 } else { 3 };
            assert_eq!(found.len(), expected, "extension {extension:?}");
            let _ = fs::remove_dir_all(&root);
        }
    }

    /// `Util.WriteInstallerDataToTempFile`. The C++ test uses the module
    /// directory, which is not a fixed place for this crate, so a new directory
    /// is used.
    #[test]
    fn write_installer_data_to_temp_file_test() {
        let directory = unique_temp_dir();
        assert_eq!(write_installer_data_to_temp_file(&directory, b""), None);

        let installer_data = br#"{"distribution":{"msi":true,"allow_downgrade":false}}"#;
        assert_eq!(
            write_installer_data_to_temp_file(
                &directory.join("NonExistentDirectory"),
                installer_data
            ),
            None
        );

        let installer_data_file = write_installer_data_to_temp_file(&directory, installer_data)
            .expect("the installer data is written");
        let contents = fs::read(&installer_data_file).expect("the file is read");
        assert_eq!(contents, [UTF8_BOM, installer_data.as_slice()].concat());
        fs::remove_file(&installer_data_file).expect("the file is deleted");
        let _ = fs::remove_dir_all(&directory);
    }

    /// `Util.GetCrashDatabasePath`, with a fake install directory.
    #[test]
    fn get_crash_database_path_test() {
        let version = Version::parse("1.2.3.4");
        let path = get_crash_database_path(UpdaterScope::User, &version, |_| {
            Some(PathBuf::from("/install"))
        })
        .expect("the path is known");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("Crashpad")
        );
        assert_eq!(path, PathBuf::from("/install/1.2.3.4/Crashpad"));
        assert_eq!(
            get_crash_database_path(UpdaterScope::User, &version, |_| None),
            None
        );
    }

    /// `Util.GetCrxCacheDirectory`, with a fake install directory.
    #[test]
    fn get_crx_cache_directory_test() {
        let path = get_crx_cache_directory(UpdaterScope::User, |_| Some(PathBuf::from("/install")))
            .expect("the path is known");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("crx_cache")
        );
    }

    /// Creates the files that the C++ `SetupMockUpdater` creates: an empty
    /// file at `mock_updater_path`, and the mock files in its directory and in
    /// three subdirectories.
    fn setup_mock_updater(mock_updater_path: &Path) {
        let updater_dir = mock_updater_path
            .parent()
            .expect("the path has a directory");
        let name = mock_updater_path.file_name().expect("the path has a name");
        for dir in [
            updater_dir.to_path_buf(),
            updater_dir.join("1.2.3.4"),
            updater_dir.join("Download"),
            updater_dir.join("Install"),
        ] {
            fs::create_dir_all(&dir).expect("the directory is created");
            for file_name in [name, std::ffi::OsStr::new("mock.executable")] {
                fs::write(dir.join(file_name), b"").expect("the file is written");
            }
        }
    }

    /// `test::ExpectOnlyMockUpdater`: the mock updater is the only entry of its
    /// directory.
    fn expect_only_mock_updater(mock_updater_path: &Path) {
        assert!(mock_updater_path.exists());
        let entries: Vec<PathBuf> = fs::read_dir(mock_updater_path.parent().expect("a directory"))
            .expect("the directory is read")
            .flatten()
            .map(|entry| entry.path())
            .collect();
        assert_eq!(entries, vec![mock_updater_path.to_path_buf()]);
    }

    /// `Util.DeleteExcept`.
    #[test]
    fn delete_except_test() {
        assert!(!delete_except(None));

        let root = unique_temp_dir();
        let except_executable = root.join("except_executable.executable");
        setup_mock_updater(&except_executable);
        assert!(delete_except(Some(&except_executable)));
        expect_only_mock_updater(&except_executable);
        let _ = fs::remove_dir_all(&root);
    }

    /// `Util.EnumerateUpdateClientTempDirectories`. The C++ test uses `kProdId`,
    /// which is a branding macro with no value in this tree, so a fixed stand-in
    /// product id is used. The test runs in a new directory, not in the shared
    /// temporary directory.
    #[test]
    fn enumerate_update_client_temp_directories_test() {
        const PROD_ID: &str = "device-bluetooth-s4 product";
        let root = unique_temp_dir();
        let mut found = Vec::new();
        enumerate_update_client_temp_directories_in(&root, PROD_ID, |dir| {
            found.push(dir.to_path_buf());
        });
        assert!(found.is_empty());

        for matcher in [
            "chrome_url_fetcher_",
            "chrome_Unpacker_BeginUnzipping",
            "chrome_BITS_",
            "BazBar",
        ] {
            fs::create_dir_all(root.join(format!("{PROD_ID}_{matcher}1")))
                .expect("the directory is created");
        }

        let mut count = 0;
        enumerate_update_client_temp_directories_in(&root, PROD_ID, |dir| {
            count += 1;
            fs::remove_dir_all(dir).expect("the directory is deleted");
        });
        assert_eq!(count, 3);
        let _ = fs::remove_dir_all(&root);
    }

    /// `Util.GetUpdaterTempDir`: the Linux temporary directory.
    #[test]
    fn get_updater_temp_dir_test() {
        let expected = match std::env::var_os("TMPDIR") {
            Some(tmp) if !tmp.is_empty() => PathBuf::from(tmp),
            _ => PathBuf::from("/tmp"),
        };
        assert_eq!(get_updater_temp_dir(), Some(expected));
    }

    /// `GetExecutableRelativePath()` on Linux: the executable name with the
    /// empty suffix.
    #[test]
    fn get_executable_relative_path_test() {
        assert_eq!(get_executable_relative_path(), PathBuf::from("updater"));
    }

    /// `WrongUser(scope)` on POSIX: a system updater must run as root, and a
    /// user updater must not.
    #[test]
    fn wrong_user_test() {
        assert!(wrong_user(UpdaterScope::System, false));
        assert!(!wrong_user(UpdaterScope::System, true));
        assert!(wrong_user(UpdaterScope::User, true));
        assert!(!wrong_user(UpdaterScope::User, false));
    }

    /// `EulaAccepted` on POSIX: never accepted.
    #[test]
    fn eula_accepted_test() {
        assert!(!eula_accepted(&["app".to_owned()]));
        assert!(!eula_accepted(&[]));
    }

    /// `MigrateLegacyUpdaters` on Linux: true, and nothing is registered.
    #[test]
    fn migrate_legacy_updaters_test() {
        let mut registered = 0;
        assert!(migrate_legacy_updaters(UpdaterScope::User, |_: &()| {
            registered += 1;
        }));
        assert_eq!(registered, 0);
    }

    /// `GetUpdaterUserAgent`: the product name, a space, and the version.
    #[test]
    fn get_updater_user_agent_test() {
        let version = Version::parse("1.2.3.4");
        assert_eq!(
            get_updater_user_agent("Product", &version),
            "Product 1.2.3.4"
        );
    }

    /// `AppendQueryParameter`. The URL is parsed with the URL parser, which adds
    /// the `/` after the host, so the specs are the ones that GURL gives.
    #[test]
    fn append_query_parameter_test() {
        let deps = url_parse_s1::Url::default();
        let url = url_parse_s1::gurl("http://example.com");
        let appended = append_query_parameter(&deps, &url, "name", "value");
        assert_eq!(appended.spec(), b"http://example.com/?name=value");

        let url = url_parse_s1::gurl("http://example.com?x=y");
        let appended = append_query_parameter(&deps, &url, "name", "value");
        assert_eq!(appended.spec(), b"http://example.com/?x=y&name=value");
    }

    /// A logging setup that records its calls.
    #[derive(Default)]
    struct RecordingLogging {
        log_file_paths: RefCell<Vec<PathBuf>>,
        log_items: RefCell<Vec<(bool, bool, bool, bool)>>,
    }

    impl LoggingSetup for RecordingLogging {
        fn init_logging(&self, log_file_path: &Path) {
            self.log_file_paths
                .borrow_mut()
                .push(log_file_path.to_path_buf());
        }

        fn set_log_items(&self, pid: bool, tid: bool, timestamp: bool, tickcount: bool) {
            self.log_items
                .borrow_mut()
                .push((pid, tid, timestamp, tickcount));
        }
    }

    /// `InitLogging`: the log file is rotated at 1 MiB, and logging starts with
    /// the process id, the thread id and the timestamp.
    #[test]
    fn init_logging_test() {
        let root = unique_temp_dir();
        let log_file = root.join("logs").join("updater.log");

        let logging = RecordingLogging::default();
        init_logging(None, &logging);
        assert!(logging.log_file_paths.borrow().is_empty());

        init_logging(Some(log_file.clone()), &logging);
        assert!(root.join("logs").is_dir());
        assert_eq!(*logging.log_file_paths.borrow(), vec![log_file.clone()]);
        assert_eq!(*logging.log_items.borrow(), vec![(true, true, true, false)]);

        // A file of exactly the rotation size is moved aside.
        let file = fs::File::create(&log_file).expect("the log file is created");
        file.set_len(LOG_ROTATE_AT_SIZE as u64)
            .expect("the log file is sized");
        init_logging(Some(log_file.clone()), &logging);
        assert!(!log_file.exists());
        assert!(root.join("logs").join("updater.log.old").exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// The thread pool calls of `InitializeThreadPool`.
    #[derive(Default)]
    struct RecordingThreadPool {
        calls: RefCell<Vec<String>>,
    }

    impl ThreadPoolSetup for RecordingThreadPool {
        fn create(&self, name: &str) {
            self.calls.borrow_mut().push(format!("create {name}"));
        }

        fn start(&self, max_num_foreground_threads: usize) {
            self.calls
                .borrow_mut()
                .push(format!("start {max_num_foreground_threads}"));
        }
    }

    /// `InitializeThreadPool`: at least three foreground threads, and one less
    /// than the number of processors when there are more.
    #[test]
    fn initialize_thread_pool_test() {
        for (processors, threads) in [(0, 3), (1, 3), (4, 3), (5, 4), (16, 15)] {
            let pool = RecordingThreadPool::default();
            initialize_thread_pool("updater", processors, &pool);
            assert_eq!(
                *pool.calls.borrow(),
                vec!["create updater".to_owned(), format!("start {threads}")],
                "{processors} processors"
            );
        }
    }
}
