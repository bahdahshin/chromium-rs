// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's sandbox/linux/system_headers and
//! chromeos/services/network_config/public/cpp.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `sandbox/linux/system_headers/x86_64_linux_syscalls.h`: the module
//!   [`x86_64_linux_syscalls`] holds every `__NR_*` system call number of the
//!   header as a `u32` constant, named `NR_*`, and the table
//!   [`x86_64_linux_syscalls::ALL`] with the C++ names.
//! - `chromeos/services/network_config/public/cpp/cros_network_config_util.h`
//!   and `.cc`: the module [`cros_network_config_util`] with the Mojo key
//!   names, `ManagedDictionary`, the conversions of ONC dictionaries into
//!   Mojo APN and managed values, the network type and state helpers, and the
//!   Wi-Fi configuration to MojoJS conversion.
//!
//! ## Not ported
//!
//! - The `#if !defined(...)` guards of the syscall header. The constants are
//!   always defined.
//! - The `#error` for a build on another architecture. The module is compiled
//!   on every target.
//! - The header guards and the copyright comments.
//! - The `CHECK(apn->access_point_name)` in `GetManagedApnProperties`. The
//!   field is not an option in Rust and the required string is always set, so
//!   the check cannot fail.
//! - The `operator<<` of `base::Value` in the log messages. The Rust logs
//!   print the value as JSON.
//!
//! ## Tests not ported
//!
//! - The syscall header has no unit tests.
//! - `WifiConfigConversion` in `cros_network_config_util_unittest.cc`: ported
//!   as `wifi_config_conversion` in [`cros_network_config_util`].
//!
//! ## Differences from the C++
//!
//! - The syscall names are in Rust style: `__NR_read` is `NR_READ`. The table
//!   `ALL` keeps the C++ names as strings.
//! - The `GetString` of the anonymous namespace (which does not log) is
//!   `find_string`. The public `GetString` is [`cros_network_config_util::get_string`].
//! - `base::DictValue` is a `chromium_base::value::Dict`, and `base::Value`
//!   with type none is `Value::Null`.
//! - `NOTREACHED()` and `CHECK` that end the process are panics, and each
//!   function that can reach one says so in its `# Panics` section.
//! - `GetWirelessSignalStrength` returns 0 when the type state does not hold
//!   the state of the network's type. The C++ reads the other member of the
//!   union.
//! - `GetManagedApnList` and the other Mojo builders return `None` where the
//!   C++ returns `nullptr`.

pub mod cros_network_config_util;
pub mod x86_64_linux_syscalls;
