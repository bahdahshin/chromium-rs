// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `net/socket`, and of the GPU and shared-dictionary files
//! that the slice lists with them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Covered C++ files
//!
//! - `net/socket/bandwidth_throttle.{h,cc}`: [`bandwidth_throttle`].
//! - `net/socket/socks_client_socket.{h,cc}`: [`socks_client_socket`].
//! - `net/socket/websocket_stream_socket.{h,cc}`:
//!   [`websocket_stream_socket`].
//! - `net/socket/read_multiple_emulator.{h,cc}`:
//!   [`read_multiple_emulator`].
//! - `net/ntlm/ntlm_buffer_writer.{h,cc}`: [`ntlm_buffer_writer`].
//! - `net/shared_dictionary/shared_dictionary_header_checker_source_stream.{h,cc}`:
//!   [`shared_dictionary_header_checker_source_stream`].
//! - `gpu/ipc/service/context_url.{h,cc}`: [`context_url`].
//! - `gpu/ipc/common/command_buffer_mojom_traits.{h,cc}`:
//!   [`command_buffer_mojom_traits`].
//! - `gpu/ipc/common/vulkan_ycbcr_info_mojom_traits.h`:
//!   [`vulkan_ycbcr_info_mojom_traits`].
//!
//! Each module has its unit tests in a `*_tests.rs` file, except
//! `read_multiple_emulator`, which has no C++ unit test, and
//! `command_buffer_mojom_traits` and `vulkan_ycbcr_info_mojom_traits`, which
//! hold their tests in the module itself.
//!
//! ## Not ported
//!
//! - `net/socket/server_socket.{h,cc}`. The `ServerSocket` trait is in
//!   `net-socket-s2`, in its `server_socket` module, with the two functions
//!   that are not pure virtual. Porting it again here would give two traits.
//! - `gpu/ipc/common/exported_shared_image_mojom_traits.h`. The traits read
//!   private fields of `ExportedSharedImage` and `SharedImageExportResult` in
//!   `gpu-command-buffer-client-s1`, and that crate has no getters for them. The
//!   port needs those getters, which are outside this crate.
//! - `BandwidthThrottle::CheckValidSequence`. The throttle is `Rc`-based and not
//!   `Send`, so it cannot move between sequences, and a sequence check has no
//!   meaning here.
//!
//! ## Tests not ported
//!
//! - `SOCKSClientSocketTest.NoIPv6RealResolver` in
//!   `socks_client_socket_unittest.cc`. It uses `HostResolverConstructors`, and
//!   the tree has no implementation of it. `NoIPv6` is ported with a fake
//!   resolver.
//! - `BandwidthThrottleDeathTest.NullCallbackCHECKs` in
//!   `bandwidth_throttle_unittest.cc`. A `Box<dyn FnOnce()>` cannot be null, so
//!   there is no null callback to pass. The other five death tests are ported as
//!   `#[should_panic]` tests.
//!
//! The C++ `WebSocketStreamSocketTest` runs four timing and result cases, as
//! `TEST_P`. Each of its two tests runs all four cases in a loop.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce(...)>` with no lifetime. A callback that
//!   outlives the object it refers to holds a `Weak` to that object, and does
//!   nothing when the object is gone. This is the C++ `WeakPtr` and
//!   `Unretained` behavior. Callbacks are run by posted tasks, not
//!   synchronously, as the C++ does.
//! - Shared state is `Rc<RefCell<...>>`. No `RefCell` borrow is held while a
//!   user callback runs.
//! - UMA histograms are recorded through a `Histograms` handle that the caller
//!   passes in, not through the global `UmaHistogram*` functions.
//! - The SOCKS and WebSocket sockets take the `NetLogWithSource` as a constructor
//!   argument. The C++ copies it from the wrapped socket, but the Rust
//!   `net_log()` borrow cannot be kept past the `RefCell` that holds that socket.
//! - `WebSocketStreamSocket::get_dns_aliases` returns the aliases last set
//!   through it, not a live view of the wrapped socket.
//! - `WebSocketStreamSocket::set_before_connect_callback` does nothing. The
//!   C++ header does not override it either.
//! - `ContextUrl::hash` uses a std hasher, not `base::Hash`. The value is only
//!   compared with other hashes in the same process.
//! - `ReadMultipleEmulator` shares its socket as
//!   `Rc<RefCell<dyn DatagramClientSocket>>`. If the socket is gone when a read
//!   completes, the callback gets `ERR_ABORTED`. The C++ would use a dangling
//!   pointer.
//! - The C++ `CHECK`s become `debug_assert!`s, or an error code where the C++
//!   result is still defined. For example, a SOCKS handshake that the C++ would
//!   CHECK on returns `ERR_UNEXPECTED`, and a shared-dictionary read that the C++
//!   would CHECK reports `ERR_UNEXPECTED`.
//! - The NTLM writer converts UTF-8 and UTF-16 with the standard library, which
//!   replaces invalid sequences with U+FFFD. The C++ `base::UTF8ToUTF16` does the
//!   same. The assertions of `NtlmBufferWriterTest.EmptyWrite` that compare the
//!   data pointer with null are not ported, because a Rust slice is never null.
//!   The rest of that test is ported.
//! - The mojom enums are Rust enums, so the decoder rejects unknown values before
//!   the traits run. The C++ `Read` returns false for them.

pub mod bandwidth_throttle;
pub mod command_buffer_mojom_traits;
pub mod context_url;
pub mod ntlm_buffer_writer;
pub mod read_multiple_emulator;
pub mod shared_dictionary_header_checker_source_stream;
pub mod socks_client_socket;
pub mod vulkan_ycbcr_info_mojom_traits;
pub mod websocket_stream_socket;
