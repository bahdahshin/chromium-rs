// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium:
//!
//! - `sandbox/linux/bpf_dsl/cons.h`: [`cons`].
//! - `sandbox/linux/bpf_dsl/linux_syscall_ranges.h`: [`linux_syscall_ranges`],
//!   for x86_64, x86 and 32-bit ARM. MIPS and AArch64 are not defined.
//! - `sandbox/linux/bpf_dsl/syscall_set.h` and `syscall_set.cc`:
//!   [`syscall_set`].
//! - `sandbox/linux/services/namespace_utils.h` and `.cc`:
//!   [`namespace_utils`].
//! - `sandbox/linux/services/thread_helpers.h` and `.cc`: [`thread_helpers`].
//! - `sandbox/linux/suid/common/sandbox.h`: [`suid_sandbox`].
//! - `sandbox/linux/suid/common/suid_unsafe_environment_variables.h`:
//!   [`suid_unsafe_environment_variables`].
//! - `sandbox/linux/suid/client/setuid_sandbox_client.h` and `.cc`:
//!   [`setuid_sandbox_client`].
//! - `sandbox/linux/suid/client/setuid_sandbox_host.h` and `.cc`:
//!   [`setuid_sandbox_host`].
//! - `sandbox/linux/syscall_broker/broker_channel.h` and `.cc`:
//!   [`broker_channel`].
//! - `sandbox/linux/system_headers/i386_linux_ucontext.h`:
//!   [`i386_linux_ucontext`].
//! - `sandbox/linux/system_headers/linux_landlock.h`: [`linux_landlock`].
//! - `sandbox/linux/system_headers/linux_prctl.h`: [`linux_prctl`].
//! - `sandbox/linux/system_headers/linux_time.h`: [`linux_time`].
//! - `sandbox/policy/sandbox_delegate.h`: [`sandbox_delegate`].
//! - `pdf/flatten_pdf_result.h` and `.cc`: [`flatten_pdf_result`].
//! - `pdf/pdf_accessibility_data_handler.h`: [`pdf_accessibility_data_handler`].
//! - `pdf/pdf_annotation_agent.h` and `.cc`: [`pdf_annotation_agent`].
//! - `pdf/pdf_rect.h` and `pdf/pdf_rect.cc`: [`pdf_rect`].
//! - `pdf/loader/document_loader.h`: [`document_loader`].
//! - `pdf/loader/url_loader_wrapper.h`: [`url_loader_wrapper`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `setuid_sandbox_client.cc` and `setuid_sandbox_host.cc` call `read`,
//!   `write`, `waitpid`, `pipe`, `socketpair`, `shutdown`, `fstat` and `close`
//!   on raw descriptors. Safe Rust cannot make such a call, so those calls are
//!   traits that the caller supplies: [`setuid_sandbox_client::ChrootIpc`],
//!   [`setuid_sandbox_host::ClosedPipes`], [`broker_channel::SocketPairs`] and
//!   [`setuid_sandbox_host::LaunchOptions`].
//! - The `base::Environment` class of the C++ code is the trait
//!   [`setuid_sandbox_client::Environment`].
//! - `base::Thread` is not in any crate. The trait
//!   [`thread_helpers::ThreadControl`] has the calls of the C++ code.
//! - `base::CommandLine` is not in any crate. The trait
//!   [`setuid_sandbox_host::CommandLine`] has `PrependWrapper`.
//! - `base::OnceCallback` of the loader interfaces is `Box<dyn FnOnce>`.
//! - `linux_syscall_ranges.h` has no MIPS or AArch64 definitions, because they
//!   come from kernel headers that are not in this port.
//! - `i386_linux_ucontext.h` has a `sigset_t` member in a union. The system
//!   `sigset_t` is not in the tree, so the port keeps only the `kernel_sigmask`
//!   view, which is two `u32`.
//! - `sandbox_delegate.h` has the Windows methods only under `BUILDFLAG(IS_WIN)`.
//!   They are not ported. The Linux interface is `get_sandbox_type`.
//! - `pdf_accessibility_data_handler.h` takes the accessibility structures
//!   (declared in headers that no crate has) as associated types.
//!   `OnHasSearchifyText` is under `BUILDFLAG(ENABLE_SCREEN_AI_SERVICE)`. The
//!   value of that build flag is not in the tree, so the method is part of the
//!   trait.
//! - `sandbox::Credentials` (`credentials.h` and `.cc`) is not in any crate.
//!   The trait [`namespace_utils::Credentials`] has its
//!   `CanCreateProcessInNewUserNS`. The real implementation is not ported. It
//!   forks a child into `CLONE_NEWUSER` and reads the real and saved ids, and
//!   safe std cannot fork into a new user namespace.
//! - The generated mojo bindings of `annotation.mojom` are not in
//!   `chromium-mojom`, so the pipes of `pdf_annotation_agent.h` are not bound.
//!   The types of `annotation.mojom` are written in
//!   [`pdf_annotation_agent`]. The host is the trait
//!   [`pdf_annotation_agent::AnnotationAgentHost`], and the calls that come in
//!   through the receiver are methods of
//!   [`pdf_annotation_agent::PdfAnnotationAgent`].
//!
//! ## Tests not ported
//!
//! - `cons_unittest.cc`: `ConsListTest.Basic` is ported as `cons::tests::basic`.
//! - `syscall_set_unittest.cc`: all six `SANDBOX_TEST`s are ported in
//!   `syscall_set::tests`.
//! - `pdf_rect_unittest.cc`: all tests are ported in `pdf_rect::tests`.
//! - `pdf_annotation_agent_unittest.cc`: all five `TEST_F`s are ported in
//!   `pdf_annotation_agent::tests`, with a mock container and a fake host in
//!   place of the mojo pipes. The host records the result of
//!   `DidFinishAttachment`. The `FakeAnnotationAgentHost` class of the C++ code
//!   is a mojo endpoint, so the port does not run it.
//! - `setuid_sandbox_client_unittest.cc`, `SandboxedClientAPI`: ported as
//!   `setuid_sandbox_client::tests::sandboxed_client_api`, with a fake
//!   environment in place of the process environment.
//! - `setuid_sandbox_host_unittest.cc`: `SetupLaunchEnvironment`,
//!   `GetSandboxBinaryPath` and `DescribeExitCode` are ported in
//!   `setuid_sandbox_host::tests`. `SetupLaunchEnvironment` uses a fake
//!   environment, so it does not change the process environment.
//! - `namespace_utils_unittest.cc`:
//!   - `KernelSupportsUnprivilegedNamespace` is ported as
//!     `namespace_utils::tests::kernel_supports_unprivileged_namespace_*`. The
//!     assertion is the same: when the fake `Credentials` says that a process
//!     can be created in a new user namespace, the kernel supports
//!     `CLONE_NEWUSER`. The real `CanCreateProcessInNewUserNS` is not ported,
//!     so that test uses the fake.
//!   - `WriteToIdMapFile` is only partly ported. The C++ test forks a child
//!     into a new user namespace, calls `DenySetgroups` when the kernel
//!     supports it, checks that the uid and the gid change inside the
//!     namespace, writes the maps of `/proc/self/uid_map` and
//!     `/proc/self/gid_map`, and checks that the ids are then the same. The
//!     port does not run that test: safe std cannot fork into `CLONE_NEWUSER`,
//!     and the real `Credentials` check is not ported. `namespace_utils::tests`
//!     checks the mapping line that `write_to_id_map_file` writes to a file.
//! - `thread_helpers_unittest.cc`: the six tests that read the real `/proc`
//!   (`IsSingleThreadedBasic`, `AssertSingleThreaded`,
//!   `IsSingleThreadedIterated`, `IsSingleThreadedStartAndStop`,
//!   `AssertSingleThreadedAfterThreadStopped` and `AssertSingleThreadedDies`)
//!   are in
//!   `tests/thread_helpers_proc.rs`. That test has `harness = false`, so the
//!   checks run on the main thread, each in a child process of the test binary.
//!   The other tests of `thread_helpers::tests` use a folder that imitates
//!   `/proc/` with the link count of `self/task/` that the kernel would report.
//!   `AssertSingleThreadedDies` (debug builds) runs against the real `/proc`
//!   in `tests/thread_helpers_proc.rs`, where a child process with a second
//!   thread must die with the message of the C++ code. Its fake counterpart is
//!   `thread_helpers::tests::assert_single_threaded_dies_for_multi_threaded_fake`.
//!
//! ## Differences from the C++
//!
//! - `setuid_sandbox_client` and `setuid_sandbox_host` do not log. The C++
//!   `LOG(ERROR)` and `PLOG(ERROR)` messages are not written. The `LOG(FATAL)`
//!   and `CHECK` messages are the panic messages.
//! - `setuid_sandbox_host::current_uid` reads the real user id from
//!   `/proc/self/status`, because safe std has no `getuid`.
//! - `setuid_sandbox_host::prepend_wrapper` checks the `S_IXOTH` bit where the
//!   C++ calls `access(X_OK)`. That bit lets every user execute the file, except
//!   on a file system that is mounted `noexec`, which `access` would refuse.
//! - `setuid_sandbox_client::ProcessEnvironment` changes the process environment
//!   with `std::env`, as `setenv` does in the C++ code. It refuses names that
//!   `setenv` refuses, instead of letting `std::env` panic.
//! - `thread_helpers` reaches `/proc` through `/proc/self/fd/<fd>/`, because
//!   `fstatat` with a descriptor is not in safe std. `nlink` of `self/task/` is
//!   read with `MetadataExt::nlink`.
//! - `namespace_utils` and `thread_helpers` panic where the C++ code uses
//!   `PCHECK`, `CHECK` and `LOG(FATAL)`. The port does not distinguish `RAW_CHECK`
//!   from `CHECK`, because a panic is the only failure that is possible here.
//! - `namespace_utils::write_to_id_map_file` and `deny_setgroups` open the file
//!   and write to it with `std::fs`, and retry a call that fails with
//!   `EINTR` (`HANDLE_EINTR`). A short write is not retried, and it is a
//!   failure, as in the C++ code. The C++ `close` is `RAW_CHECK`ed. The port
//!   closes the file in `Drop`, which cannot report an error.
//! - The `FlattenPdfResult` fields are private, so that the invariants (a
//!   non-empty document and a page count above zero) hold.
//! - The `PdfRect` fields are private, and the accessors are methods. The field
//!   order is the one of `FS_RECTF`, and the type is `#[repr(C)]`.
//! - `PdfAnnotationAgent` holds its container as a mutable borrow, and its host
//!   as a boxed trait object. The receiver is not bound by the port, so a
//!   disconnect is reported by calling `on_disconnect`.
//! - Byte data is kept as bytes: the environment values, the names of saved
//!   variables, the content type and content disposition of the loader, the
//!   file name of the content disposition and the serialized selector of the
//!   annotation agent.

pub mod broker_channel;
pub mod cons;
pub mod document_loader;
pub mod flatten_pdf_result;
pub mod i386_linux_ucontext;
pub mod linux_landlock;
pub mod linux_prctl;
pub mod linux_syscall_ranges;
pub mod linux_time;
pub mod namespace_utils;
pub mod pdf_accessibility_data_handler;
pub mod pdf_annotation_agent;
pub mod pdf_rect;
pub mod sandbox_delegate;
pub mod setuid_sandbox_client;
pub mod setuid_sandbox_host;
pub mod suid_sandbox;
pub mod suid_unsafe_environment_variables;
pub mod syscall_set;
pub mod thread_helpers;
pub mod url_loader_wrapper;
