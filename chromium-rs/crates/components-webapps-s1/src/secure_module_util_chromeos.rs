// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/login/secure_module_util_chromeos.{h,cc}`.
//!
//! The C++ reads the file system on a thread pool and caches the result in a
//! process-wide global. Here the result is cached in an atomic, and the reading
//! runs on a background thread, which calls back with the result.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

/// `login::SecureModuleUsed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SecureModuleUsed {
    Unqueried = 0,
    Cr50 = 1,
    Tpm = 2,
}

impl SecureModuleUsed {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Cr50,
            2 => Self::Tpm,
            _ => Self::Unqueried,
        }
    }
}

/// `kCr50UsedIndicatorFile1`.
const CR50_USED_INDICATOR_FILE_1: &str = "/opt/google/cr50/firmware/cr50.bin.prod";
/// `kCr50UsedIndicatorFile2`.
const CR50_USED_INDICATOR_FILE_2: &str = "/etc/init/cr50-update.conf";

/// `g_secure_module_used`: one per process.
static SECURE_MODULE_USED: AtomicU8 = AtomicU8::new(SecureModuleUsed::Unqueried as u8);

/// `GetSecureModuleInfoFromFilesAndCacheIt`: the CR50 files decide the module.
/// Caches and returns the result.
fn get_secure_module_info_from_files_and_cache_it() -> SecureModuleUsed {
    let used = if Path::new(CR50_USED_INDICATOR_FILE_1).exists()
        || Path::new(CR50_USED_INDICATOR_FILE_2).exists()
    {
        SecureModuleUsed::Cr50
    } else {
        SecureModuleUsed::Tpm
    };
    SECURE_MODULE_USED.store(used as u8, Ordering::SeqCst);
    used
}

/// `login::GetSecureModuleUsed`. Calls `callback` at once with the cached
/// result, or else from a background thread after the files are read.
pub fn get_secure_module_used(callback: Box<dyn FnOnce(SecureModuleUsed) + Send>) {
    let cached = SecureModuleUsed::from_u8(SECURE_MODULE_USED.load(Ordering::SeqCst));
    if cached != SecureModuleUsed::Unqueried {
        callback(cached);
        return;
    }
    std::thread::spawn(move || {
        callback(get_secure_module_info_from_files_and_cache_it());
    });
}
