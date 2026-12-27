// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `chromeos/ash/components` (Boca Babelorca, chaps
//! utilities, attestation D-Bus client, and the Kcer chaps clients).
//!
//! ## State
//!
//! This crate has not been accepted, because the clients for attestation and
//! for keys in hardware, and their 20 C++ tests, are not ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/boca/babelorca/tachyon_client.h`,
//!   `chromeos/ash/components/boca/babelorca/tachyon_client.cc`: [`tachyon_client`].
//!   The `TachyonClient::StartRequest` method is the trait method
//!   [`tachyon_client::TachyonClient::start_request`]. `HandleResponse` and
//!   `MaybeRecordUma` are [`tachyon_client::handle_response`] and
//!   [`tachyon_client::maybe_record_uma`]. The header of the loader is read
//!   through [`tachyon_client::UrlLoaderResponse`].
//! - `chromeos/ash/components/chaps_util/chaps_util.h`: the trait
//!   [`chaps_util::ChapsUtil`], without `Create`, `SetFactoryForTesting` and
//!   the `FactoryCallback` alias.
//!
//! ## Not ported
//!
//! - `chromeos/ash/components/chaps_util/chaps_util.cc`: `ChapsUtil::Create`
//!   returns `ChapsUtilImpl`, which is in `chaps_util_impl.h`. That header is
//!   in no crate, and no slice has it. `SetFactoryForTesting` and the factory
//!   `GetFactoryCallback` depend on the same types, so they are not ported.
//! - `chromeos/ash/components/dbus/attestation/attestation_client.h` and
//!   `attestation_client.cc`: the `AttestationClient` interface and its D-Bus
//!   implementation take the `::attestation::*` protocol buffer messages. Those
//!   messages are generated from `chromeos/ash/components/dbus/cryptohome/attestation.proto`,
//!   which is in the source tree, but no crate has the generated messages. The
//!   fake client (`fake_attestation_client.h`) and
//!   `dbus/constants/dbus_switches.h` are not in any crate either. So the whole
//!   file is missing: there is no way to write a signature for the methods
//!   without the message types. The `base::CommandLine` switch
//!   `kAttestationServer` is read in `GetVerifiedAccessServerType`, and that
//!   function also needs the `VAType` enum from the same protos.
//! - `chromeos/ash/components/kcer/chaps/session_chaps_client.h` and
//!   `session_chaps_client.cc`: the chaps D-Bus client
//!   (`chromeos/ash/components/dbus/chaps/chaps_client.h`) is in no crate. The
//!   PKCS#11 definitions (`chromeos/constants/pkcs11_definitions.h`) are in no
//!   crate either. The protocol messages (`chaps::*`, `kcer/attributes.pb.h`,
//!   `kcer/key_permissions.pb.h`) are in no crate, and the `chaps` and Kcer
//!   `.proto` sources they come from are not in the source tree.
//! - `chromeos/ash/components/kcer/chaps/high_level_chaps_client.h` and
//!   `high_level_chaps_client.cc`: same as the session client. The helper
//!   functions `AddAttribute`, `GetDefaultLength` and `MakeSpan` build
//!   `chaps::Attribute` messages and PKCS#11 attribute types, so they are not
//!   ported either.
//!
//! ## Tests not ported
//!
//! The tests drive `HighLevelChapsClient` and `SessionChapsClient`. Their
//! implementation files are in this slice, but they are not ported yet, because
//! their dependencies above (the chaps D-Bus client, the PKCS#11 definitions and
//! the chaps and Kcer protocol messages) are in no crate. So none of them are
//! ported. These are the tests that are missing:
//!
//! - `chromeos/ash/components/kcer/chaps/high_level_chaps_client_unittest.cc`:
//!   `HighLevelChapsClientTest.CreateObject`, `DestroyObject`,
//!   `DestroyObjectsWithRetriesFullSuccess`,
//!   `DestroyObjectsWithRetriesPartialSuccess`,
//!   `DestroyObjectsWithRetriesFullFailure`,
//!   `GetAttributeValueFirstTrySuccess`, `GetAttributeValueGetSizeSuccess`,
//!   `SetAttributeValue`, `SetAttributeValueForMultipleObjects`, `FindObjects`,
//!   `Sign` and `GenerateKeyPair`.
//! - `chromeos/ash/components/kcer/chaps/session_chaps_client_unittest.cc`:
//!   `KcerSessionChapsClientTest.CreateAndFetchObject`,
//!   `CreateFindDestroyObject`, `SetGetAttributeValue`, `Sign`,
//!   `GenerateAndGetKeyPair`, `CannotOpenSessionThenAllMethodsFail`,
//!   `AllMethodsDontReopenSession` and `AllMethodsTryReopenSession`.
//!
//! The C++ `tachyon_client.cc` and `chaps_util.cc` have no unit tests in this
//! slice.
//!
//! ## Differences from the C++
//!
//! - `TachyonClient` is a trait. Its statics `HandleResponse` and
//!   `MaybeRecordUma` are free functions in [`tachyon_client`].
//! - `MaybeRecordUma` records into a [`chromium_base::metrics::Histograms`]
//!   passed by the caller, where the C++ uses the global
//!   `UmaHistogramSparse`. It takes the `uma_name` of the request as an
//!   `Option<&str>`.
//! - The loader is read through [`tachyon_client::UrlLoaderResponse`]. The
//!   response code is not read from the mojom response headers, because the
//!   parsed `net::HttpResponseHeaders` is not available from them.
//! - `ChapsUtil::GenerateSoftwareBackedRSAKey` has associated types for the NSS
//!   slot and keys. Its out parameters are `&mut`, as in the C++.
//! - The C++ `VLOG` and `LOG` messages are not ported, because this crate has no
//!   logging.

pub mod chaps_util;
pub mod tachyon_client;
