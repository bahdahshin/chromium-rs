// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Setup of the NSS library: its databases, its password callback and its
//! singletons. The C++ singletons are held by an [`NssContext`] that the caller
//! keeps, instead of a process-wide static.
//!
//! The C++ `LOG` and `VLOG` statements are left out. `LOG(FATAL)` is a panic.

use crate::nss_api::{AlgorithmOid, NssLibrary};
use crate::nss_crypto_module_delegate::CryptoModuleBlockingPasswordDelegate;
use crate::platform::Platform;
use crate::scoped_nss_types::ScopedPK11Slot;
use chromium_base::time::{Time, TimeDelta};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

/// The text up to the first NUL, as a C string gives it.
fn c_str_part(text: &str) -> &str {
    text.split('\0').next().unwrap_or_default()
}

/// `FilePath::StripTrailingSeparators`: removes the separators at the end of
/// `path`, but keeps a root. Other separators and `.` components are not
/// changed.
fn strip_trailing_separators(path: PathBuf) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = path.as_os_str().as_bytes();
        let mut end = bytes.len();
        while end > 1 && bytes[end - 1] == b'/' {
            end -= 1;
        }
        if end == bytes.len() {
            return path;
        }
        PathBuf::from(std::ffi::OsStr::from_bytes(&bytes[..end]))
    }
    #[cfg(not(unix))]
    {
        path
    }
}

/// `base::nix::GetXDGDirectory`: the variable `env_name` if it is not empty (even
/// if it is relative), else `fallback_dir` under the home directory. Trailing
/// separators are removed, as `FilePath::StripTrailingSeparators` does.
fn xdg_directory(platform: &dyn Platform, env_name: &str, fallback_dir: &str) -> PathBuf {
    let path = match platform.env_var(env_name) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => platform.home_dir().unwrap_or_default().join(fallback_dir),
    };
    strip_trailing_separators(path)
}

/// `GetXdgDataNssdbDirectory`.
fn get_xdg_data_nssdb_directory(platform: &dyn Platform) -> PathBuf {
    xdg_directory(platform, "XDG_DATA_HOME", ".local/share").join("pki/nssdb")
}

/// `GetHomeNssdbDirectory`. Empty if there is no home directory.
fn get_home_nssdb_directory(platform: &dyn Platform) -> PathBuf {
    match platform.home_dir() {
        Some(home) if !home.as_os_str().is_empty() => home.join(".pki/nssdb"),
        _ => PathBuf::new(),
    }
}

/// `GetDefaultNSSConfigDirectory`: `~/.pki/nssdb` if it exists, else the XDG
/// data directory.
pub fn get_default_nss_config_directory(platform: &dyn Platform) -> PathBuf {
    let nssdb_home = get_home_nssdb_directory(platform);
    if !nssdb_home.as_os_str().is_empty() && platform.directory_exists(&nssdb_home) {
        return nssdb_home;
    }
    get_xdg_data_nssdb_directory(platform)
}

/// `PrepareDefaultConfigDirectory`. Creates the directory. Returns an empty
/// path if that fails.
fn prepare_default_config_directory(platform: &dyn Platform) -> PathBuf {
    let dir = get_default_nss_config_directory(platform);
    if dir.as_os_str().is_empty() {
        return dir;
    }
    if !platform.create_directory(&dir) {
        return PathBuf::new();
    }
    dir
}

/// `GetInitialConfigDirectory`. ChromeOS has no default directory here.
fn get_initial_config_directory(platform: &dyn Platform) -> PathBuf {
    if platform.is_chromeos() {
        PathBuf::new()
    } else {
        prepare_default_config_directory(platform)
    }
}

/// `PKCS11PasswordFunc`: the password for the token `token_name`, or `None` if the
/// user cancelled or there is no delegate. Stops at the first NUL, as the C
/// string copy does.
pub fn pkcs11_password_func(
    delegate: Option<&dyn CryptoModuleBlockingPasswordDelegate>,
    token_name: &str,
    retry: bool,
) -> Option<String> {
    let delegate = delegate?;
    let mut cancelled = false;
    let mut password = delegate.request_password(token_name, retry, &mut cancelled);
    if cancelled {
        return None;
    }
    let result = c_str_part(&password).to_owned();
    // The C++ code overwrites the password after copying it.
    let zeros = "\0".repeat(password.len());
    password.replace_range(.., &zeros);
    Some(result)
}

/// `CrashOnNSSInitFailure`.
///
/// # Panics
///
/// Always panics, as `LOG(FATAL)` does.
pub fn crash_on_nss_init_failure<N: NssLibrary>(nss: &N) -> ! {
    panic!(
        "nss_error={}, os_error={}",
        nss.error_code(),
        nss.os_error_code()
    );
}

/// `PRTimeToBaseTime`: converts from the NSS time, which counts from 1970.
pub fn prtime_to_base_time(prtime: i64) -> Time {
    let epoch = Time::UNIX_EPOCH.since_origin().in_micros();
    Time::from_origin(TimeDelta::from_micros(prtime.wrapping_add(epoch)))
}

/// `BaseTimeToPRTime`: converts to the NSS time, which counts from 1970.
pub fn base_time_to_prtime(time: Time) -> i64 {
    let epoch = Time::UNIX_EPOCH.since_origin().in_micros();
    time.since_origin().in_micros().wrapping_sub(epoch)
}

/// `LoadNSSModule`. Returns `None` if the module does not load.
pub fn load_nss_module<N: NssLibrary>(
    nss: &N,
    name: &str,
    library_path: &str,
    params: Option<&str>,
) -> Option<N::Module> {
    let modparams = format!(
        "name=\"{}\" library=\"{}\" {}",
        c_str_part(name),
        c_str_part(library_path),
        params.map(c_str_part).unwrap_or_default()
    );
    let module = nss.load_user_module(c_str_part(&modparams))?;
    if !nss.module_loaded(&module) {
        nss.destroy_module(module);
        return None;
    }
    Some(module)
}

/// `GetNSSErrorMessage`: the text of the last NSS error, or its number if there
/// is no text.
pub fn get_nss_error_message<N: NssLibrary>(nss: &N) -> String {
    match nss.error_text() {
        Some(text) => text,
        None => format!("NSS error code: {}", nss.error_code()),
    }
}

/// `NSSInitSingleton`: the state after NSS is set up. It holds the software
/// databases that are open.
pub struct NssInitSingleton<N: NssLibrary> {
    slot_map: Mutex<BTreeMap<PathBuf, N::Slot>>,
}

impl<N: NssLibrary> NssInitSingleton<N> {
    /// Opens the database at `path`, or returns a new reference to the slot if it
    /// is already open. Tries up to ten times. Returns `None` on failure.
    pub fn open_software_nss_db(
        &self,
        nss: &N,
        path: &Path,
        description: &str,
    ) -> ScopedPK11Slot<N> {
        let mut slot_map = self.slot_map.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(stored) = slot_map.get(path) {
            return Some(nss.reference_slot(stored));
        }
        let modspec = format!(
            "configDir='sql:{}' tokenDescription='{}'",
            c_str_part(&path.to_string_lossy()),
            c_str_part(description)
        );
        let mut db_slot = None;
        let mut attempts = 0;
        while db_slot.is_none() && attempts < 10 {
            db_slot = nss.open_user_db(c_str_part(&modspec));
            attempts += 1;
        }
        if let Some(db) = db_slot.as_ref() {
            if nss.need_user_init(db) {
                nss.init_pin(db);
            }
            slot_map.insert(path.to_path_buf(), nss.reference_slot(db));
        }
        db_slot
    }

    /// Closes `slot` if it is one of the open databases. Returns true on success.
    pub fn close_software_nss_db(&self, nss: &N, slot: Option<&N::Slot>) -> bool {
        let Some(slot) = slot else {
            return false;
        };
        let mut slot_map = self.slot_map.lock().unwrap_or_else(PoisonError::into_inner);
        let slot_id = nss.slot_id(slot);
        let found = slot_map
            .iter()
            .find(|(_, stored)| nss.slot_id(stored) == slot_id)
            .map(|(path, _)| path.clone());
        match found {
            Some(path) => {
                slot_map.remove(&path);
                nss.close_user_db(slot)
            }
            None => false,
        }
    }
}

/// The NSS setup for one process. Holds the library and the platform, and the
/// state that the C++ singletons hold.
pub struct NssContext<N: NssLibrary, P: Platform> {
    nss: N,
    platform: P,
    nspr_initialized: OnceLock<()>,
    nss_initialized: OnceLock<NssInitSingleton<N>>,
}

impl<N: NssLibrary, P: Platform> NssContext<N, P> {
    pub fn new(nss: N, platform: P) -> Self {
        Self {
            nss,
            platform,
            nspr_initialized: OnceLock::new(),
            nss_initialized: OnceLock::new(),
        }
    }

    pub(crate) fn nss(&self) -> &N {
        &self.nss
    }

    /// `EnsureNSPRInit`. Runs `PR_Init` once.
    pub fn ensure_nspr_init(&self) {
        self.nspr_initialized.get_or_init(|| self.nss.pr_init());
    }

    /// `EnsureNSSInit`. Sets up NSS once.
    ///
    /// # Panics
    ///
    /// Panics if NSS is too old, or if it cannot be started.
    pub fn ensure_nss_init(&self) {
        self.nss_init_singleton();
    }

    /// `CheckNSSVersion`.
    pub fn check_nss_version(&self, version: &str) -> bool {
        self.nss.version_check(version)
    }

    /// `GetNSSInitSingleton`.
    pub(crate) fn nss_init_singleton(&self) -> &NssInitSingleton<N> {
        self.nss_initialized
            .get_or_init(|| self.init_nss_singleton())
    }

    /// The constructor of `NSSInitSingleton`.
    ///
    /// # Panics
    ///
    /// Panics if NSS is older than 3.35, or if it cannot be started even without
    /// a database.
    fn init_nss_singleton(&self) -> NssInitSingleton<N> {
        self.ensure_nspr_init();
        assert!(
            self.nss.version_check("3.35"),
            "NSS_VersionCheck(\"3.35\") failed. NSS >= 3.35 is required."
        );
        let database_dir = get_initial_config_directory(&self.platform);
        let initialized = !database_dir.as_os_str().is_empty() && {
            let nss_config_dir = format!("sql:{}", database_dir.to_string_lossy());
            if self.platform.is_chromeos() {
                self.nss.init_read_only(c_str_part(&nss_config_dir))
            } else {
                self.nss.init_read_write(c_str_part(&nss_config_dir))
            }
        };
        if !initialized && !self.nss.no_db_init() {
            crash_on_nss_init_failure(&self.nss);
        }
        self.nss.set_password_func();
        if let Some(slot) = self.nss.internal_key_slot() {
            if self.nss.need_user_init(&slot) {
                self.nss.init_pin(&slot);
            }
        }
        // The C++ code ignores the module. NSS keeps it.
        let _ = load_nss_module(&self.nss, "Root Certs", "libnssckbi.so", None);
        self.nss.set_cert_signature_policy(AlgorithmOid::Md5);
        self.nss
            .set_cert_signature_policy(AlgorithmOid::Pkcs1Md5WithRsaEncryption);
        NssInitSingleton {
            slot_map: Mutex::new(BTreeMap::new()),
        }
    }
}
