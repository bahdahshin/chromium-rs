// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files, with their unit tests where they exist:
//!
//! - `components/sync/base/weak_handle.h` and `.cc`: [`weak_handle`].
//! - `components/sync/engine/cycle/debug_info_getter.h`: [`debug_info_getter`].
//! - `components/sync/engine/events/protocol_event_buffer.h` and `.cc`:
//!   [`protocol_event_buffer`].
//! - `components/sync/model/data_type_store.h`: [`data_type_store`].
//! - `components/sync/model/data_type_sync_bridge.h` and `.cc`:
//!   [`data_type_sync_bridge`].
//! - `components/sync/model/in_memory_metadata_change_list.h` and `.cc`:
//!   [`in_memory_metadata_change_list`].
//! - `components/sync/nigori/cryptographer_impl.h` and `.cc`:
//!   [`cryptographer_impl`].
//! - `components/sync/model/empty_metadata_change_list.h` and `.cc`:
//!   [`empty_metadata_change_list`].
//! - `components/sync/protocol/attachment_metadata.h` and `.cc`:
//!   [`attachment_metadata`].
//! - `components/sync/protocol/entity_data.h` and `.cc`: [`entity_data`].
//! - `components/sync/protocol/proto_value_conversions.h` and `.cc`:
//!   [`proto_value_conversions`].
//! - `components/sync/protocol/proto_memory_estimations.h` and `.cc`:
//!   [`proto_memory_estimations`].
//! - `components/sync/service/type_status_map_for_debugging.h`:
//!   [`type_status_map_for_debugging`].
//! - `components/feed/core/v2/public/persistent_key_value_store.h` and `.cc`:
//!   [`persistent_key_value_store`].
//! - `storage/browser/file_system/sandbox_origin_database_interface.h` and `.cc`:
//!   [`sandbox_origin_database_interface`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! `PORTED.tsv` has no row that is `missing` or `other-system`. All 17 tests of
//! `weak_handle_unittest.cc` are ported, including the five that post from a
//! second thread.
//!
//! ## Tests not ported
//!
//! - `components/sync/protocol/proto_value_conversions_unittest.cc`: all 18
//!   `TEST`s are ported. 17 are `*_test` functions in `proto_value_conversions`,
//!   and the 65 tests that `DEFINE_SPECIFICS_TO_VALUE_TEST` generates are there
//!   too. `UniquePositionToValue` is in
//!   `components-sync-s7/tests/unique_position_to_value.rs`, not in this crate.
//!   It needs `UniquePosition::to_debug_string`, which is in `components-sync-s7`,
//!   and `components-sync-s7` depends on this crate, so the test cannot be a
//!   test of this crate without a dependency cycle. Its expected value is
//!   computed with the calls that the C++ test uses. The `static_assert` that
//!   the enum has 64 data types is not a test, and it is not ported.
//! - `components/sync/nigori/cryptographer_impl_unittest.cc`: 27 of 27 tests are
//!   ported, in [`cryptographer_impl`]. They use the real Nigori keys of
//!   `components-sync-s3` with the reference primitives. The key pairs and the
//!   HPKE operations use a stand-in library, see the differences below.
//! - `components/sync/model/in_memory_metadata_change_list_unittest.cc`: 9 of 9
//!   tests are ported, in [`in_memory_metadata_change_list`].
//!
//! ## Differences from the C++
//!
//! - `proto_value_conversions` takes the debug string of a unique position from a
//!   [`UniquePositionDebugString`](proto_value_conversions::UniquePositionDebugString)
//!   argument. The raw bytes of four fields are converted with
//!   `String::from_utf8_lossy`, see below.
//! - `BookmarkSpecificsData` in the tests uses a fixed creation time in place of
//!   `base::Time::Now()`, so the expected values are fixed.
//! - `proto_memory_estimations` uses `size_of` for the sizes of the structs, and
//!   the capacity of `Vec` for the repeated fields. There is no small-string
//!   optimization, so the numbers are not those of the C++ on every platform.
//! - `EntityData::to_dictionary_value` takes a
//!   [`TimeDebugString`](entity_data::TimeDebugString) for its time fields, see
//!   [`entity_data`].
//! - `ProtocolEventBuffer` takes the command line as an argument, since
//!   `CommandLine::ForCurrentProcess()` does not exist here. Its test uses a test
//!   event with a timestamp, in place of `PollGetUpdatesRequestEvent`, whose
//!   implementation is in no slice.
//! - `WeakHandle` keeps its `Weak` reference in a thread-local table of the owner
//!   thread, keyed by an id. The shared core holds only the id, the owner thread
//!   and a `RemotePoster`, so a handle is `Send` and `Sync` for every `T`. `call`
//!   takes a `Send` closure, since it may be posted from another thread. A posted
//!   call holds the core, so it still runs after every handle is reset, as in
//!   C++. `WeakHandle::is_on_owner_thread` compares the current thread with the
//!   thread that made the handle. The C++ compares with the current sequence of
//!   the owner's task runner. The two agree here, because the owner queue is
//!   `!Send` and runs only on the thread that made it.
//! - `persistent_key_value_store::PersistentKeyValueStore` takes its keys and
//!   values as `&[u8]`, and returns a value as `Vec<u8>`, since the C++
//!   `std::string` may hold any bytes and the Android bridge passes arbitrary
//!   byte arrays. No crate calls its `put` or `get` yet, and the only crate that
//!   names the trait, `components-signin-s6`, names only the type. Its `Result`
//!   also derives `Clone`, which the C++ type does not have. It is kept because
//!   removing it would change the public API.
//! - `proto_value_conversions` does not port `AccountValuableMetadataSpecificsToValue`.
//!   The C++ header declares it, but no `.cc` file defines it, so there is no code to
//!   port. The header also declares `WebAuthnCredentialSpecificsToValue`, with a
//!   capital `A`, which no `.cc` file defines. The `.cc` defines
//!   `WebauthnCredentialSpecificsToValue`, which is ported as
//!   `webauthn_credential_specifics_to_value`.
//! - Four fields are `bytes` in the protos but are reported as plain `VISIT`
//!   fields by `proto_visitors.h`, so C++ stores their raw bytes in a
//!   `base::Value` string. `base::Value` here holds only UTF-8 `String`s, so these
//!   are converted with `String::from_utf8_lossy`, which replaces bytes that are
//!   not UTF-8 with U+FFFD. The fields are `DataTypeContext.context`,
//!   `PasswordReuseLookup.verdict_token`,
//!   `ArcPlayTermsOfServiceConsent.play_terms_of_service_hash` and
//!   `AssistantActivityControlConsent.ui_audit_key`. The C++ `base::Value` DCHECKs
//!   that a string is UTF-8, so for valid UTF-8 the output is the same.
//! - `proto_visitors.h` has 290 `VISIT_PROTO_FIELDS` blocks. 270 of them are
//!   reached by a converter in this file. The other 20 are for 19 messages that
//!   no converter here reaches, such as `DataTypeState`, `NigoriLocalData`,
//!   `CryptographerData` and `PersistedEntityData`, and for
//!   `google::protobuf::Timestamp`. None of their fields is reported by a
//!   converter here, so they are not ported in this file. Every block of the 270
//!   reached messages was compared with the Rust converters by script: the same
//!   field names are reported with the same kinds (plain value, base64 `bytes`,
//!   secret, enum name or repeated field, as the macro says), and the Rust
//!   converter for each scalar field has the Rust type of the field in
//!   `chromium-proto`.
//! - `DataTypeStore` derives from `DataTypeStoreBase`, which is not ported. The
//!   types of that header are stand-ins in [`data_type_store`].
//! - `DataTypeSyncBridge` is a trait, with the types of the header that are not
//!   ported as associated types. The default `CreateMetadataChangeList` makes an
//!   [`in_memory_metadata_change_list::InMemoryMetadataChangeList`]. The
//!   constructor's call `OnModelStarting(this)` is [`data_type_sync_bridge::model_starting`],
//!   which the caller runs once the bridge is in an `Rc<RefCell<_>>`.
//! - `CryptographerImpl<L>` is generic over the library `L`, which is a
//!   [`NigoriFactory`](components_sync_s4::nigori::nigori_key_bag::NigoriFactory)
//!   and an [`HpkeLibrary`](crypto_s2::hpke::HpkeLibrary). The library is held in
//!   an `Rc`, since the cross user sharing methods of `Cryptographer` need it and
//!   take no library argument. Its unit tests use a stand-in library, which is
//!   not BoringSSL: its X25519 keys are not X25519 values, and its HPKE seals and
//!   opens the plaintext unchanged. The tests therefore check the keys and the
//!   calls of this crate, and not the secrecy of the encryption.
//! - `AttachmentMetadata::estimate_memory_usage` is the capacity of a temporary
//!   blob ID and the length of an attachment ID. C++ adds one byte to a heap
//!   string and gives 0 for a short string stored inline, so the numbers can
//!   differ.
//! - `FilePath` is `std::path::PathBuf`.

pub mod attachment_metadata;
pub mod cryptographer_impl;
pub mod data_type_store;
pub mod data_type_sync_bridge;
pub mod debug_info_getter;
pub mod empty_metadata_change_list;
pub mod entity_data;
pub mod in_memory_metadata_change_list;
pub mod persistent_key_value_store;
pub mod proto_memory_estimations;
pub mod proto_value_conversions;
pub mod protocol_event_buffer;
pub mod sandbox_origin_database_interface;
pub mod type_status_map_for_debugging;
pub mod weak_handle;
