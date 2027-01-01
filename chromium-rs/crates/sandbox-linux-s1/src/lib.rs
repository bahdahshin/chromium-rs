// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `sandbox/linux/system_headers`, and of
//! two files of `remoting/host/chromeos`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `sandbox/linux/system_headers/linux_seccomp.h`: [`linux_seccomp`].
//! - `sandbox/linux/bpf_dsl/seccomp_macros.h`: [`seccomp_macros`].
//! - `sandbox/linux/system_headers/arm64_linux_syscalls.h`:
//!   [`arm64_linux_syscalls`].
//! - `remoting/host/chromeos/chromeos_enterprise_params.h` and `.cc`:
//!   [`chromeos_enterprise_params`].
//!
//! ## Not ported
//!
//! - `seccomp_macros.h` reads a `ucontext_t` and a `user_regs_struct`. These
//!   are C types that `std` does not have, so the registers are a slice of
//!   `u64` values, and [`seccomp_macros::RegisterSlots`] gives the index of
//!   each register. The macros that read a register are its methods.
//! - `seccomp_macros.h`, 32-bit MIPS: the arguments 5 to 8 are read from the
//!   stack with a raw pointer in C++. The port reads them through the trait
//!   [`seccomp_macros::StackMemory`], which the caller implements.
//! - `arm64_linux_syscalls.h` includes `<asm-generic/unistd.h>`. Only the
//!   numbers that the C++ header defines are here. The other numbers of that
//!   header come from the system and are not in this crate.
//! - `linux_seccomp.h` does not include `<linux/seccomp.h>` or `<linux/audit.h>`,
//!   which are in comments there. Its constants are the values of the fallback
//!   `#define`s in the C++ file.
//! - `seccomp_macros.h` takes the `REG_*` indices of `gregs` from glibc's
//!   `sys/ucontext.h`. The x86 and x86_64 indices were compared with that header
//!   on this machine. The MIPS and AArch64 indices were not compared.
//!
//! ## Tests not ported
//!
//! None of the four files has a unit test in the source tree. The tests here
//! are new. They check the values against the C++ text, and against the output
//! of a C compiler for the `SECCOMP_IOCTL_*` numbers, the sizes of the
//! structures, and the audit architectures of this machine.
//!
//! ## Differences from the C++
//!
//! - `chromeos_enterprise_params`: `ConvertStringToChromeOsEnterpriseRequestOrigin`
//!   and `ConvertStringToChromeOsEnterpriseAudioPlayback` reach `NOTREACHED()`
//!   for a text that is not a known value. The port returns `None` there, and
//!   `FromDict` then keeps the default. No panic follows from data that is read
//!   from outside.
//! - `chromeos_enterprise_params`: `base::DictValue` is a [`chromium_base::value::Dict`].
//!   The time values use `device_bluetooth_s10::values_util`, which stores them
//!   as strings of microseconds, as the C++ `base/json/values_util` does.
//! - `seccomp_macros`: the C++ chooses the architecture with the preprocessor.
//!   Here all architectures are modules, and [`seccomp_macros::UCONTEXT`] and
//!   [`seccomp_macros::USER_REGS`] are those of the target. The condition of
//!   the 32-bit ARM branch (`__thumb__` or `__ARM_EABI__`) is the architecture
//!   `arm`.
//! - `seccomp_macros`: the ARM signal context is not a register array in C++.
//!   Its field positions are those of the kernel's `struct sigcontext` for ARM.
//!   That header is not in this tree, so these positions were not compared.
//! - `seccomp_macros`: for the signal context of MIPS and AArch64, where the
//!   instruction pointer is a field and not an entry of the register array,
//!   [`seccomp_macros::RegisterSlots::ip`] gives `None` and the caller reads the
//!   field. The ARM context is a flat array here, so its `ip` is an index.
//! - `linux_seccomp`: the `SECCOMP_IOCTL_*` numbers are `u32` values computed
//!   with the `_IOC` encoding. The C++ `ioctl` request type is not fixed.
//! - `arm64_linux_syscalls`: the numbers are `i32`, the type of the `nr` field of
//!   `arch_seccomp_data`.

pub mod arm64_linux_syscalls;
pub mod chromeos_enterprise_params;
pub mod linux_seccomp;
pub mod seccomp_macros;
