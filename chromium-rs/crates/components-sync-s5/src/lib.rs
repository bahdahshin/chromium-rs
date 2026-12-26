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
//! - `components/sync/service/type_status_map_for_debugging.h`:
//!   [`type_status_map_for_debugging`].
//! - `components/feed/core/v2/public/persistent_key_value_store.h` and `.cc`:
//!   [`persistent_key_value_store`].
//! - `storage/browser/file_system/sandbox_origin_database_interface.h` and `.cc`:
//!   [`sandbox_origin_database_interface`].
//!
//! ## State
//!
//! This crate has not been accepted, because five C++ tests of weak handles
//! across threads are not ported, `proto_value_conversions` is missing, and
//! its tests were not compared with the C++.
//!
//! ## Not ported
//!
//! This crate is not complete. The files below have functions that are missing
//! in `PORTED.tsv`, and they block acceptance.
//!
//! - `components/sync/protocol/proto_value_conversions.h` and `.cc`. They
//!   convert each sync message to a value. The C++ does this with a visitor
//!   over the fields listed in `proto_visitors.h`, and with customizations for
//!   some messages: redaction of secrets, optional fields and the update
//!   triggers. `chromium-proto` has no field reflection, so the conversions
//!   have to be written by hand, one per message type. That is not written yet.
//! - `EntityData::ToDictionaryValue`, `EntityData::EstimateMemoryUsage` and
//!   `PrintTo` for `EntityData`. They need the conversions above, and the memory
//!   estimates of `proto_memory_estimations.h`, which no crate has.
//!
//! ## Tests not ported
//!
//! - `components/sync/base/weak_handle_unittest.cc`: `CallThreaded`,
//!   `CallAfterDestroyThreaded`, `CallAfterInvalidateThreaded`,
//!   `DeleteOnOtherThread` and `WithDestroyedThread` post the calls from a second
//!   OS thread. This is a known limit that blocks acceptance: [`weak_handle::WeakHandle`]
//!   holds an `Rc` and a [`chromium_base::task::TaskQueue`], which is `!Send`
//!   and has no way to post from another thread, so a handle cannot be used
//!   from a second thread. The other twelve tests are ported.
//! - `components/sync/protocol/proto_value_conversions_unittest.cc`: none of its
//!   18 `TEST`s is ported, and neither are the 65 `TEST`s that the
//!   `DEFINE_SPECIFICS_TO_VALUE_TEST` macro generates. They check
//!   `proto_value_conversions`, which is not ported (see above).
//! - `components/sync/nigori/cryptographer_impl_unittest.cc`: 27 of 27 tests are
//!   ported, in [`cryptographer_impl`]. They use the real Nigori keys of
//!   `components-sync-s3` with the reference primitives. The key pairs and the
//!   HPKE operations use a stand-in library, see the differences below.
//! - `components/sync/model/in_memory_metadata_change_list_unittest.cc`: 9 of 9
//!   tests are ported, in [`in_memory_metadata_change_list`].
//!
//! ## Differences from the C++
//!
//! - `ProtocolEventBuffer` takes the command line as an argument, since
//!   `CommandLine::ForCurrentProcess()` does not exist here. Its test uses a test
//!   event with a timestamp, in place of `PollGetUpdatesRequestEvent`, whose
//!   implementation is in no slice.
//! - `WeakHandle` is single-threaded, see above. `WeakHandle::is_on_owner_thread`
//!   compares the current thread with the thread that made the handle. The C++
//!   compares with the current sequence of the owner's task runner. The two agree
//!   here, because a handle and its queue cannot leave the thread that made them.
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
pub mod protocol_event_buffer;
pub mod sandbox_origin_database_interface;
pub mod type_status_map_for_debugging;
pub mod weak_handle;
