// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of six C++ files: `device/fido/ctap_make_credential_request`,
//! `device/fido/fido_authenticator` and `net/dns/host_resolver_internal_result`,
//! with the unit test of the last one.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/ctap_make_credential_request.h` and `.cc`: in
//!   [`ctap_make_credential_request`].
//! - `device/fido/fido_authenticator.h` and `.cc`: in [`fido_authenticator`].
//! - `net/dns/host_resolver_internal_result.h` and `.cc`: in
//!   [`host_resolver_internal_result`].
//! - `net/dns/host_resolver_internal_result_unittest.cc`: in
//!   `host_resolver_internal_result_unittest`, all 24 of its tests.
//!
//! The modules [`bio_enrollment`], [`credential_management`],
//! [`discoverable_credential_metadata`], [`fido_request_handler_base`] and
//! [`fido_tunnel_device`] are not among the six files. They hold only the
//! types, and the marker traits, that the files above use from other headers.
//!
//! ## Not ported
//!
//! Every function of the six files is ported; `PORTED.tsv` lists them. The
//! functions of the other headers are not in this crate:
//!
//! - `BioEnrollmentResponse::Parse`, the parse functions of the credential
//!   management responses, and `EnumerateRPsResponse`. The types are here, the
//!   parsers are not.
//! - The `Observer` and `FidoTunnelDevice` interfaces have no methods here. The
//!   traits are empty markers, because `fido_authenticator.cc` only passes
//!   pointers to them.
//!
//! ## Tests not ported
//!
//! None. All 24 TESTs of `host_resolver_internal_result_unittest.cc` are ported.
//! `ctap_make_credential_request` and `fido_authenticator` have no unit tests in
//! the C++ slice, so none are ported for them.
//!
//! ## Differences from the C++
//!
//! - Dependencies are passed in. `parse` takes the `KeyLibrary` that the C++
//!   `HMACSecret::Parse` reaches elsewhere. The result conversions take an
//!   `Idna` for host canonicalization and an `InterfaceNames` for scope IDs.
//! - `CtapMakeCredentialRequest` is generic over the key type `K`. The C++ uses
//!   the `PublicKey` type directly. `FidoAuthenticator` has an associated type
//!   `Key` for the same reason.
//! - `JsonRequest` is held in `Arc`, which is what `scoped_refptr` is in Rust.
//! - `base::OnceCallback` is `Box<dyn FnOnce>`. `base::WeakPtr` is
//!   `std::sync::Weak`.
//! - The C++ `std::multimap` of metadata is a `Vec` sorted by key, with equal
//!   keys kept in insertion order.
//! - `NOTREACHED()` in the default methods of `FidoAuthenticator` becomes a
//!   panic. `DCHECK` becomes `debug_assert!` and `CHECK` becomes `assert!`, with
//!   a `# Panics` section in the documentation.
//! - The `AsData()` accessors are `as_data` and `as_data_mut`. The non-const
//!   `AsMetadata()`, `AsError()` and `AsAlias()` overloads are not given. The
//!   `as_metadata`, `as_error` and `as_alias` accessors are the const ones.
//! - `HostResolverInternalResult::clone_result` takes the `Idna` that the C++
//!   constructors use. The C++ `Clone()` goes through the constructors, which
//!   canonicalize the names again, so a clone of a result read from a value
//!   has the canonical name, while the original keeps the name as read.
//! - A subclass `from_value`, such as `HostResolverInternalDataResult::from_value`,
//!   returns `None` when the `type` of the value names another kind. The C++
//!   accepts such a value and builds an object whose type does not match its
//!   class.
//! - A canonical name that is not UTF-8 is replaced by the name as given. The
//!   canonical form of a host name is ASCII, so this does not happen for host
//!   names.

pub mod bio_enrollment;
pub mod credential_management;
pub mod ctap_make_credential_request;
pub mod discoverable_credential_metadata;
pub mod fido_authenticator;
pub mod fido_request_handler_base;
pub mod fido_tunnel_device;
pub mod host_resolver_internal_result;

#[cfg(test)]
mod host_resolver_internal_result_unittest;
