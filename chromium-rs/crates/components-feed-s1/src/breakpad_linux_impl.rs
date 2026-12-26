// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/app/breakpad_linux_impl.{h,cc}`: the internal
//! Breakpad types that the Linux crash handler shares.
//!
//! The header is for the Breakpad implementation of CastOS. The C++ builds the
//! AddressSanitizer variant when `ADDRESS_SANITIZER` is defined. That variant
//! is the cargo feature `address_sanitizer` here.
//!
//! `HandleCrashDump` is defined in `breakpad_linux.cc`, which is in no crate,
//! so it is the trait [`CrashDumpHandler`].

use components_crash_s1::crash_key_internal::TransitionalCrashKeyStorage;

/// `kMaxAsanReportSize`.
#[cfg(feature = "address_sanitizer")]
pub const K_MAX_ASAN_REPORT_SIZE: usize = 1 << 16;

/// `kMaxMinidumpFileSize`: the preferred limit on minidump sizes, because the
/// crash server throws away any larger than 1.2 MB (1.2 * 1024 * 1024). A value
/// of -1 means no limit.
pub const K_MAX_MINIDUMP_FILE_SIZE: i64 = 1_258_291;

/// `kCrashIovSize`: the size of the iovec that transfers crash data from a
/// child back to the browser.
#[cfg(not(feature = "address_sanitizer"))]
pub const K_CRASH_IOV_SIZE: usize = 6;

/// `kCrashIovSize`, with the AddressSanitizer log that is passed to the crash
/// handler.
#[cfg(feature = "address_sanitizer")]
pub const K_CRASH_IOV_SIZE: usize = 7;

/// `breakpad::BreakpadInfo`: describes a crash report.
///
/// The minidump is either in the file descriptor `fd`, or in the file named by
/// `filename`.
/// Here they start empty: see the "Differences from the C++" in `lib.rs`.
pub struct BreakpadInfo<'a> {
    /// File descriptor to the Breakpad dump data.
    pub fd: i32,
    /// Path to the Breakpad dump data.
    pub filename: Option<&'a [u8]>,
    /// Path to the ASan log file.
    #[cfg(feature = "address_sanitizer")]
    pub log_filename: Option<&'a [u8]>,
    /// ASan report.
    #[cfg(feature = "address_sanitizer")]
    pub asan_report_str: Option<&'a [u8]>,
    /// Process type, e.g. "renderer".
    pub process_type: &'a [u8],
    /// Linux distro string.
    pub distro: &'a [u8],
    /// Whether to upload or save crash dump.
    pub upload: bool,
    /// Uptime of the crashing process.
    pub process_start_time: u64,
    /// Amount of memory requested if OOM.
    pub oom_size: usize,
    /// PID where applicable.
    pub pid: u64,
    /// The crash keys, which the C++ holds as a raw pointer.
    pub crash_keys: Option<&'a mut dyn TransitionalCrashKeyStorage>,
}

impl Default for BreakpadInfo<'_> {
    /// `BreakpadInfo::BreakpadInfo()`.
    fn default() -> Self {
        Self {
            fd: 0,
            filename: None,
            #[cfg(feature = "address_sanitizer")]
            log_filename: None,
            #[cfg(feature = "address_sanitizer")]
            asan_report_str: None,
            process_type: &[],
            distro: &[],
            upload: false,
            process_start_time: 0,
            oom_size: 0,
            pid: 0,
            crash_keys: None,
        }
    }
}

/// `HandleCrashDump(const BreakpadInfo&)`: writes and uploads a crash dump. The
/// implementation is in `breakpad_linux.cc`.
pub trait CrashDumpHandler {
    /// `HandleCrashDump`.
    fn handle_crash_dump(&self, info: &BreakpadInfo<'_>);
}
