// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of the `chromeos/ash` slice 16: the boca request, the
//! channel info, the user context, the MultiDevice setup and Secure Channel
//! client interfaces, the Nearby TCP port, the D-Bus helpers and constants, and
//! the PKCS #11 definitions.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/boca/boca_request.{h,cc}`. The helper
//!   `chromeos/ash/components/boca/util.{h,cc}` is ported in [`boca_util`].
//! - `chromeos/ash/components/channel/channel_info.{h,cc}`
//! - `chromeos/ash/components/login/auth/public/user_context.{h,cc}`
//! - `chromeos/ash/services/multidevice_setup/public/cpp/multidevice_setup_client.{h,cc}`
//! - `chromeos/ash/services/nearby/public/cpp/tcp_server_socket_port.{h,cc}`
//! - `chromeos/ash/services/secure_channel/public/cpp/client/client_channel.{h,cc}`
//! - `chromeos/ash/services/secure_channel/public/cpp/client/connection_manager.{h,cc}`
//! - `chromeos/dbus/common/blocking_method_caller.{h,cc}`
//! - `chromeos/dbus/common/pipe_reader.{h,cc}`
//! - `chromeos/dbus/constants/dbus_paths.{h,cc}`, `dbus_switches.{h,cc}`
//! - `chromeos/constants/pkcs11_definitions.h`
//!
//! The C++ `base::RandGenerator`, `base::PathService`, the Chrome OS
//! `SysInfo` lsb-release reading and `version_info::Channel` are ported in
//! [`rand_generator`], [`path_service`], [`sys_info`] and
//! [`version_info_channel`], because `chromium-base` does not have them.
//!
//! ## Not ported
//!
//! - Logging (`LOG`, `DCHECK`, `VLOG`). A failed C++ check is an `assert!` or a
//!   `debug_assert!` here, and log lines are not written.
//! - `net::FileStream`. [`pipe_reader::FileStream`] is a trait that the caller
//!   implements, and it is what the C++ class gets from the net stack.
//! - `google_apis::RequestSender`. [`boca_request::BocaRequest`] uses the
//!   request base of `google-apis-common-s1`, and the sender is the caller's.
//! - The `GOOGLE_CHROME_BRANDING` build flag is a constant, set to `false`.
//!   The Chrome OS release track is read only in branded builds, as in C++.
//!
//! ## Tests not ported
//!
//! - `chromeos/ash/components/boca/boca_request_unittest.cc`, six `TEST_F`
//!   tests (`RequestDataAreCorrect`, `EmptyRequest`, `SuccessfullRequest`,
//!   `FailedRequest`, `ParseError`, `EmptyResponse`). They run the class
//!   `google_apis::RequestSender`, whose implementation file
//!   `google_apis/common/request_sender.cc` is in no slice, and they use
//!   `network::TestURLLoaderFactory`, which is also in no slice.
//!
//! ## Differences from the C++
//!
//! - The crate runs on one thread. The C++ `BlockingMethodCaller` posts the call
//!   to the D-Bus task runner and waits for it. Here the call is made on the proxy
//!   directly, and the result is the same.
//! - `ObserverList`, `TaskRunner` and the other shared objects are `Rc`, `Weak`
//!   and `TaskQueue` from `chromium-base`, not reference-counted pointers that
//!   cross threads.
//! - Payloads of messages and files are `&[u8]` or `Vec<u8>`, not `std::string`
//!   with an implicit encoding.
//! - The random port and the random number helper use the standard library
//!   random state. They are not cryptographic.
//! - `feature_states_map_to_string` writes the enum values with their Rust
//!   `Debug` names. The C++ writes them with the stream operator of the mojom
//!   enums, and that output is not compared here.
//! - The lsb-release file is read on each call of [`sys_info`], and the channel
//!   is cached per thread in [`channel_info`].

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod blocking_method_caller;
pub mod boca_request;
pub mod boca_util;
pub mod channel_info;
pub mod client_channel;
pub mod connection_manager;
pub mod dbus_paths;
pub mod dbus_switches;
pub mod multidevice_setup_client;
pub mod path_service;
pub mod pipe_reader;
pub mod pkcs11_definitions;
pub mod rand_generator;
pub mod sys_info;
pub mod tcp_server_socket_port;
pub mod user_context;
pub mod version_info_channel;
