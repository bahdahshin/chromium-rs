// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium:
//!
//! - `sandbox/linux/bpf_dsl/trap_registry.h`: [`trap_registry`].
//! - `sandbox/linux/bpf_dsl/verifier.h` and `verifier.cc`: [`verifier`].
//! - `sandbox/linux/system_headers/linux_filter.h`: [`linux_filter`].
//! - `sandbox/linux/system_headers/linux_signal.h`: [`linux_signal`].
//! - `sandbox/linux/system_headers/linux_futex.h`: [`linux_futex`].
//! - `sandbox/linux/seccomp-bpf/syscall.h` and `syscall.cc`: [`syscall`].
//! - `sandbox/linux/services/init_process_reaper.h` and `.cc`:
//!   [`init_process_reaper`].
//! - `sandbox/linux/services/proc_util.h` and `.cc`: [`proc_util`].
//! - `gpu/ipc/common/constants_mojom_traits.h` and `.cc`:
//!   [`constants_mojom_traits`].
//! - `gpu/ipc/common/gpu_disk_cache_type_mojom_traits.h` and `.cc`:
//!   [`gpu_disk_cache_type_mojom_traits`].
//! - `gpu/webgpu/callback.h`: [`webgpu_callback`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `syscall.cc` makes the system call with inline assembly, and on MIPS it
//!   has a second assembly routine, `SandboxSyscallRaw`. Safe Rust has no
//!   assembly, so the entry point is the trait [`syscall::SyscallBackend`],
//!   which the caller implements. The port does everything around the entry
//!   point: the padding of the arguments, the invalid system call number, the
//!   MIPS return convention, and `PutValueInUcontext`.
//! - `syscall.h` declares `Syscall::Call` as eight overloads. They are one
//!   function here, which takes up to eight arguments as a slice of `isize`.
//! - `init_process_reaper.cc` forks the process and calls `waitid`, and sets
//!   signal handlers. These are the trait [`init_process_reaper::ReaperOs`],
//!   which the caller implements.
//! - `linux_signal.h` defines the C type `siginfo_t` through its typedef
//!   `LinuxSigInfo`. The port has the three fields that the sandbox reads, in
//!   [`linux_signal::LinuxSigInfo`], and not the rest of `siginfo_t`.
//! - `linux_signal.h` has `static_assert`s against `<signal.h>`. The port has
//!   the values, and the values for x86_64 were compared with the system header
//!   on the build machine. The MIPS values were not compared.
//! - `gpu/ipc/common/gpu_disk_cache_type.mojom` is not generated in
//!   `chromium-mojom`. The mojom types of that file are written in the module
//!   [`gpu_disk_cache_type_mojom_traits::mojom`], in the form that the generator
//!   gives them.
//!
//! ## Tests not ported
//!
//! - `syscall_unittest.cc`, `Syscall.WellKnownEntryPoint`: it reads the machine
//!   code of the assembly entry point, which is in the backend and not in this
//!   crate.
//! - `syscall_unittest.cc`, `Syscall.ComplexSyscallSixArgs`: it makes `mmap`,
//!   `read` and `munmap` calls that the kernel performs. The port has no kernel
//!   access, so the test needs a backend that performs real system calls. Such a
//!   backend is not in this crate.
//! - `syscall_unittest.cc`, `Syscall.TrivialFailingSyscall`: the port has no
//!   `errno`. The check that `Syscall::Call` keeps `errno` unchanged cannot be
//!   expressed here. The test checks the returned `-EBADF` value.
//!
//! The other tests of `syscall_unittest.cc` are ported against a fake kernel,
//! [`syscall`]'s test module, with the same inputs and expected values. The
//! fake answers the system calls of the tests. `Syscall.SyntheticSixArgs` runs
//! through a fake trap that records the six arguments, and not through the
//! seccomp filter of the sandbox.
//!
//! `proc_util_unittest.cc` has three tests: `ProcUtil.CountOpenFds`,
//! `ProcUtil.HasOpenDirectory` and `ProcUtil.HasOpenDirectoryWithFD`. They are
//! ported with the same steps and expected values, against the real `/proc`.
//!
//! `init_process_reaper.cc` has no unit test in the source tree. The tests in
//! [`init_process_reaper`] are new, and run on a fake operating system.
//!
//! ## Differences from the C++
//!
//! - `proc_util`: the directory of the file descriptors is read through
//!   `/proc/self/fd/<proc_fd>/self/fd`, because safe std has no `openat`. The
//!   directory descriptor that `read_dir` opens while it lists the table is
//!   skipped by its link target, and not by its number. Another descriptor that
//!   links to the same directory is skipped too.
//! - `proc_util`: where the C++ PCHECKs or CHECKs a system call, the port
//!   panics at the same point, and says so in `# Panics`.
//! - `proc_util`: `ProcUtil::OpenProc` returns a `std::fs::File` and not a
//!   `base::ScopedFD`.
//! - `init_process_reaper`: the C++ parent calls `_exit` and never returns. The
//!   port returns [`init_process_reaper::ReaperOutcome::Init`] with the status,
//!   and the caller exits with it.
//! - `init_process_reaper`: the `post_fork_parent_callback` is a boxed `FnOnce`.
//!   It is dropped in the child without running, as the C++ `OnceClosure` is.
//! - `verifier`: `EvaluateBPF` returns `Result<u32, &str>`. The C++ error string
//!   is the `Err`, and the C++ value 0 on error is not returned.
//! - `verifier`: a shift by 32 gives 0, since every bit moves out of the 32-bit
//!   accumulator. The port chooses this value. A shift by more than 32 is an
//!   error, as in the C++ code.
//! - `verifier`: the data that a load reads is the C layout of
//!   `arch_seccomp_data`, in native byte order.
//! - `syscall`: the C++ overloads that take the pointer types accept any
//!   integer or pointer. Here the caller converts these to `isize`.
//! - `webgpu_callback`: the C++ user data is a pointer to a heap object. The
//!   port gives a [`webgpu_callback::Userdata`] token, and a
//!   [`webgpu_callback::WgpuCallbacks`] registry owns the callbacks. A once
//!   callback is removed before it runs, and is then dropped. Its C function
//!   pointer is not in the port, and the crate that calls the C API supplies it.
//! - `constants_mojom_traits`: `CommandBufferNamespace` is the same Rust type on
//!   both sides, so its conversions are the identity. The C++ case for
//!   `NUM_COMMAND_BUFFER_NAMESPACES` has no value in the Rust type, and it is not
//!   here.
//! - `gpu_disk_cache_type_mojom_traits`: a union or struct member that is not
//!   set in the native value is returned as `None` by the accessors, where the
//!   C++ `std::get` throws.

pub mod constants_mojom_traits;
pub mod gpu_disk_cache_type_mojom_traits;
pub mod init_process_reaper;
pub mod linux_filter;
pub mod linux_futex;
pub mod linux_signal;
pub mod proc_util;
pub mod syscall;
pub mod trap_registry;
pub mod verifier;
pub mod webgpu_callback;
