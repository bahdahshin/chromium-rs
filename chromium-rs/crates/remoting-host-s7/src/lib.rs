// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `remoting/host` (slice 7).
//!
//! ## State
//!
//! This crate has not been accepted, because 17 C++ tests of the file transfer
//! are not ported, and five D-Bus headers were not compared with the C++.
//!
//! ## Not ported
//!
//! - `remoting/host/input_monitor/local_hotkey_input_monitor.h`:
//!   `LocalHotkeyInputMonitor::Create` is defined in
//!   `local_hotkey_input_monitor_linux.cc`, which makes a
//!   `LocalHotkeyInputMonitorX11` from `local_hotkey_input_monitor_x11.{h,cc}`.
//!   No crate has those files, so the function is missing. The trait is ported.
//!
//! ## Tests not ported
//!
//! Seventeen of the 24 `TEST_F` cases of
//! `remoting/host/file_transfer/ipc_file_operations_unittest.cc` are not
//! ported. Each of them runs a complete file transfer, or waits for the
//! disconnect of the Mojo channel to a desktop session agent. Their fixture
//! `IpcFileOperationsTest` connects `IpcFileOperations` through a fake
//! `DesktopSessionAgent` and `SessionFileOperationsHandler` to
//! `LocalFileOperations`, and sets the file chooser to `FakeFileChooser`.
//! `LocalFileOperations`, `FakeFileChooser` and `directory_helpers.cc` are in
//! no slice, and the agent is not ported. The cases not ported are:
//! `WritesThreeChunks`, `DroppingCancelsRemoteWriter`,
//! `CancelsWhileOperationPending`, `ReadsThreeChunks`, `ReaderHandlesEof`,
//! `ReaderHandlesZeroSize`, `ConcurrentReadOperationsSupported`,
//! `ConcurrentWriteOperationsSupported`,
//! `ConcurrentReadAndWriteOperationsSupported`,
//! `ReaderPropagatesErrorFromFileChooser`,
//! `ErrorReturnedByMojoReceiverForFileRead`,
//! `ErrorReturnedByMojoReceiverForFileWrite`,
//! `ReaderNotifiedOfIpcChannelDisconnect`,
//! `WriterNotifiedOfIpcChannelDisconnect`,
//! `ErrorWhenReadChunkCalledAfterReceiverDisconnect`,
//! `ErrorWhenWriteChunkCalledAfterReceiverDisconnect` and
//! `ErrorWhenCloseCalledAfterReceiverDisconnect`.
//!
//! The other seven cases are ported in `ipc_file_operations.rs`, with a fake
//! request handler in place of the desktop session: `ErrorWhenReadChunkCalledBeforeOpen`,
//! `ErrorWhenWriteChunkCalledBeforeOpen`, `ErrorWhenCloseCalledBeforeOpen`,
//! `ErrorReturnedByFileReadRequestHandler`, `ErrorReturnedByFileWriteRequestHandler`,
//! `ErrorWhenUsingExistingFileOperationsAfterFactoryDestroyed` and
//! `ErrorWhenUsingNewFileOperationsAfterFactoryDestroyed`.
//!
//! The 28 tests of `remoting/host/linux/created_session_tracker_unittest.cc`
//! are ported in `linux/created_session_tracker.rs`.
//!
//! ## Differences from the C++
//!
//! - `FileOperations::Reader` and `Writer` are traits, from `remoting-host-s2`.
//!   Callbacks are `Box<dyn FnOnce(..)>`, and the file transfer result is the
//!   `remoting_base_s2` `Result` type.
//! - `IpcFileOperations::RequestHandler` and the callback aliases are at module
//!   level in `ipc_file_operations.rs`, since Rust has no nested traits.
//! - `WeakPtr` is `std::rc::Weak`. A reader or writer keeps its state in an
//!   `Rc`, and its callbacks hold a `Weak` of it, so that they do nothing once
//!   the reader or writer is dropped. The reader's file name is set once, by its
//!   open result, and is empty before that.
//! - `IpcFileOperationsFactory` holds its request handler weakly, and owns a
//!   token. Each file operation keeps a weak link to the token, so that the
//!   factory's destruction invalidates them, as the C++ `WeakPtrFactory` does.
//! - The `SEQUENCE_CHECKER`s are not ported. The Mojo pipes of `chromium-mojom`
//!   run on the `TaskQueue` that is passed in.
//! - `SessionFileOperationsHandler::new` takes the `TaskQueue` that the pipes
//!   run on. The C++ constructor does not, and uses the current sequence.
//! - If `create_reader` or `create_writer` returns `None`, the handler answers
//!   with `FileTransfer_Error_Type_UNEXPECTED_ERROR`. The C++ `CreateReader`
//!   never returns null.
//! - A `WriteChunk` or `Close` on an `IpcWriter` whose Mojo remote is gone fails
//!   with the unexpected error. In C++ the state is `kReady` only when the remote
//!   is bound, so this case does not arise there.
//! - `file_transfer_mojom.rs` converts between `FileTransfer_Error` and the Mojo
//!   `FileTransferError`. These are the typemaps of the C++ Mojo struct, which
//!   are in no crate. The unknown fields of the protocol error are not kept.
//! - `FdStringWriter::write` takes the `FileDescriptorWatcher` as a parameter,
//!   since there is no global watcher. The write uses `std::fs::File`, which owns
//!   the descriptor. A write error is reported with the message of `io::Error`,
//!   not with `safe_strerror`. `FdStringWriter::is_writing` is added.
//! - `PipewireMouseCursorMonitor` takes the `TaskQueue` that runs the initial
//!   report, in place of the current sequence. The capturer is the trait
//!   `PipewireMouseCursorCapturer`, since `remoting-host-s8` is not ported.
//! - `PipewireMouseCursorMonitor` takes its callback out while the callback
//!   runs. A cursor change that the callback itself causes is therefore not
//!   reported to it. The C++ callback would run again.
//! - An unknown protocol error type becomes `kUnknown`, the default of the Mojo
//!   enum, in `file_transfer_mojom.rs`. The C++ typemap calls `NOTREACHED` for
//!   it.
//! - The generated D-Bus headers are modules of constants, one file each, as in
//!   `remoting-host-s5`. A C++ struct becomes a Rust struct with associated
//!   constants. A name that differs only in its underscores is in CamelCase:
//!   `CreateRemoteDisplay_PreGnome50` is `CreateRemoteDisplayPreGnome50`. The
//!   C++ `gvariant::Type` is a `&str`.
//! - `CreatedSessionTracker` has no sequence checker. Its methods take
//!   `&self`, and the caller must not run two instances on the same state
//!   file at once, as the C++ also requires.
//! - If the state file disappears between the read and the delete in `save`,
//!   the Rust returns success. The C++ `base::DeleteFile` returns false when
//!   the file is missing, and `Save` then reports an error.
//! - `CreatedSessionTracker` writes its state file atomically with a temporary
//!   file in the same directory, created with mode 0600 and flushed before the
//!   rename. It does not flush the directory, and does not reproduce
//!   `base::ImportantFileWriter` in full.
//! - The warning that C++ logs for a malformed state file is not written,
//!   because this port has no logging.
//! - The C++ `DCHECK`s on the sequence and the blocking-call annotations are
//!   left out.
//! - `CurtainModeWayland` and `DesktopResolution` have no C++ unit tests. The
//!   tests in these files were written from the C++ source.

pub mod desktop_geometry;
pub mod file_transfer_mojom;
pub mod input_monitor_local_hotkey;
pub mod ipc_file_operations;
pub mod linux;
pub mod session_file_operations_handler;
