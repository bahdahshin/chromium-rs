// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the first part of `device/fido`: the shared constants and types of
//! the WebAuthn and CTAP code, the feature flags, the transport protocols, and
//! the network context factory.
//!
//! C++ files covered:
//!
//! - `device/fido/cable/v2_constants.h`: [`cable_v2_constants`]
//! - `device/fido/fido_parsing_utils.h`: the C++ file is empty, so there is
//!   nothing to port.
//! - `device/fido/network_context_factory.h`: [`network_context_factory`]
//! - `device/fido/public/features.h` and `features.cc`: [`features`]
//! - `device/fido/public/fido_types.h`: [`fido_types`]
//! - `device/fido/public/fido_constants.h` and `fido_constants.cc`:
//!   [`fido_constants`]
//! - `device/fido/public/fido_transport_protocol.h` and `.cc`:
//!   [`fido_transport_protocol`]
//!
//! ## Not ported
//!
//! - The Windows, Apple and Android feature flags in `features.h` and
//!   `features.cc`. They are inside `#if` blocks that the Linux and ChromeOS
//!   build does not take: `kWebAuthUseNativeWinApi`,
//!   `kWebAuthnWinApiCacheBindingFailures` and `kWebAuthnWinPrfOnCreate`
//!   (Windows), `kPasskeyUnlockICloudRecovery` (Apple), and
//!   `kWebAuthnPublishPrelinkingInfo` (Android). The Linux and ChromeOS
//!   features, and the `kWebAuthnLocalGpmPasskeysMode` parameter, are ported.
//! - The `base::FeatureParam` cache and the `base::FeatureList` global. The
//!   state is read from a [`chromium_base::feature::FeatureList`] that the
//!   caller passes in.
//! - `base::Feature` objects are not registered anywhere. They are plain
//!   constants.
//! - The `COMPONENT_EXPORT` macros. Rust has no export list for these
//!   constants, so they are ordinary `pub` items.
//!
//! ## Tests not ported
//!
//! The C++ files have no unit tests in this slice. The tests in this crate
//! check the values that the C++ defines, and each `#[test]` is written from
//! the C++ source.
//!
//! ## Differences from the C++
//!
//! - C++ `enum class` values with the same number (`kMinValue`, `kMaxValue`,
//!   `kCtap2ErrExtensionFirst`, `CoseKeyKey` entries and the like) are
//!   associated constants or the first variant with that value. The enum
//!   variants have distinct values, as Rust requires.
//! - `CoseKeyKey` is a wrapper of `i32` with associated constants, because
//!   several of its C++ values are the same.
//! - C++ names drop the leading `k`, and are in Rust case. The C++ misspellings
//!   `Ctap2ErrProcesssing`, `VenderLast` and `DigitialIdentities` keep their
//!   spelling. `kCtap2_0` is `Ctap20`, because Rust variant names cannot have
//!   underscores.
//! - `operator<<` is [`std::fmt::Display`], and prints the same text as C++
//!   (`0x<hex> (<name>)`).
//! - `base::EnumSet<FidoTransportProtocol>` is a `BTreeSet`, which iterates in
//!   the same order.
//! - `kCtapResponseCodeList` is a slice of the code values, and membership is
//!   tested with `contains`. Its values are the same as the C++ list.
//! - C++ `std::string_view` and `const char*` constants are `&'static str`.
//! - `base::Seconds`, `base::Milliseconds` and the like are
//!   [`chromium_base::time::TimeDelta`] constructors, which are `const`.
//! - `NetworkContextFactory` returns `Option<Rc<dyn NetworkContext>>`, where
//!   C++ returns a raw pointer that may be null. It has the same shape as
//!   `NetworkContextGetter` in `services-network-s1`.
//! - `ConvertToFidoTransportProtocol`, `ToString` and
//!   `AuthenticatorAttachmentFromTransport` are free functions with snake_case
//!   names. `ToString` and the `NOTREACHED` branches of the transport functions
//!   panic for `DeprecatedAoa`, as the C++ `NOTREACHED()` does.
//! - The C++ anonymous-namespace name functions return `&'static str` instead of
//!   `std::string`.

pub mod cable_v2_constants;
pub mod features;
pub mod fido_constants;
pub mod fido_transport_protocol;
pub mod fido_types;
pub mod network_context_factory;
