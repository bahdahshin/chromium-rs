// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports the caBLE v2 handshake and tunnel code from Chromium's
//! `device/fido/cable`.
//!
//! C++ files covered:
//!
//! - `device/fido/cable/v2_handshake.{h,cc}`: modules [`handshake`],
//!   [`tunnel_server`], [`eid`], [`qr`], [`sync_id`], [`padding`] and
//!   [`request_type`]. The `Crypter`, the handshakes, and the pairing
//!   signatures are in [`handshake`].
//! - `device/fido/cable/v2_registration.{h,cc}`: module [`registration`],
//!   without the FCM subscription.
//! - `device/fido/cable/websocket_adapter.{h,cc}`: module
//!   [`websocket_adapter`], as a state machine with no Mojo.
//! - `device/fido/cable/v2_constants.h`, and the parts of
//!   `device/fido/public/fido_constants.h` and `features.cc` the files use:
//!   module [`constants`].
//!
//! The caller supplies the things outside this slice as traits in [`traits`]:
//! hashes and ciphers, P-256, the Noise state, and CBOR. This crate does not
//! implement any of them.
//!
//! ## Not ported
//!
//! - `v2_registration.cc`, `FCMHandler`, `Register` and the FCM app IDs and
//!   sender ID: Android-only. They need the GCM driver and Instance ID, which
//!   are not in this slice.
//! - `websocket_adapter.cc`, the Mojo parts: the handshake and WebSocket
//!   clients, the socket and data-pipe handles, the `SimpleWatcher`, and
//!   `Write`'s send. These are replaced by the sans-IO state machine. Only the
//!   size and closed checks of `Write` are kept, as `may_write`.
//! - `GetTunnelIsolationInfo`: depends on `net::IsolationInfo` and a feature
//!   flag that is not in this slice.
//! - `WebSocketAdapter::Reparent`: the caller routes the events, so it is not
//!   needed.
//! - `Crypter::UseNewConstruction` and `Crypter::GetNewConstructionFlagForTesting`:
//!   declared in `v2_handshake.h`, but not defined in the `.cc`, and nothing
//!   calls them.
//! - `FIDO_LOG` and `UmaHistogram` calls: logging and metrics are not ported.
//! - `Noise`, the `noise.{h,cc}` class: not in this slice. It is the
//!   [`traits::NoiseState`] trait.
//! - `Pairing::Parse` (`pairing.h`): not in this slice.
//!
//! ## Tests not ported
//!
//! Every test that needs a real hash, cipher or P-256 operation is not ported.
//! Such a test would need an implementation of that primitive, and the crate
//! has none. The tests that need no such primitive are ported.
//!
//! - `TunnelServerURLs`: only the assigned-domain part is ported, in
//!   `tunnel_server::tests`. The hashed domain 266 needs SHA-256.
//! - `EIDEncrypt`: needs AES and HMAC.
//! - `QRs`, `KnownQRs`: need random keys, P-256 key derivation and point
//!   decompression. The invalid-point cases need P-256 to reject a point.
//! - `HandshakeSignatures`: needs P-256 and HMAC.
//! - `ParseInvalidLinkingInformation`: needs `Pairing::Parse`, which is not in
//!   this slice.
//! - `MessageEncrytion`: needs AES-256-GCM.
//! - `NKHandshake`, `KNHandshake`: need P-256, Noise and AES-GCM.
//!
//! Ported in full: `EIDToFromComponents` (with a fixed nonce in place of random
//! bytes), `RequestTypeToString`, `ShouldOfferLinking`, `PaddedCBOR`,
//! `OldPaddedCBOR` (with [`test_support::TestCbor`]) and `Digits` (with fixed
//! bytes in place of random ones).
//!
//! The handshake, `Crypter` and pairing-signature code in [`handshake`] is
//! tested with recording fakes for the primitives. The tests check the layout
//! of each message, the order of the Noise and ECDH calls, the HKDF inputs, and
//! the nonces and padding of the `Crypter`. They do not check output bytes
//! against the C++ test vectors, since those need real primitives. The
//! `NKHandshake`, `KNHandshake`, `MessageEncrytion` and `HandshakeSignatures`
//! tests themselves are still not ported.
//!
//! The registration and adapter modules have no C++ tests. Their tests were
//! written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Failures that the C++ reports with a CHECK or a dereference of an empty
//!   `optional` return `None` here. These include a missing key in
//!   `BuildInitialMessage`, a `DecodeDomain` value that is assigned but
//!   unknown, and an EID with an unknown domain in `ToComponents`. The C++
//!   aborts on these, so no output is lost. No DCHECK is reproduced.
//! - Byte-order-sensitive values stay in native byte order, as the C++ has
//!   them: the domain in an EID, the padding length, the HKDF info, and the
//!   first eight bytes of a hashed domain. Chromium builds only for
//!   little-endian targets, so this is little-endian in practice.
//! - `GetNewTunnelURL`, `GetConnectURL` and `GetContactURL` return `String`,
//!   not `GURL`. The validity DCHECK is not reproduced.
//! - Byte strings are slices, and fixed-size values are arrays. A P-256 point
//!   is 65 bytes uncompressed. `base::span` sizes are checked in the types.
//! - `HandshakeInitiator` and `respond_to_handshake` take the crypto and Noise
//!   state as type parameters, so no global state is needed.
//! - `Crypter::encrypt` and `decrypt` take the [`traits::Crypto`] value as an
//!   argument. Both return `bool`, as in the C++.
//! - The `Event` of `v2_registration` has no `unique_ptr` and no
//!   `Serialize` optional, since nothing in it can fail.
//! - Frame delivery is paused by the caller while a frame is pending. The C++
//!   `client_receiver_.Pause()` has no equivalent here.
//! - `WebSocketAdapter` is a state machine. Each callback returns the
//!   [`websocket_adapter::AdapterEvent`]s that the C++ would have run. The
//!   C++ `on_tunnel_ready` callback, which runs once, is now a
//!   [`websocket_adapter::AdapterEvent::TunnelReady`] event.
//! - `RequestType` is an enum of two kinds, in place of `std::variant`.
//! - Time comes from [`chromium_base::time::Clock`], and features from
//!   [`chromium_base::feature::FeatureList`], as explicit arguments.

#![deny(clippy::indexing_slicing)]

pub mod constants;
pub mod eid;
pub mod handshake;
pub mod padding;
pub mod qr;
pub mod registration;
pub mod request_type;
pub mod sync_id;
pub mod traits;
pub mod tunnel_server;
pub mod websocket_adapter;

mod util;

#[cfg(test)]
mod test_support;
