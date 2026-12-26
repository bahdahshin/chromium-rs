// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/base` in slice 1: the
//! constants, errors, names, port ranges, session policies, loggable errors,
//! HTTP status, user lookups and the Linux directories of the host.
//!
//! ## Not ported
//!
//! - `remoting/base/logging.h`: `HOST_LOG` and `HOST_DLOG` are `LOG`, and the port has no `LOG`.
//!   `kRemotingHostLogProviderGuid` is only compiled for Windows.
//! - `remoting/base/logging.h`: `InitHostLogging` is declared there and defined
//!   in `remoting/base/logging_linux.cc`, which is not in this slice. It needs
//!   `logging::InitLogging`, which chromium-base does not have.
//! - `remoting/base/branding.cc`: the Windows constants and `GetPerUserDataDir`
//!   are only compiled for Windows. `GetConfigDirWithPrefix` is only compiled
//!   outside Linux.
//! - `remoting/base/username.cc`: `GetUsername` is also `NOTIMPLEMENTED` outside POSIX.
//! - `remoting/base/ipc_fifo_buffer.cc`: `IpcFifoBufferWriter::Write` and
//!   `IpcFifoBufferReader::GetBufferedBytes`. chromium-mojom's data pipe
//!   writes part of the data when it is full, and has no query for the number
//!   of bytes buffered, so the C++ rules cannot be kept.
//! - `remoting/base/rsa_key_pair.cc`: `GenerateCertificate`. The certificate
//!   builder takes a DER time codec from `net-cert-s2`, which is planned and
//!   is not a dependency of this crate.
//! - `remoting/base/rsa_key_pair.h`: the key library and the signature
//!   primitives are taken as the traits `KeyLibrary` and `SignPrimitives`.
//!   The workspace has no real implementation of them, only test fakes.
//! - `remoting/base/fifo_buffer_test_base.h` is not in this slice. The typed
//!   tests of `FifoBufferTest` that it defines are not ported.
//! - `remoting/base/session_options_constants.h`: the Mac, Windows and
//!   Linux-only names are ported where the Linux build compiles them. The
//!   Mac and Windows names are not ported.
//!
//! ## Tests not ported
//!
//! - `ipc_fifo_buffer_unittest.cc`: `IpcFifoBufferTest.WriterClosed` needs
//!   `IpcFifoBufferWriter::write`. `IpcFifoBufferTest.PeerClosed` needs
//!   `write` and `get_buffered_bytes`. The typed `FifoBufferTest` cases from
//!   `fifo_buffer_test_base.h` need one of the two as well, so they are not
//!   ported either.
//! - `rsa_key_pair_unittest.cc`: `RsaKeyPairTest.GenerateKey`,
//!   `FromString`, `GenerateCertificate` and `Sign`. They check RSA keys and
//!   signatures through a BoringSSL `KeyLibrary` and `SignPrimitives`. This
//!   port takes these as traits, and the workspace has only fakes of them, so
//!   a test would check the fake and not the key. `GenerateCertificate` also
//!   needs the missing certificate builder.
//!
//! ## Differences from the C++
//!
//! - Traits and functions that need the operating system (`getuid`, `getenv`,
//!   the user and group databases) use the private `sys` module. It reads
//!   `/proc/self/status`, `/etc/passwd` and `/etc/group`, and does not
//!   consult NSS sources other than these files. `getpwnam_r` and
//!   `getgrouplist` are not called. Environment values and user names that
//!   are not UTF-8 are replaced with U+FFFD, since the results are `String`s.
//! - `base::GetHomeDir` is in `sys`: `$HOME`, else `$TMPDIR`, else `/tmp`.
//! - `NameMapElement` tables are slices. `ValueToName` returns an empty string,
//!   not a null pointer, for a value that is not in the table. This is a
//!   `debug_assert` in debug builds.
//! - Enums that are values from outside (`HttpStatus::Code`) are numbers with
//!   named constants, so that unknown values are kept.
//! - `Loggable`'s location is `Location`, which holds the file and line of
//!   the `from_here!()` call. The file name is the path that `file!()` gives.
//! - `TaskQueue` replaces `SingleThreadTaskRunner`. It is not `Send`, so
//!   `AutoThreadTaskRunner::runs_tasks_in_current_sequence` is always true,
//!   and the non-nestable post is the same as the normal one.
//! - `LocalSessionPoliciesProvider` callbacks are `Box<dyn Fn>` in a
//!   `chromium_base::observers::CallbackList`.
//! - `DCHECK`s are `debug_assert!`s, and `CHECK`s are `assert!`s with a
//!   `# Panics` note. Logging is left out.
//! - The sequence checkers of the IPC FIFO buffers are left out: the port is
//!   single-threaded.
//! - An IPC FIFO reader whose handle was taken by `take_consumer_handle`
//!   reads as closed (`None`). In C++ this is a null handle, which is not
//!   defined behaviour in the port.
//! - The `Mojo` stand-in never fails to create a data pipe, so
//!   `create_ipc_fifo_buffer` always returns `Some`.
//! - `ProtobufHttpRequestConfig::request_message` is any `MessageLite`,
//!   which is a message from `chromium-proto`.
//! - Functions that take a `base::FilePath` return `PathBuf`.
//! - `OAuthTokenGetter::get_weak_ptr` takes the `Rc` that owns the getter, and is
//!   callable on the concrete type, not through a trait object.

pub mod authentication_method;
pub mod auto_thread_task_runner;
pub mod branding;
pub mod constants;
pub mod errors;
pub mod fifo_buffer;
pub mod file_path_util_linux;
pub mod http_status;
pub mod instance_identity_token_getter;
pub mod ipc_fifo_buffer;
pub mod is_google_email;
pub mod local_session_policies_provider;
pub mod loggable;
pub mod logging;
pub mod name_value_map;
pub mod oauth_token_getter;
pub mod oauth_token_info;
pub mod passwd_utils;
pub mod port_range;
pub mod protobuf_http_request_config;
pub mod rsa_key_pair;
pub mod session_options_constants;
pub mod session_policies;
mod sys;
pub mod username;
