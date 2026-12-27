// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `chromeos/ash/components` (Boca Babelorca, chaps
//! utilities, attestation D-Bus client, and the Kcer chaps clients).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `chromeos/ash/components/chaps_util/chaps_util.h`,
//!   `chromeos/ash/components/chaps_util/chaps_util.cc`: [`chaps_util`]. The trait
//!   [`chaps_util::ChapsUtil`] and the factory [`chaps_util::ChapsUtilFactory`],
//!   which replaces the process-wide factory of the C++.
//! - `chromeos/ash/components/kcer/chaps/session_chaps_client.h` and `.cc`:
//!   [`session_chaps_client`]. The chaps D-Bus client is the trait
//!   [`chaps_client::ChapsClient`]; the PKCS#11 constants are in
//!   [`pkcs11_definitions`] and the wire messages in [`chaps_proto`].
//! - `chromeos/ash/components/kcer/chaps/high_level_chaps_client.h` and `.cc`:
//!   [`high_level_chaps_client`].
//! - `chromeos/ash/components/dbus/attestation/attestation_client.h` and `.cc`:
//!   [`attestation_client`]. The `::attestation` messages are type parameters of
//!   [`attestation_client::AttestationMessages`], and the D-Bus object is the trait
//!   [`attestation_client::AttestationProxy`].
//!
//! ## Not ported
//!
//! - `chromeos/ash/components/dbus/attestation/fake_attestation_client.h` and
//!   `.cc`: the fake client is not ported. `AttestationClient::InitializeFake`
//!   takes the fake that the caller creates, as
//!   [`attestation_client::AttestationClientSlot::initialize_fake`].
//! - `chromeos/ash/components/chaps_util/chaps_util_impl.h` and `.cc`, and
//!   `chaps_slot_session.h`: the default `ChapsUtilImpl` is not ported.
//!   [`chaps_util::ChapsUtilFactory::create`] takes it as a closure.
//! - `chromeos/ash/components/dbus/chaps/chaps_client.cc`: the D-Bus client is
//!   not ported, and so are `ChapsClient::Get`, `Initialize`, `InitializeFake`
//!   and `Shutdown`. The Kcer clients take the client as an argument.
//! - `chromeos/ash/components/dbus/chaps/fake_chaps_client.cc`: not ported as a
//!   module. The session tests use `FakeChapsClient` in
//!   `session_chaps_client_tests.rs`, which gives the same results.
//! - The log messages (`LOG`, `VLOG`, `VLOG_IF`) of `tachyon_client.cc`,
//!   `attestation_client.cc` and `session_chaps_client.cc` are not ported.
//! - `chromeos/constants/pkcs11_definitions.h`: only the constants that the
//!   Kcer chaps clients use are in [`pkcs11_definitions`].
//! - `chromeos/dbus/constants/dbus_switches.h`: only the `attestation-server`
//!   switch name is in [`attestation_client::ATTESTATION_SERVER_SWITCH`].
//! - The generated messages of `kcer/attributes.pb.h`, `kcer/key_permissions.pb.h`
//!   and the chaps `.proto` files are not in the source tree. [`chaps_proto`] has
//!   only `Attribute` and `AttributeList`, and `chaps::KeyPermissions` is not
//!   ported.
//!
//! ## Tests not ported
//!
//! None of the 20 tests of the two Kcer unit test files is left out. The 8
//! `TEST_F` of `session_chaps_client_unittest.cc` and the 12 `TEST_F` of
//! `high_level_chaps_client_unittest.cc` are ported. These three unit test files
//! in the same directories are not ported, because each tests a class whose `.cc`
//! file is in no crate:
//!
//! - `chromeos/ash/components/dbus/chaps/chaps_client_unittest.cc`: `ChapsClient`,
//!   whose implementation is `chaps_client.cc`.
//! - `chromeos/ash/components/chaps_util/chaps_util_impl_unittest.cc`:
//!   `ChapsUtilImpl`, whose implementation is `chaps_util_impl.cc`.
//! - `chromeos/ash/components/boca/babelorca/tachyon_client_impl_unittest.cc`:
//!   `TachyonClientImpl`, whose implementation is `tachyon_client_impl.cc`.
//!
//! ## Tests ported
//!
//! - `chromeos/ash/components/kcer/chaps/session_chaps_client_unittest.cc`: the 8
//!   tests, in `session_chaps_client_tests.rs`. The fake of the D-Bus client
//!   (`fake_chaps_client.cc`) is `FakeChapsClient` in the same file.
//! - `chromeos/ash/components/kcer/chaps/high_level_chaps_client_unittest.cc`: the
//!   12 tests, in `high_level_chaps_client_tests.rs`, with a mock session.
//! - `chaps_util.rs` has 3 tests of its own. The C++ `attestation_client.cc` has
//!   no unit test in the slice; `attestation_client_tests.rs` tests the port with
//!   a fake proxy.
//!
//! ## Differences from the C++
//!
//! - `TachyonClient` is a trait. Its statics `HandleResponse` and
//!   `MaybeRecordUma` are free functions in [`tachyon_client`]. `MaybeRecordUma`
//!   records into a [`chromium_base::metrics::Histograms`] passed by the caller,
//!   where the C++ uses the global `UmaHistogramSparse`.
//! - The loader is read through [`tachyon_client::UrlLoaderResponse`]. The
//!   response code is not read from the mojom response headers.
//! - `ChapsUtil::GenerateSoftwareBackedRSAKey` has associated types for the NSS
//!   slot and keys. Its out parameters are `&mut`, as in the C++.
//! - `ChapsUtil::Create` takes the default implementation as a closure, and
//!   `ChapsUtilFactory` holds the test factory as a [`chaps_util::FactoryCallback`]
//!   that the caller owns. It is not a process-wide static. `GetFactoryCallback`
//!   is [`chaps_util::ChapsUtilFactory::new`].
//! - The chaps D-Bus client is passed to [`session_chaps_client::SessionChapsClientImpl::new`]
//!   as an `Option<Rc<C>>`, where the C++ uses the global `ChapsClient::Get()`.
//!   Sessions are kept in a `BTreeMap` (`flat_map`), and callbacks hold `Weak`
//!   references in place of `WeakPtr`. The sequence checker is replaced by
//!   single-thread ownership through `Rc`.
//! - Methods of the high-level client are renamed where the C++ has two overloads:
//!   `set_attribute_value_for_objects` is the overload for several objects. The
//!   accessors of [`chaps_proto::Attribute`] are `attr_type()`, `length()` and
//!   `value()`, and [`chaps_proto::AttributeList`] has `attributes_size`,
//!   `attributes` and `add_attributes`.
//! - Some values are placeholders that this port chose, because the C++ headers
//!   that have them are not in the source tree. They must be replaced before the
//!   crate talks to a real daemon, and `high_level_chaps_client.h` does not count
//!   as ported until then: the `CKR_DBUS_*` return codes (0xC0000001 to
//!   0xC0000003), `KEY_IN_SOFTWARE` (0x80000001) and the custom `CKA_CHROMEOS_*`
//!   and `CKA_BROWSER_*` attributes (0x80000010 to 0x80000012).
//! - [`chaps_proto::KEY_PERMISSIONS_SIZE_HINT`] (40) is a buffer hint, not
//!   `sizeof(chaps::KeyPermissions)`, which is not known here.
//! - The protobuf layout of `chaps::Attribute` and `chaps::AttributeList` is
//!   hand-written with field numbers 1 to 3, an assumption that needs the `.proto`,
//!   which is not in the tree.
//! - An attribute length from the daemon is limited to `MAX_ATTRIBUTE_LENGTH`
//!   (1 MiB). A larger length gives `CKR_DBUS_DECODING_ERROR`. The C++
//!   `DidGetAttributeLength` allocates the length it is given.
//! - The attestation client takes the messages as type parameters, and the
//!   `base::CommandLine` value of the `attestation-server` switch is passed to
//!   [`attestation_client::get_verified_access_server_type`] as a `&str`. The
//!   `Initialize`, `Shutdown` and `Get` statics are [`attestation_client::AttestationClientSlot`].
//!   `TestInterface` is the trait [`attestation_client::TestInterface`], which the
//!   real client does not implement. The 80 second timeout of `GetCertificate` is
//!   kept.
//! - The response body of [`tachyon_client::handle_response`] is a `String`, as
//!   `TachyonResponse` keeps it. The C++ body is a `std::string` that can hold any
//!   bytes, so the caller must decode the body before it is passed in.
//! - The C++ `VLOG` and `LOG` messages are not ported, because this crate has no
//!   logging. No key or PIN is written to a log or an error message.

pub mod attestation_client;
pub mod chaps_client;
pub mod chaps_proto;
pub mod chaps_util;
pub mod high_level_chaps_client;
pub mod pkcs11_definitions;
pub mod session_chaps_client;
pub mod tachyon_client;
