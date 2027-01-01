// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's sandbox/linux/system_headers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `sandbox/linux/system_headers/arm_linux_syscalls.h`: the module
//!   [`arm_linux_syscalls`] holds every `__NR_*` and `__ARM_NR_*` system call
//!   number of the header as a `u32` constant, named `NR_*` and `ARM_NR_*`, and
//!   the table [`arm_linux_syscalls::ALL`] with the C++ names.
//!
//! ## Not ported
//!
//! - The `#if !defined(...)` guards. The constants are always defined, and
//!   `__NR_SYSCALL_BASE` is always 0, as the header sets it for ARM EABI.
//! - The `#error` for a build on another architecture. The module is compiled
//!   on every target.
//! - The header guard and the copyright comment.
//!
//! ## Tests not ported
//!
//! The C++ header has no unit tests.
//!
//! ## Differences from the C++
//!
//! - The names are in Rust style: `__NR_read` is `NR_READ`, and
//!   `__ARM_NR_set_tls` is `ARM_NR_SET_TLS`. The table `ALL` keeps the C++
//!   names as strings.
//! - A C++ macro that was defined before this header is included is not
//!   replaced by the header's value. Here the value in the table is always the
//!   header's value.
//! - `__NR_SYSCALL_BASE` and `__ARM_NR_BASE` are the constants
//!   `NR_SYSCALL_BASE` and `ARM_NR_BASE`. They are bases, not system call
//!   numbers, so the table `ALL` does not list them.

pub mod arm_linux_syscalls;
