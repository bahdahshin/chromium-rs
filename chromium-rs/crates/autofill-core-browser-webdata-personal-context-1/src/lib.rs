// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial port of Chromium's personal context entity metadata sync code
//! (components/autofill/core/browser/webdata/personal_context/).
//!
//! ## C++ files covered
//!
//! * personal_context_entity_metadata_sync_util.h and .cc (all of it)
//! * personal_context_entity_metadata_sync_bridge.h and .cc (the in-memory
//!   suppression and confirmation records, their persistence, and the merge
//!   and cleanup logic)
//!
//! ## Not ported
//!
//! * `PersonalContextEntityMetadataSyncBridge` as a `syncer::DataTypeSyncBridge`
//!   subclass. The trait and the factory that builds the bridge belong to the
//!   sync component, which is not in this slice. The bridge's sync methods are
//!   plain methods here, with the same names and behaviour.
//! * `GetControllerDelegate()`. It forwards to the change processor, which is
//!   not ported.
//! * The `DataTypeStore` and `DataTypeLocalChangeProcessor` classes, the
//!   `os_crypt_async` service, the sequence checker, the weak-pointer factory
//!   and `base::ObserverList`. They are described by the traits in `sync` and
//!   `env`, which the caller implements. The observer list is replaced by a list
//!   of weak references.
//! * `DeletionOrigin`. The only origin this data type uses is `Unspecified`, so
//!   the processor's `delete()` does not take it.
//! * The metrics functions `LogEntitySuppressionLoadDropReason` and
//!   `LogEntitySuppressionLoadDroppedRecordCount`. They are in
//!   `personal_context_metrics`, which is not in this slice. They are reached
//!   through `Environment::record_load_drop_reason` and
//!   `Environment::record_dropped_record_count`.
//! * SHA-256, case folding, whitespace collapsing, the schema lookup
//!   (`StringToEntityType`, `StringToAttributeType`), the clock, GUID generation
//!   and the entity model's merge constraints. The caller provides them through
//!   `env::Environment`. This crate does not implement any cryptography.
//! * The encryption itself. `os_crypt_async::Encryptor` is the trait
//!   `sync::Encryptor`.
//!
//! ## Tests not ported
//!
//! * The tests in personal_context_entity_metadata_sync_util_unittest.cc that
//!   compare a hash with a literal value, `GetEntitySuppressionHash`,
//!   `GetEntitySuppressionHash_MultipleAttributes` and
//!   `GetEntityConfirmationHash`. The expected values are SHA-256 digests, and
//!   this crate takes SHA-256 from the caller. The fake used in the tests does
//!   not compute SHA-256, so the literal values cannot be checked here.
//! * 53 of the 63 `TEST_F` cases in
//!   personal_context_entity_metadata_sync_bridge_unittest.cc are not ported
//!   yet. The bridge they test is only partly ported (see "Not ported"), and
//!   the port does not have a test for each of their cases. The fakes in
//!   `test_support` and `bridge_tests` (an in-memory store and a processor
//!   that records puts and deletes) can run most of them, so a later pass can
//!   add them. Cases that check the gMock call order need more recording in
//!   those fakes. The ten ported cases are in the module `bridge_tests`:
//!   `InitialLoadFromStore`,
//!   `InitialLoadFromStore_DeduplicatesMatchingEntriesWithDifferentGuids`,
//!   `DataIsEncryptedInStore`, `LocalSuppress`, `LocalSuppressAndUnsuppress`,
//!   `LocalUnsuppressNonExistingEntry`, `ApplyIncrementalSyncChanges_Add`,
//!   `ApplyIncrementalSyncChanges_Delete`, `ApplyDisableSyncChanges` and
//!   `MergeFullSyncData_UploadsLocalOnlyEntries`.
//!
//! ## Differences from the C++
//!
//! * Hashing, case folding, whitespace collapsing and the schema lookup are
//!   the caller's. In C++ they are free functions in `crypto`, `base` and the
//!   autofill schema.
//! * `EntityType` and `AttributeType` are named values, compared by name. In
//!   C++ they are enum values. Ordered containers are therefore sorted by name,
//!   not by enum value. Equality and the hashes do not depend on that order.
//! * The protobuf messages are plain Rust types with a proto2 wire codec
//!   (`proto`). Every field is an `Option`, as in proto2. Unknown fields are kept
//!   as raw bytes and written after the known fields.
//! * A string field that is not valid UTF-8 makes the parse fail. proto2 accepts
//!   such strings in C++.
//! * The store, the change processor and the encryptor return their results
//!   directly. In C++ these results arrive through callbacks that run later.
//! * The bridge is created without its store and encryptor. The caller delivers
//!   them with `on_store_created` and `on_encryptor_ready`. Loading starts when
//!   both have arrived, as in the C++ barrier.
//! * `CHECK`s become early returns. Where C++ would stop the process (the bridge
//!   is not loaded, the storage key does not match the GUID, a record cannot be
//!   encrypted), this port returns without changing anything. An encryption
//!   failure is reported to the change processor. `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   is not checked, because the bridge is not shared between threads here.
//! * `ApplyDisableSyncChanges()` does nothing when the bridge is not loaded.
//!   In C++ the `CHECK` stops the process in that case.
//! * The attribute value of an entity is a value that is present or absent.
//!   Whether an empty value counts as present is decided by the caller, which
//!   builds `EntityInstance`.

pub mod bridge;
pub mod entity;
pub mod env;
pub mod proto;
pub mod sync;
#[cfg(test)]
pub mod test_support;
pub mod util;
