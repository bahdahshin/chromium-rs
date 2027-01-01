// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `content/browser` directory (slice
//! `content-browser-s4`).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `content/browser/webid/delegation/sd_jwt.{h,cc}` as [`sd_jwt`], with its
//!   unit test `sd_jwt_unittest.cc`.
//! - `content/browser/webauth/client_data_json.{h,cc}` as
//!   [`client_data_json`].
//! - `content/browser/xr/webxr_internals/webxr_logger_manager.{h,cc}` as
//!   [`webxr_logger_manager`].
//! - `content/browser/smart_card/emulation/emulated_smart_card_connection.{h,cc}`
//!   as [`emulated_smart_card_connection`].
//! - `content/browser/smart_card/emulation/emulated_smart_card_context.{h,cc}`
//!   as [`emulated_smart_card_context`].
//! - `content/browser/smart_card/emulation/emulated_smart_card_context_factory.{h,cc}`
//!   as [`emulated_smart_card_context_factory`].
//!
//! The mojom types that these files use, and that no crate has, are written in
//! [`smart_card_mojom`] (for `services/device/public/mojom/smart_card.mojom`),
//! and as associated types of [`webxr_logger_manager::WebXrRecords`] (for the
//! WebXR internals and `device::mojom` messages). The manager that the
//! emulated classes call is the trait [`smart_card_emulation_manager`].
//!
//! ## Not ported
//!
//! - `content/browser/smart_card/emulation/smart_card_emulation_manager.h` is
//!   not ported. Its Rust version is in `content-browser-s3`, which plans it.
//!   Here it is the trait [`smart_card_emulation_manager::SmartCardEmulationManager`].
//!
//! ## Tests not ported
//!
//! `content/browser/smart_card/emulation/smart_card_emulation_unittest.cc` is not
//! ported here. It is not in this slice's test list: the slice `content-browser-s3`
//! owns it. Its 40 tests of the factory, the context and the connection use a
//! mock manager, and they are not ported in this crate. Its 3 tests of the
//! transaction belong to `emulated_smart_card_transaction.cc`, which INDEX.tsv does
//! not list.
//!
//! The tests of `sd_jwt_unittest.cc` are all ported.
//!
//! ## Differences from the C++
//!
//! - `sdjwt::Jwk`, `Header`, `Payload`, `Jwt`, `Disclosure` and `SdJwt` keep
//!   their JSON as `chromium_base::value` dictionaries and lists, which are
//!   sorted by key as in the C++. Strings of the JSON are `String`.
//! - A JWT or disclosure whose base64url part decodes to bytes that are not
//!   UTF-8 is refused (`None`). The C++ keeps the bytes in a `std::string`.
//! - `Signer`, `Verifier` and `Hasher` are closures: `FnOnce` for the signer
//!   and verifier, and `Fn` for the hasher. Their types are generic parameters.
//! - `Disclosure::create_salt` takes the random source as a parameter, because
//!   `std` has no random numbers. The C++ uses `crypto::RandBytesAsArray`.
//! - Functions that return `std::optional` only because `base::WriteJson` can
//!   fail return the value directly. `WriteJson` cannot fail for these values,
//!   because the values are strings, lists and dictionaries of finite numbers.
//!   This holds for `Jwk::serialize`, `Header::to_json`, `Payload::to_json`,
//!   `Disclosure::to_json` and `Jwt::serialize`.
//! - `Disclosure::digest` returns the base64url hash, and does not return an
//!   optional value. The hasher always returns a value.
//! - `Jwk::kty`, `Header::typ` and `Header::alg` panic when the value is
//!   missing, as the C++ `CHECK`s do. The constructors and `from_dict`
//!   guarantee that the value is present, so the panic cannot happen.
//! - The `Jwk` factories `es256`, `rs256`, `ed25519`, `mldsa44`, `mldsa65` and
//!   `mldsa87` panic on an empty key, as the C++ `CHECK`s do.
//! - `JwtVerification` uses a fake signer and a fake verifier, instead of an
//!   Ed25519 key. The verifier accepts exactly the signature of the message.
//!   The test also checks that a changed payload does not verify.
//! - `build_client_data_json_with_payment` writes the origin of the payee as
//!   the `url::Origin` serialization of the mojom origin. An origin with a
//!   nonce serializes as `null`. The mojom typemap is not called.
//! - `WebXrLoggerManager::new` takes the task queue of its pipes, and returns
//!   an `Rc`, because the receiver of the renderer listener points back at the
//!   manager through a `Weak` reference. `BindRenderListener` is
//!   `bind_render_listener`. A second call replaces the receiver of the first.
//!   The port does not check the binding state of the C++ `mojo::Receiver`.
//! - `EmulatedSmartCardContextFactory` holds a `Weak` reference to the manager,
//!   where the C++ holds a `raw_ref`. When the manager is gone, `CreateContext`
//!   answers `NoService`.
//! - `EmulatedSmartCardContext::create` keeps the context alive through the
//!   pipe, as `mojo::MakeSelfOwnedReceiver` does. The context keeps its
//!   receiver, and the disconnect handler of the receiver releases it when the
//!   remote is dropped. `release` closes the receiver, as `Close()` does.
//! - The emulated classes answer with `NoService` or `ServiceStopped` when the
//!   manager is gone, as the C++ does. `Disconnect` answers with success.

pub mod client_data_json;
pub mod emulated_smart_card_connection;
pub mod emulated_smart_card_context;
pub mod emulated_smart_card_context_factory;
pub mod sd_jwt;
pub mod smart_card_emulation_manager;
pub mod smart_card_mojom;
pub mod webxr_logger_manager;
