// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files of `chromeos/ash/components`:
//!
//! - `login/auth/recovery/cryptohome_recovery_service_client.{h,cc}`:
//!   [`cryptohome_recovery_service_client`].
//! - `login/auth/stub_authenticator.{h,cc}`: [`stub_authenticator`].
//! - `mojo_proxy/mojo_core/public/cpp/system/buffer.{h,cc}`: [`mojo_shared_buffer`].
//! - `multidevice/mojom/multidevice_mojom_traits.{h,cc}`: [`multidevice_mojom_traits`].
//! - `multidevice/stub_multidevice_util.{h,cc}`: [`stub_multidevice_util`].
//! - `network/network_config.{h,cc}`: [`network_config`].
//! - `osauth/impl/auth_hub_mode_lifecycle.{h,cc}`: [`auth_hub_mode_lifecycle`].
//! - `osauth/impl/legacy_auth_surface_registry.{h,cc}`: [`legacy_auth_surface_registry`].
//! - `osauth/public/auth_session_storage.h`: [`auth_session_storage`].
//! - `osauth/public/cryptohome_core.h`: [`cryptohome_core`].
//! - `password_manager/password_reuse_manager_provider.{h,cc}`:
//!   [`password_reuse_manager_provider`].
//! - `phonehub/onboarding_ui_tracker.{h,cc}`: [`onboarding_ui_tracker`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `AuthSessionStorage::Get` and `CryptohomeCore::Get`: convenience accessors
//!   that read the global `AuthParts`. This port has no such global.
//! - `NET_LOG` and `LOG` lines: logging is not ported.
//!
//! ## Tests not ported
//!
//! - None for the files above that have C++ tests. The C++ tree has no unit
//!   tests for `cryptohome_recovery_service_client` or `stub_authenticator`.
//!   The unit tests of `buffer` are for the Mojo core (`mojo_core/core`), not
//!   for this wrapper. The unit tests of `multidevice_mojom_traits` and
//!   `auth_hub_mode_lifecycle` are ported as `#[cfg(test)]` modules.
//!
//! The two TESTs of `network/network_config_unittest.cc` are ported in
//! [`network_config`]. They use test property names, since the real Shill
//! names are not in the source tree.
//!
//! ## Differences from the C++
//!
//! - [`network_config::NetworkConfig::parse_from_service_property_value`] takes
//!   the Shill property names as [`network_config::NetworkConfigPropertyNames`].
//!   The C++ takes them from `dbus-constants.h`, which is not in the tree.
//! - Logging is not ported. A value that the C++ logs and skips is skipped
//!   silently here.
//! - A non-string search domain is skipped. The C++ calls `GetString()` on it,
//!   which fails a CHECK there.
//! - `create_stub_host_phone` and `create_stub_client_computer` build a new
//!   value on each call. The C++ builds it once, on the first call.
//! - `create_stub_client_computer` takes the `FeatureList` as an argument. The
//!   C++ reads the global feature state instead.
//! - `password_reuse_manager_provider::get` returns an `Rc`, since the provider
//!   is owned by its registration. The C++ returns a reference.
//! - [`legacy_auth_surface_registry`] passes the connector to each callback,
//!   since the C++ callback list gets it as a pointer argument.
//! - The `base::Location` argument of the `AuthSessionStorage` borrow methods is
//!   left out. It only serves tracing.
//! - [`auth_hub_mode_lifecycle`]: the owner is held as a `Weak` reference, the
//!   engines are shared `Rc<RefCell<_>>`, and the WeakPtr invalidation of the C++
//!   is an epoch counter. An engine callback for a factor without an engine is
//!   ignored, where the C++ inserts it.
//! - [`cryptohome_recovery_service_client`]: a successful response with no body
//!   is reported as a network error. The C++ reads the empty optional without a check.
//!   The request is passed as `&[u8]`. The C++ takes a binary `std::string`,
//!   while the `RecoveryRequest` of `chromeos-ash-s2` is a `String`.
//! - [`multidevice_mojom_traits`]: the traits are plain functions, and the wire
//!   serialization is not used. A mojom `string` must be UTF-8, so a non-UTF-8
//!   public key has no mojom form.
//! - [`mojo_shared_buffer`]: the C `MojoCreateSharedBuffer` and the other calls
//!   come through [`mojo_shared_buffer::SharedBufferFunctions`]. The mapping is
//!   a `Box<dyn MappedBuffer>` whose `Drop` unmaps it.
//! - [`stub_authenticator`]: the cryptography of the key transform is the
//!   `Primitives` of `crypto_s1`, passed to `StubAuthenticator::new`.

pub mod auth_hub_mode_lifecycle;
pub mod auth_session_storage;
pub mod cryptohome_core;
pub mod cryptohome_recovery_service_client;
pub mod legacy_auth_surface_registry;
pub mod mojo_shared_buffer;
pub mod multidevice_mojom_traits;
pub mod network_config;
pub mod onboarding_ui_tracker;
pub mod password_reuse_manager_provider;
pub mod stub_authenticator;
pub mod stub_multidevice_util;
