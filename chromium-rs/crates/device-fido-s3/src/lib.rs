// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `device/fido/enclave`, `device/fido/hid`,
//! `device/fido/pin` and `device/bluetooth/dbus/bluetooth_metrics_helper`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/hid/fido_hid_packet.h`, `device/fido/hid/fido_hid_packet.cc`:
//!   [`fido_hid_packet`].
//! - `device/fido/hid/fido_hid_message.h`, `device/fido/hid/fido_hid_message.cc`:
//!   [`fido_hid_message`].
//! - `device/fido/pin.h`, `device/fido/pin.cc`: [`pin`]. The C++ header
//!   `device/fido/pin_internal.h` is ported in [`pin_internal`].
//! - `device/fido/enclave/enclave_websocket_client.h`,
//!   `device/fido/enclave/enclave_websocket_client.cc`:
//!   [`enclave_websocket_client`].
//! - `device/bluetooth/dbus/bluetooth_metrics_helper.h`,
//!   `device/bluetooth/dbus/bluetooth_metrics_helper.cc`:
//!   [`bluetooth_metrics_helper`]. It uses `dbus::DBusResult` and
//!   `dbus::GetResult()` from `dbus/dbus_result.h`, which are in [`dbus_result`].
//!
//! ## Not ported
//!
//! - The BoringSSL part of `device/fido/pin_internal.cc`, which implements
//!   `pin::Protocol` and `pin::ProtocolVersion()`. It is the trait
//!   [`pin_internal::Protocol`], which the caller implements, and the caller
//!   gives it through [`pin::PinEnvironment`].
//! - The Mojo bindings of the enclave client. Its receivers, remotes and
//!   watcher are the trait [`enclave_websocket_client::EnclaveWebSocketTransport`].
//! - The traffic annotation of the enclave client, which is metadata only.
//! - `FIDO_LOG` and the `base::UmaHistogram*` calls, except that the histogram
//!   samples are recorded into a `Histograms` that the caller passes in.
//! - The C++ `DCHECK`s are `debug_assert!`s, and the C++ `CHECK`s are `assert!`s
//!   with a `# Panics` note.
//! - The `ProtocolVersion` of the C++ is a global function. Here the requests
//!   take a [`pin::PinEnvironment`], and the SHA-256 comes from it too.
//!
//! ## Tests not ported
//!
//! - `device/fido/pin_unittest.cc`: `PINProtocolTest.EncapsulateDecapsulate`,
//!   `PINProtocolTest.EncryptDecrypt` and `PINProtocolTest.AuthenticateVerify`,
//!   for both protocol versions. They run the class `pin::Protocol`, whose
//!   implementation is `device/fido/pin_internal.cc`. That file is in no slice,
//!   so only the interface is in this crate.
//! - `device/fido/hid/fido_hid_message_unittest.cc`: all tests are ported.
//!   `TooLarge` is `EXPECT_DEATH_IF_SUPPORTED` in C++, and is ported as two
//!   `#[should_panic]` tests.
//! - `device/fido/enclave/enclave_websocket_client_unittest.cc`: both tests are
//!   ported with a fake transport, in place of `network::TestNetworkContext`.
//!
//! ## Differences from the C++
//!
//! - `FidoHidPacket` is an enum with the two packet types, not a base class.
//! - The protocol implementations and the SHA-256 are in a [`pin::PinEnvironment`],
//!   and the keys of the PIN code are generic over the key type `K` of
//!   `crypto_s2::keypair`. Functions that parse or marshal points take the
//!   `KeyLibrary`.
//! - A PIN is a `&[u8]`, since the C++ `std::string` may hold any bytes. An RP ID
//!   is a `String`, because a CBOR text string is built from it.
//! - `pin::ValidatePIN` for UTF-16 takes `&[u16]`. A string that is not valid
//!   UTF-16 is `InvalidCharacters`, as the C++ `UTF16ToUTF8` fails.
//! - The data pipe `WriteAllData()` of the enclave client does not wait. A pipe
//!   that is full closes the connection, as the C++ does on any write failure.
//! - `dbus::GetResult()` takes the error name of the response, or `None` for a
//!   null response. The `DBUS_ERROR_*` names are the libdbus values, typed from
//!   libdbus's `dbus-protocol.h`, which is not in the source tree, so they were
//!   not compared with it. `AES_BLOCK_SIZE` and `SHA256_DIGEST_LENGTH` are the
//!   BoringSSL values, also not compared with the tree.
//! - The enclave client reads `--enclave-send-cookies` once, when it is made.
//!   C++ reads it when it connects.

pub mod bluetooth_metrics_helper;
pub mod dbus_result;
pub mod enclave_websocket_client;
pub mod fido_hid_message;
pub mod fido_hid_packet;
pub mod pin;
pub mod pin_internal;
