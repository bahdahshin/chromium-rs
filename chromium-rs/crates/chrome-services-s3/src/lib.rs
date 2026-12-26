// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `chrome/services/sharing/nearby/platform`,
//! `chrome/services/speech`, `chrome/installer/launcher_support` and
//! `chrome/utility/image_writer`:
//!
//! - `chrome/services/sharing/nearby/platform/ble_v2_gatt_server.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/bluetooth_server_socket.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/log_message.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/output_file.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/recursive_mutex.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/submittable_executor.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/wifi_direct_socket.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/wifi_lan_socket.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/wifi_lan_server_socket.{h,cc}`
//! - `chrome/services/speech/speech_timestamp_estimator.{h,cc}`
//! - `chrome/installer/launcher_support/chrome_launcher_support.{h,cc}`
//! - `chrome/utility/image_writer/error_message_strings.{h,cc}`
//!
//! ## State
//!
//! This crate has not been accepted, because nine C++ tests that use the
//! sockets from several threads are not ported, because its types work on one
//! thread only.
//!
//! ## Not ported
//!
//! - `chrome/services/sharing/nearby/platform/ble_v2_gatt_server.h`: the
//!   `GetWeakPtr` method. A `WeakPtr` needs the object to be owned by an `Rc`.
//!   Its only caller is the Mojo observer, which this port calls directly, so
//!   the method is not ported in this pass.
//! - `chrome/installer/launcher_support/chrome_launcher_support.{h,cc}`: the
//!   `.cc` file includes `windows.h` without a preprocessor condition, and reads
//!   the Windows registry. Its preprocessor conditions do not exclude Linux or
//!   ChromeOS, so its rows are `missing`, not `other-system`.
//! - `chrome/utility/image_writer/error_message_strings.cc`:
//!   `kUnmountVolumes` is compiled only for macOS.
//! - `FinishAcceptAttempt` in `wifi_lan_server_socket.cc`: it signals the
//!   waitable event of a pending `Accept()`. This port has no pending accept,
//!   because `Accept()` returns before any other call can run.
//!
//! ## Tests not ported
//!
//! - `bluetooth_server_socket_unittest.cc`: `TestCloseInterruptsBlockingAccept`.
//!   It calls `Close()` from another thread while `Accept()` blocks. The
//!   objects of this port hold `chromium_base` types that are single-thread
//!   (`Rc`), so another thread cannot call `Close()` on the same socket.
//! - `wifi_lan_server_socket_unittest.cc`: `Accept_Success_ConcurrentCalls`,
//!   `Accept_Failure_ConcurrentCalls`, `Close_WhileWaitingForAccept`,
//!   `Close_CalledFromMultipleThreads`, `Destroy_WhileWaitingForAccept`,
//!   `Disconnect_WhileWaitingForAccept_TcpServerSocket` and
//!   `Disconnect_WhileWaitingForAccept_FirewallHole`. They call `Accept()` from
//!   several threads, and wait for callbacks that come later. The same
//!   single-thread reason applies.
//! - `wifi_lan_socket_unittest.cc`: `Close_CalledFromMultipleThreads`. The test
//!   `close_called_repeatedly` calls `close()` four times on one thread.
//!
//! The other tests are ported with the same inputs and expected values:
//! `ble_v2_gatt_server_unittest.cc` (all 14 tests), `wifi_direct_socket_unittest.cc`
//! (all 7 tests), `recursive_mutex_unittest.cc` (6 tests),
//! `speech_timestamp_estimator_unittest.cc` (21 tests),
//! `bluetooth_server_socket_unittest.cc` (5 of 6 tests, with the test names in
//! snake case), `wifi_lan_socket_unittest.cc` (`Close`, `Destroy`, and
//! `Disconnect` with the disconnect called directly), and
//! `wifi_lan_server_socket_unittest.cc` (`GetAddressAndPort`, `Accept_Success`,
//! `Accept_Failure`, `Accept_AfterClose`, and single-thread versions of
//! `Close`, `Destroy` and the disconnect of the TCP server socket).
//!
//! ## Differences from the C++
//!
//! - Calls to mojo remotes are traits. Their `SharedRemote` sequences and
//!   task runners are not ported, and calls run on the calling thread.
//! - `Accept()` of `WifiLanServerSocket` makes its TCP call and returns the
//!   result in the same call, instead of waiting for a callback.
//! - `base::TaskRunner` is the `TaskRunner` trait of `submittable_executor`.
//!   The posted task holds an `Arc` to the shared state, not `Unretained(this)`.
//! - `BleV2GattServer` gets its metrics through a `Histograms` handle that the
//!   caller passes in. Its `CreateCharacteristic` and the other calls are
//!   `&mut self` or `&self`, not callbacks. `RegisterGattServices` runs its
//!   callback before it returns, since the registration is synchronous. With
//!   no GATT services it panics, and the callback is not run.
//! - The disconnect handler of a GATT service is `on_gatt_service_disconnected`,
//!   which the caller calls. A closed Mojo pipe is not seen by the port.
//! - The `api::ble_v2::GattCharacteristic` of Nearby is defined in this crate.
//!   The Bluetooth UUID of a Nearby UUID is made from its 16 bytes, big-endian.
//!   The C++ uses `std::string(nearby::Uuid)`, whose format is in
//!   `third_party/nearby`, which is not in the source tree, so that format is
//!   not compared.
//! - `WifiDirectSocket` and its streams take a `StreamSocket` trait with the
//!   two synchronous calls `read` and `write`. They return the byte count, or a
//!   negative net error, and take no callback. A negative result, including
//!   `ERR_IO_PENDING`, is a failure. A write that writes no bytes also fails.
//! - The `Exception` of `chrome-services-s1` has no `kFailed`, so
//!   `wifi_direct_socket` returns `SocketException`, with `Success` and `Failed`.
//!   For that reason the streams do not implement the `InputStream` and
//!   `OutputStream` traits of `chrome-services-s1`.
//! - The `WifiDirectSocket` holds its platform handle as an `OwnedFd`. Its
//!   task runner is not ported: every call runs on the calling thread, and
//!   `Close` closes the socket there. A negative `size` in `read` reads zero
//!   bytes.
//! - `LOG`, `VLOG` and `NOTIMPLEMENTED` are not ported. `LogMessage` keeps its
//!   text, and nothing is written to the log. A message of severity `kFatal`
//!   does not abort the program when it is dropped, as the C++ message with
//!   `LOGGING_FATAL` does.
//! - The minimum log severity is per thread (`thread_local`), not a process
//!   global.
//! - `OutputFile::set_last_modified_time` takes no time: the C++ method
//!   ignores its argument and calls `NOTIMPLEMENTED()`.
//! - `printf`-style formatting of `LogMessage::Print` is done by the caller.
//! - `GetIPAddress()` returns the raw bytes of the address (`Vec<u8>`), as the
//!   C++ `std::string` does. It is not text.
//! - `Exception` has only `Success` and `Io`, from `chrome-services-s1`. The
//!   `kFailed` that `wifi_direct_socket.cc` uses is `SocketException::Failed`
//!   in this crate, as described above.

pub mod sharing;
pub mod speech;
pub mod utility;
