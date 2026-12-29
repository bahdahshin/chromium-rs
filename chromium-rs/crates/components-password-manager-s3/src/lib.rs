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
//!   [`csv_password_parser_impl`]. The getters of the `StructTraits` of the Mojo
//!   type are [`csv_password_parser_impl::csv_password_to_mojom`].
//! - `components/sync/nigori/nigori_storage_impl`: [`nigori_storage_impl`].
//! - `components/sync/nigori/keystore_keys_cryptographer`: [`keystore_keys_cryptographer`].
//! - `components/sync/nigori/required_passphrase_verifier_impl`:
//!   [`required_passphrase_verifier_impl`].
//! - `components/sync/protocol/collaboration_metadata`: [`collaboration_metadata`].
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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function of the covered files is ported. Not in the covered files,
//! and not ported: the reading side of the Mojo traits in
//! `components/password_manager/services/csv_password/public/mojom/csv_password_parser_mojom_traits.{h,cc}`,
//! that is `StructTraits::Read` and `EnumTraits::FromMojom`.
//!
//! ## Tests not ported
//!
//! - `encryption_utils_unittest.cc`: `EncryptAndDecrypt`,
//!   `EncryptAndDecryptWithPredefinedKey`, `CipherIsCommutative` and
//!   `CreateNewKey`. Each compares the output of the elliptic-curve library
//!   (hash to the P-256 curve and scalar multiplication) with a value that
//!   the library gives, or with a value that the library's own keys produce.
//!   This crate takes that library as the trait `CommutativeCipherLibrary`,
//!   and no implementation of P-256 with hash to curve is in the tree. The
//!   only logic of this crate in these tests is the choice of key and of
//!   curve in the `cipher_*` wrappers. Porting them needs such a library in
//!   some crate, and an implementation must not be written here.
//!
//! The other tests are ported, in the modules of the files they test. Their
//! expected values are the C++ ones.
//!
//! ## Differences from the C++
//!
//! - The feature functions read the `FeatureList` of the current thread. See
//!   [`remote_actor_features`].
//! - `CsvPasswordParserImpl` holds its receiver. The receiver's target is a
//!   small [`csv_password_parser_impl`] `ParserTarget` that holds a `Weak`
//!   pointer to the parser, so there is no reference cycle. Dropping the
//!   parser closes the pipe, as the C++ destructor does.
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
//!   `FromKeystoreKeys` panics where the C++ `CHECK` fails. That `CHECK`
//!   passes `base::NotFatalUntil::M162`, which makes a failure non-fatal in
//!   earlier milestones; the port panics in every build. The passphrase check
//!   of the verifier panics when a key cannot be derived, as its C++ `CHECK`
//!   does.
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
//! - `CollaborationMetadata::estimate_memory_usage` counts the capacity of the
//!   three strings, as the C++ `EstimateMemoryUsage` of `std::string` does, but
//!   Rust has no small-string optimisation. A string with no capacity counts 0,
//!   and any other string counts its capacity plus 1. The C++ counts 0 for a
//!   string kept inside the object, which Rust cannot tell apart.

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
