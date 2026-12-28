// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of the slice `components-sync-s14`:
//!
//! - `components/sync/engine/commit_util.{h,cc}`
//! - `components/sync/engine/events/{commit_request_event, get_updates_response_event,
//!   normal_get_updates_request_event}.{h,cc}`
//! - `components/sync/engine/loopback_server/persistent_unique_client_entity.{h,cc}`
//! - `components/sync/engine/sync_engine.{h,cc}`
//! - `components/sync/model/crypto/agile_symmetric_key.{h,cc}` and
//!   `agile_symmetric_key_set.{h,cc}`
//! - `components/sync/model/data_type_store_base.{h,cc}`
//! - `components/sync/model/data_type_store_with_in_memory_cache.{h,cc}`
//! - `components/policy/core/common/remote_commands/remote_commands_queue.{h,cc}`
//! - `components/web_package/signed_web_bundles/signed_web_bundle_id.{h,cc}`
//!
//! The modules mirror the C++ paths, without the `components/` prefix.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The implementation of `SyncEngine` (`SyncEngineImpl`) is not in this slice.
//!   [`engine::sync_engine::SyncEngine`] is the interface only.
//! - The AES-256-GCM and ChaCha20-Poly1305 ciphers are not in this crate. They
//!   come from the `AeadLibrary` trait of `crypto-s2`, which the caller passes in.
//! - The SHA-1 and HMAC-SHA-1 of the loopback server come from the
//!   `ObsoletePrimitives` trait of `crypto-obsolete-s1`, which the caller passes in.
//! - Every C++ function of the slice has a row in `PORTED.tsv`. None is missing.
//!
//! ## Tests not ported
//!
//! - `agile_symmetric_key_unittest.cc`: `ShouldDecryptGoldenAes256Gcm` and
//!   `ShouldDecryptGoldenChacha20Poly1305`. They decrypt fixed bytes with the real
//!   AES-256-GCM and ChaCha20-Poly1305 ciphers, which are the `AeadLibrary` of
//!   `crypto-s2`. No reference implementation of these ciphers is in the tree, so
//!   the test uses a fake. The part of the decryption that this crate does (the
//!   nonce split and the key size) is checked by the other tests of that file. The
//!   other ten tests of that file are ported in `model/crypto/agile_symmetric_key/tests.rs`.
//!
//! All other C++ tests of the slice are ported: 10 of `agile_symmetric_key_unittest.cc`,
//! 7 of `agile_symmetric_key_set_unittest.cc`, 4 of
//! `data_type_store_with_in_memory_cache_unittest.cc`, 3 of
//! `persistent_unique_client_entity_unittest.cc`, and the tests of the remote
//! commands queue and of the signed web bundle ID.
//!
//! ## Differences from the C++
//!
//! - C++ globals are passed as arguments. `AgileSymmetricKey` and
//!   `AgileSymmetricKeySet` take an [`model::crypto::agile_symmetric_key::AgileCrypto`]
//!   that holds the AEAD library, the primitives, the random source and the features.
//!   The C++ code reads these from globals.
//! - `UniquePosition` debug strings come in through `Arc<dyn UniquePositionDebugString>`
//!   in the event constructors, instead of a global function.
//! - `SyncEngine` is a trait with associated types for the host, the encryption
//!   observer and the components factory. `InitParams` is generic over them,
//!   because a trait object cannot name an associated type.
//! - Callbacks are `Box<dyn FnOnce(...)>`. A callback is called at most once.
//! - `DataTypeStoreWithInMemoryCache` is generic over [`model::data_type_store_with_in_memory_cache::UnderlyingDataTypeStore`].
//!   The `WriteBatch` of `components-sync-s5` is a marker with no methods, so the
//!   cache cannot call the store's batch through it. The store takes the batch
//!   methods of [`model::data_type_store_base::WriteBatch`] instead.
//! - `RemoteCommandsQueue` is shared through `Rc` and `RefCell`. When a job is
//!   terminated from inside its own callback, the queue finishes it after the
//!   callback returns, so that no borrow is held across the callback.
//! - `NigoriPassKey` has only a `for_testing` constructor in `components-sync-s3`.
//!   `AgileSymmetricKey::from_legacy_nigori_proto` uses it.
//! - CHECK failures of the C++ code are `panic!`s. A CHECK is for a broken invariant
//!   of this crate, not for data from a caller. Parsing of caller data returns `None`.
//! - The `create_for_*_public_key` functions of `SignedWebBundleId` panic if the
//!   key has no bytes. Only a key made by the default-construct tag has none.

pub mod engine;
pub mod model;
pub mod policy;
pub mod web_package;
