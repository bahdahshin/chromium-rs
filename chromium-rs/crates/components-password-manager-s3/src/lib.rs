// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/password_manager` and
//! `components/sync`, slice 3. This is a partial port: see "Not ported".
//!
//! Covered C++ files, one module each with the same name:
//!
//! - `components/password_manager/core/browser/remote_actor/remote_actor_switches`:
//!   [`remote_actor_switches`].
//! - `components/password_manager/core/browser/password_reuse_detector_consumer`:
//!   [`password_reuse_detector_consumer`], generic over the credential type.
//! - `components/password_manager/core/common/remote_actor/remote_actor_features`:
//!   [`remote_actor_features`].
//! - `components/password_manager/core/common/remote_actor/remote_actor_credential_sharing_policy`:
//!   [`remote_actor_credential_sharing_policy`].
//! - `components/password_manager/core/browser/leak_detection/encryption_utils`:
//!   [`encryption_utils`], with the commutative cipher taken as a trait.
//! - `components/password_manager/services/csv_password/csv_password_parser_impl`:
//!   [`csv_password_parser_impl`]. The `StructTraits` of the Mojo type are
//!   [`csv_password_parser_impl::csv_password_to_mojom`].
//! - `components/sync/nigori/nigori_storage_impl`: [`nigori_storage_impl`].
//! - `components/sync/nigori/keystore_keys_cryptographer`: [`keystore_keys_cryptographer`].
//! - `components/sync/nigori/required_passphrase_verifier_impl`:
//!   [`required_passphrase_verifier_impl`].
//! - `components/sync/protocol/collaboration_metadata`: [`collaboration_metadata`],
//!   without `EstimateMemoryUsage`.
//! - `components/sync/service/get_all_nodes_request_barrier`: [`get_all_nodes_request_barrier`].
//! - `components/sync/service/get_types_with_unsynced_data_request_barrier`:
//!   [`get_types_with_unsynced_data_request_barrier`].
//! - `components/sync/nigori/sync_encryption_handler_observer_list`:
//!   [`sync_encryption_handler_observer_list`].
//! - `components/password_manager/core/browser/password_reuse_manager_signin_notifier`:
//!   [`password_reuse_manager_signin_notifier`], generic over the type of
//!   `PasswordReuseManager`, which is not ported in any crate.
//! - `components/password_manager/core/browser/sharing/password_receiver_service`:
//!   [`password_receiver_service`], generic over the types of `SyncService`
//!   and of the controller delegate.
//!
//! ## State
//!
//! This crate has not been accepted, because the memory estimate of the
//! collaboration metadata is missing, and the CSV parser is never freed once
//! it has a receiver.
//!
//! ## Not ported
//!
//! - `CollaborationMetadata::EstimateMemoryUsage`: the C++ value is the capacity
//!   of the strings inside `GaiaId` and `CollaborationId`. Those types show only
//!   their text, so the value cannot be computed here. A capacity accessor in
//!   `google-apis-gaia-s1` and `components-sync-s4` would make it possible.
//!
//! ## Tests not ported
//!
//! - `encryption_utils_unittest.cc`: `EncryptAndDecrypt`,
//!   `EncryptAndDecryptWithPredefinedKey`, `CipherIsCommutative` and
//!   `CreateNewKey`. They check the results of the elliptic-curve library,
//!   which is taken as the trait `CommutativeCipherLibrary`, and no such
//!   library is in the tree.
//!
//! The other tests are ported, in the modules of the files they test. Their
//! expected values are the C++ ones.
//!
//! ## Differences from the C++
//!
//! - The feature functions read the `FeatureList` of the current thread. See
//!   [`remote_actor_features`].
//! - `CsvPasswordParserImpl` holds its receiver, and the receiver holds the
//!   parser as its target. The parser is therefore not freed while the pipe
//!   exists, and the pipe is not closed when the parser is dropped. The C++
//!   object closes its pipe when it is destroyed.
//! - `PasswordReuseDetectorConsumer` is generic over the type of
//!   `MatchingReusedCredential`, which no crate has in Rust yet.
//! - The hashes and the scrypt KDF of `encryption_utils` take the
//!   `crypto-s1` `Primitives` trait as an argument.
//! - The Nigori keys of `keystore_keys_cryptographer` and
//!   `required_passphrase_verifier_impl` are made by a [`NigoriFactory`] that
//!   the caller supplies, in place of `Nigori::CreateByDerivation` and
//!   `Nigori::CreateByImport`. Their constructors take a `NigoriPassKey`, which
//!   this crate cannot make, since the only constructor of `NigoriPassKey` is
//!   `for_testing`. The factory is therefore the caller's choice. Methods that
//!   copy a key bag take the factory, as `Clone()` in C++ copies keys.
//!   `FromKeystoreKeys` panics where the C++ `CHECK`s, and so does the
//!   passphrase check of the verifier when a key cannot be derived.
//! - `NigoriStorageImpl` writes its file through a temporary file with a name
//!   unique to the process, then renames it. The C++ `ImportantFileWriter`
//!   also takes a histogram suffix, which is not ported. The C++ logs of
//!   `DLOG(ERROR)` are not ported, since no logger is in the tree. The thread
//!   check of the object is a debug assertion.
//! - The barriers hold their state in an `Rc` and a `RefCell`, not in a
//!   thread-safe reference count. Their destructor prints the `DLOG(WARNING)`
//!   text to standard error, and only in builds with debug assertions, as the
//!   C++ `DLOG` does.
//! - `SyncEncryptionHandlerObserverList::notify_passphrase_required` takes a
//!   function that makes one verifier per observer, in place of `Clone()`.
//! - `notify_cryptographer_state_changed` takes a reference, where C++ takes a
//!   pointer that may be null.
//! - `PrintTo` is `CollaborationMetadata::print_to`, which returns the text.
//! - `AsWeakPtr` returns a `std::rc::Weak`, in place of `base::WeakPtr`.

pub mod collaboration_metadata;
pub mod csv_password_parser_impl;
pub mod encryption_utils;
pub mod get_all_nodes_request_barrier;
pub mod get_types_with_unsynced_data_request_barrier;
pub mod keystore_keys_cryptographer;
pub mod nigori_storage_impl;
pub mod password_receiver_service;
pub mod password_reuse_detector_consumer;
pub mod password_reuse_manager_signin_notifier;
pub mod remote_actor_credential_sharing_policy;
pub mod remote_actor_features;
pub mod remote_actor_switches;
pub mod required_passphrase_verifier_impl;
pub mod sync_encryption_handler_observer_list;
