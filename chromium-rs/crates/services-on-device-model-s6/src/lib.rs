// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `services/on_device_model/on_device_model_mojom_impl`
//! and `services/device/media_transfer_protocol/mtp_device_manager`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/on_device_model/on_device_model_mojom_impl.h`,
//!   `services/on_device_model/on_device_model_mojom_impl.cc`:
//!   [`on_device_model_mojom_impl`].
//! - `services/device/media_transfer_protocol/mtp_device_manager.h`,
//!   `services/device/media_transfer_protocol/mtp_device_manager.cc`:
//!   [`mtp_device_manager`].
//!
//! ## Not ported
//!
//! - Trace events (`TRACE_EVENT`) are left out.
//! - The `DCHECK_IS_ON()` tracking of the one MTP manager instance
//!   (`g_mtp_device_manager`) is left out.
//! - The thread checkers (`DCHECK(thread_checker_.CalledOnValidThread())`) are
//!   left out: the objects are single-thread (`Rc`), so they cannot be used
//!   from another thread.
//! - `DUMP_WILL_BE_NOTREACHED()` writes a crash dump in C++. The port keeps the
//!   early return and writes no dump.
//! - `ReportBadMessage()` and `ResetWithReason()` with a reason are not
//!   expressible on the in-process pipes of `chromium_mojom`. See below.
//!
//! ## Tests not ported
//!
//! None. The slice has no unit test file for these two C++ files. The tests
//! in this crate are the port's own: they check the idle timeout of the model
//! and the validation of tool declarations.
//!
//! ## Differences from the C++
//!
//! - `mtp_device_manager.cc` is ChromeOS code (`#error` on other systems). The
//!   port is always compiled, and needs no system at all.
//! - `OnDeviceModelMojomImpl` is `Rc`-owned. C++ `WeakPtr`s are `Weak`s, and
//!   the receivers and sessions hold `Weak` back-references only, so there is
//!   no `Rc` cycle.
//! - `BindPostTaskToCurrentDefault()` posts to the [`chromium_base::task::TaskQueue`]
//!   of the object. `base::OneShotTimer` is a delayed task on that queue,
//!   cancelled when it is replaced or dropped.
//! - `ReceiverSet` contexts: in C++ `receivers_.current_context()` gives the
//!   adaptation and the post-processor flag of the receiver that called. Here
//!   each receiver is bound to a target that carries its own context.
//! - Feature parameters are read from the [`chromium_base::feature::FeatureList`]
//!   that the caller passes to `OnDeviceModelMojomImpl::new`, not from a global.
//!   The idle timeout is read at each restart, as in C++.
//! - Histograms are recorded in the [`chromium_base::metrics::Histograms`] that
//!   the caller passes. The C++ `UmaHistogramMediumTimes` records milliseconds,
//!   as here.
//! - Closing a receiver (`ResetWithReason` in C++) drops the pipe. The reason
//!   (`kIdleShutdown`) and the message ("Disconnected due to idle timeout.")
//!   are not delivered. A bad message (`ReportBadMessage`) closes the receiver
//!   in the same way, and the message text is not delivered.
//! - A `PendingRemote` is always bound in the port. The C++ "is_valid" check
//!   of `MtpManagerClient` is therefore not needed.
//! - `AssociatedRemote<MtpManagerClient>` is a plain `Remote`. The ordering
//!   that an associated interface gives relative to the `MtpManager` pipe is
//!   not modelled.
//! - `StartSession()` with null params uses the default `SessionParams`. A
//!   `ContextClient` that is null in C++ is a client with no remote here, which
//!   does nothing when called.
//! - `ClassifyTextSafety()` and `DetectLanguage()` are `NOTREACHED()` in C++,
//!   which ends the process. The port panics.
//! - `on_delete_` is a `OnceCallback`. The port runs it at most once and does
//!   nothing on a second call.
//! - The callback of a bad message is `BindPostTaskToCurrentDefault`: it runs
//!   later, as in C++.
//! - The tool declaration validator is `ToolDeclarationValidator` of
//!   `services_on_device_model_s4`. `GetSizeInTokens()` validates with a new
//!   one, as in C++.
//! - MTP: `GetStorageInfo()` replies with a value, not a nullable pointer. For
//!   an unknown storage the reply is `MtpStorageInfo::default()`, with an empty
//!   `storage_name`. The mojom reply has no error flag, so a caller can detect
//!   the case only through the empty name. `GetStorageInfoFromDevice()` sets
//!   its error flag as in C++.
//! - MTP: `ReadFileChunk()` replies with a mojom `string`, which must be UTF-8.
//!   Bytes that are not UTF-8 are reported as an error with an empty string.
//!   The C++ passes the bytes on as a `std::string`.
//! - MTP: `CopyFileFromLocal()` narrows the `int64` file descriptor to the
//!   `int` of the daemon client, as the C++ does.
//! - MTP: the success and error callbacks of `OnCreateDirectory`,
//!   `OnRenameObject`, `OnCopyFileFromLocal` and `OnDeleteObject` are one
//!   function each, with an `error` argument.
//! - MTP: the D-Bus service name comes from the `MtpdNames` that the caller
//!   passes, not from `mtpd::kMtpdServiceName`, which is not in the source tree.
//! - MTP: the destructor removes the owner-change listener with the same
//!   callback object that was added. The C++ creates a new callback in its
//!   destructor.
//! - MTP: where C++ has a `DCHECK` that the daemon client or the bus exists, the
//!   port returns without doing anything.
//! - MTP: an `OnCloseStorage()` reply with an empty queue returns. The C++ reads
//!   the front of an empty queue.
//! - MTP: an `OnOpenStorage()` reply for a handle that is already open, and an
//!   `OnCloseStorage()` reply for a handle that is not open, panic: as the C++
//!   `NOTREACHED()`.

pub mod mtp_device_manager;

pub mod on_device_model_mojom_impl;
