// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports two slices of Chromium C++: `device/fido/cable/fido_tunnel_device`
//! and `chromeos/ash/components/timezone/timezone_request`.
//!
//! C++ files covered:
//!
//! - `device/fido/cable/fido_tunnel_device.h` and `.cc`: module
//!   [`fido_tunnel_device`]. It holds `FidoTunnelDevice`, its
//!   `EstablishedConnection`, and the UMA events of the tunnel.
//! - `chromeos/ash/components/timezone/timezone_request.h` and `.cc`: module
//!   [`timezone_request`]. It holds `TimeZoneRequest`, its response data and
//!   the retry logic.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `GetTunnelIsolationInfo`, the `NetworkContext::CreateWebSocket` arguments
//!   (isolation info, traffic annotation, handshake client pipe, network
//!   restriction ID), and the Mojo data pipes: the caller makes the
//!   connection, through [`fido_tunnel_device::TunnelConnector`] and
//!   [`fido_tunnel_device::TunnelWebSocket`].
//! - `WebSocketAdapter::Reparent`: the caller routes the socket's events to the
//!   device, and after the connection is established, to the
//!   `EstablishedConnection`.
//! - `FIDO_LOG`, `DVLOG` and `LOG` calls: logging is not ported.
//! - The traffic annotation of the timezone request, and the
//!   `network::SimpleURLLoader` itself: the loader is the caller's, through
//!   [`timezone_request::UrlLoaderFactory`].
//! - The timers (`EstablishedConnection::timer_` and the retry timer of the
//!   timezone request) run on the `TaskQueue` that the caller passes in.
//! - `supports_json_` and `PairedInfo::handshake_message`: no function in the
//!   `.cc` reads or writes them, so they are not stored.
//!
//! Ported from `chromeos/ash/components/timezone/timezone_unittest.cc`:
//! `TimeZoneTest.ResponseOK` is `response_ok`, `TimeZoneTest.ResponseOKWithRetries`
//! is `response_ok_with_retries`, and `TimeZoneTest.InvalidResponse` is
//! `invalid_response`, all in the tests of `timezone_request`. They call
//! `TimeZoneRequest` directly, with a fake loader and the mock clock of
//! `TaskQueue`, and not through `TimeZoneProvider`.
//!
//! ## Tests not ported
//!
//! Not ported, with the reason:
//!
//! - `TimeZoneResolverTest.CheckIntervals` (the same file): it runs
//!   `TimeZoneResolver`, and its implementation `timezone_resolver.cc` is in no
//!   crate.
//! - All 16 `CableV2DiscoveryTest` tests of
//!   `device/fido/cable/v2_discovery_unittest.cc`: `TestDiscoveryFails`,
//!   `TestDiscoveryStartedWithUnpoweredAdapter`, `TestDiscoveryFindsNewDevice`,
//!   `TestContactingPairedDeviceSetsTransientIsolationInfo`,
//!   `TestContactingPairedDeviceWithoutFrameNetworkContextFeature`,
//!   `TestDiscoveryDoesNotUseBluetoothIfUnauthorized`,
//!   `TestDiscoveryAssumesBluetoothAuthorizedIfUnsigned`,
//!   `TestDiscoveryFindsIncorrectDevice`, `TestResumeDiscoveryAfterPoweredOn`,
//!   `TestDiscoveryFindsNewDeviceFloss`,
//!   `TestDiscoveryDestroyedInQRAdvertEventCallback`,
//!   `TestDiscoveryDestroyedInTunnelAdvertEventCallback`,
//!   `TestTunnelDeviceDestroyedInPhoneConnectedEventCallback`,
//!   `TestTunnelDeviceDestroyedInReadyEventCallback`,
//!   `TestTunnelDeviceDestroyedInInvalidatedPairingCallback` and
//!   `TestTunnelDeviceDestroyedInPairingCallback`. They run `CableV2Discovery`,
//!   whose implementation `device/fido/cable/v2_discovery.cc` is in no crate,
//!   and they reach `FidoTunnelDevice` through it.
//! - The `AuthenticatorCableV2Test` and `AuthenticatorCableV2AuthenticatorTest`
//!   tests of `content/browser/webauth/authenticator_impl_cable_unittest.cc`:
//!   they run `AuthenticatorImpl`, whose implementation
//!   `content/browser/webauth/authenticator_impl.cc` is in no crate.
//!
//! The C++ files of `fido_tunnel_device` have no test of their own. Its tests
//! here cover the padded CBOR decoding of the post-handshake message, the
//! socket options, the routing of a closed tunnel in state `Ready`, and that a
//! request callback can use the device while the connection runs it. The
//! routing test and the callback test build the device and the connection
//! directly, with a `Crypto` and a `NoiseState` that panic when called: a
//! closed tunnel decrypts nothing.
//!
//! Not tested here: the handshake (the initial message and the response), the
//! post-handshake message, and the data path of the
//! established connection, which decrypts incoming messages. These need a
//! `Crypto` with real AES-GCM and P-256 operations and a real `NoiseState`, and
//! this crate has neither.
//!
//! ## Differences from the C++
//!
//! - `FidoTunnelDevice` is created in an `Rc<RefCell<_>>`, since
//!   `FidoDevice::get_weak_ptr` returns a `Weak`. The constructors
//!   [`fido_tunnel_device::FidoTunnelDevice::new_qr`] and
//!   [`fido_tunnel_device::FidoTunnelDevice::new_paired`] return that `Rc`. The
//!   crypto is `&'static`, since the handshake keeps it. The constructors also
//!   take the `TaskQueue`, the connector and the random source, which the C++
//!   reads from globals.
//! - The C++ `base::OnceClosure` and `RepeatingCallback` are `Box` and `Rc`
//!   closures. The C++ checks of `weak_this` after each callback are not
//!   needed: a callback cannot free the device while it is borrowed. The
//!   pairing-invalid, event and pairing callbacks that `on_tunnel_ready` and
//!   the handshake run are called while the device is borrowed, so they must
//!   not call back into it. The callbacks of requests run after the device
//!   borrow is released, so they may use it.
//! - `TimeZoneRequest::new` takes the `TaskQueue` and the API key. The C++ reads
//!   `google_apis::GetAPIKey()` when it builds the URL, and the caller passes
//!   that key here.
//! - `EstablishedConnection::close` and `on_remote_close` panic where the C++
//!   reaches `NOTREACHED`. `FidoTunnelDevice::match_advert` panics where the
//!   C++ `std::get` throws, if the device is not paired. A reply type is
//!   compared with `expected_reply_type_` as `None`, which is a mismatch, where
//!   the C++ `.value()` would throw.
//! - `FidoTunnelDevice::on_tunnel_ready` ignores `routing_id`, as the C++ does.
//! - The events of the socket reach the device through `on_tunnel_ready` and
//!   `on_tunnel_data`. `on_tunnel_data` is an associated function that takes the
//!   `Rc`, so that the device is not borrowed while the established connection
//!   runs a request callback. In state `kReady` the data goes to the
//!   `EstablishedConnection`, which is where the C++ reparents it.
//! - `PairedInfo::decrypted_eid` and `QRInfo::decrypted_eid` are not stored, and
//!   nor is the ID for logging of the `EstablishedConnection`. The C++ reads
//!   them only for logs, or not at all.
//! - The JSON parse error of the timezone request has no text, since
//!   `chromium_base` does not give the error. The message is
//!   `JSONReader failed: parse error`.
//! - `TimeZoneResponseData::to_string_for_debug` prints every NaN as `nan`,
//!   where printf prints `-nan` for a NaN with the sign bit set. Infinities
//!   print as `inf` and `-inf`, and the other doubles with six decimals.
//! - `DecodePaddedCBORMap` is written here for the CBOR values of
//!   `components_cbor_s1`. `device_fido_cable_3::padding` has the same function
//!   over its own `CborCodec`, and it is not used here.
//! - The `Crypto` and `NoiseState` traits of `device-fido-cable-3` are the
//!   caller's, as they are for the handshake code.

pub mod fido_tunnel_device;
pub mod timezone_request;
