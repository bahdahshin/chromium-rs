// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium:
//!
//! - `sandbox/linux/bpf_dsl/codegen.h` and `codegen.cc`: [`codegen`].
//! - `sandbox/linux/bpf_dsl/bpf_dsl_impl.h`: [`bpf_dsl_impl`].
//! - `sandbox/linux/bpf_dsl/dump_bpf.h` and `dump_bpf.cc`: [`dump_bpf`].
//! - `sandbox/linux/services/resource_limits.h` and `resource_limits.cc`:
//!   [`resource_limits`].
//! - `sandbox/linux/syscall_broker/broker_simple_message.h` and `.cc`:
//!   [`broker_simple_message`].
//! - `sandbox/linux/system_headers/capability.h`: [`capability`].
//! - `net/base/backoff_entry_serializer.h` and `.cc`:
//!   [`backoff_entry_serializer`].
//! - `net/base/ip_address_util.h` and `.cc`: [`ip_address_util`].
//! - `net/base/load_flags_to_string.h` and `.cc`: [`load_flags_to_string`].
//! - `net/base/network_delegate_impl.h` and `.cc`: [`network_delegate_impl`].
//! - `net/base/network_interfaces_posix.h` and `.cc`:
//!   [`network_interfaces_posix`].
//! - `net/base/scheduler/sequence_manager_configurator.h` and `.cc`:
//!   [`sequence_manager_configurator`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `sandbox/linux/bpf_dsl/policy_compiler.h` is not in any crate. The traits
//!   of [`bpf_dsl_impl`] take it as a type parameter `PC`.
//! - `sandbox/linux/bpf_dsl/bpf_dsl.cc`, which gives the class
//!   `ResultExprImpl` its default `HasUnsafeTraps`, `IsAllow` and `IsDeny`, is
//!   not in any crate. The defaults are the bodies of the trait methods in
//!   [`bpf_dsl_impl::ResultExprImpl`].
//! - `sandbox/linux/syscall_broker/broker_simple_message.cc` calls `sendmsg`,
//!   `recvmsg` and `socketpair` on raw descriptors, and it reads the control
//!   messages of the kernel. Safe Rust cannot make those calls, so they are the
//!   trait [`broker_simple_message::MessageSockets`], which the caller supplies.
//!   The reading of the control messages is in the port.
//! - `net/base/network_delegate_impl.h`: the `NetworkDelegate` trait of
//!   `net-base-s5` cannot be implemented by a blanket impl in this crate, so
//!   the defaults are the trait [`network_delegate_impl::NetworkDelegateImpl`],
//!   and [`network_delegate_impl::NetworkDelegateImplAdapter`] implements
//!   `NetworkDelegate` with them.
//! - `base::Thread::Options` is not in any crate. The trait
//!   [`sequence_manager_configurator::ThreadOptions`] has the calls that
//!   `ConfigureSequenceManager` makes on it.
//! - `net/base/network_interfaces_posix.cc` takes a `sockaddr` pointer. The
//!   port takes the fields that it reads as [`network_interfaces_posix::SockAddr`].
//!
//! ## Tests not ported
//!
//! - `codegen_unittest.cc`: ported in the `codegen` module. The
//!   `TEST(CodeGen, HashSanity)` test is `hash_sanity`, and each
//!   `TEST_F(ProgramTest, X)` is `program_x`.
//! - `resource_limits_unittest.cc`: `ResourceLimits.NoFork` is not ported. It
//!   forks a process and checks that `fork` fails with `EAGAIN`, and std has no
//!   fork, so only the system calls are in the trait [`resource_limits::Rlimit`].
//!   The other tests in this crate for `resource_limits` use a fake of the
//!   system calls. The C++ file has no others.
//! - `load_flags_to_string_unittest.cc`: ported in the `load_flags_to_string`
//!   module, with the same names in snake case.
//! - `broker_simple_message_unittest.cc`: all tests are ported in
//!   `broker_simple_message::tests`, with the same names in snake case. The
//!   tests use a fake of the socket system instead of real sockets: a socket
//!   pair is a pair of in-memory queues, a descriptor is a number, and `kcmp`
//!   compares the files that the numbers name. A hook of the fake plays the
//!   peer of a synchronous exchange, and the receiver of the fd tests runs
//!   after the send, not on the thread pool. The fixture `BrokerSimpleMessageFdTest`
//!   is not a class of its own, and `SkipIfKcmpNotSupported` is not needed,
//!   because the fake supports `kcmp`.
//! - `ip_address_util_unittest.cc`: `IpAddressUtil.ToInAddr` and
//!   `IpAddressUtil.ToIn6Addr` are `to_in_addr` and `to_in6_addr` in
//!   `ip_address_util::tests`.
//! - `backoff_entry_serializer_unittest.cc`: all eleven tests are ported in
//!   `backoff_entry_serializer::tests`. Where the C++ uses `Time::Now()` or
//!   `TimeTicks::Now()`, the port uses a fixed time of the same kind. The tests
//!   do not depend on the value.
//! - `network_delegate_impl`, `network_interfaces_posix` and
//!   `sequence_manager_configurator` have no C++ unit test file. The tests
//!   of these modules are the port's own.
//!
//! ## Differences from the C++
//!
//! - The functions of [`broker_simple_message`] do not set `errno`. A failure
//!   is the return value `-1`, or `false` or `None`.
//! - A received length that is larger than the message buffer is refused with
//!   `-1`.
//! - The offsets of a string or data entry are checked, so an entry whose
//!   length makes the offset overflow is refused.
//! - A data entry of zero length has no NUL byte at its end, so
//!   `read_string` refuses it.
//! - The descriptors of a second `SCM_RIGHTS` control message replace the
//!   first, and the first ones are closed when they are dropped.
//! - The `MSG_TRUNC`, `MSG_CTRUNC` and `MSG_NOSIGNAL` values are typed in the
//!   port. No header of the source tree defines them, so they were not compared
//!   with the system headers.
//! - The `DCHECK`s of the message code, which check the sizes of the control
//!   messages, are not in the port: the caller gives the descriptors as a list.
//! - In [`backoff_entry_serializer`], a `None` clock is the system clock.
//! - [`sequence_manager_configurator::configure_sequence_manager`] keeps the
//!   process flag in a static atomic, which is never reset, as in the C++.

pub mod backoff_entry_serializer;
pub mod bpf_dsl_impl;
pub mod broker_simple_message;
pub mod capability;
pub mod codegen;
pub mod dump_bpf;
pub mod ip_address_util;
pub mod load_flags_to_string;
pub mod network_delegate_impl;
pub mod network_interfaces_posix;
pub mod resource_limits;
pub mod sequence_manager_configurator;
