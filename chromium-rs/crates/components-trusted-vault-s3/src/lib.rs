// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Rust port of `components/trusted_vault`, part 3.
//!
//! C++ files of this slice:
//! - `icloud_keychain_recovery_factor.{h,cc}`: [`icloud_keychain_recovery_factor`].
//! - `legacy_standalone_trusted_vault_storage.{h,cc}`: [`legacy_standalone_trusted_vault_storage`].
//! - `standalone_trusted_vault_client.{h,cc}`: [`standalone_trusted_vault_client`].
//! - `trusted_vault_request.{h,cc}`: [`trusted_vault_request`].
//!
//! [`trusted_vault_histograms`] holds the histogram names that these files
//! record (`TrustedVault.FileReadStatus`, `TrustedVault.FileWriteSuccess`,
//! `TrustedVault.DownloadKeysStatus`). The C++ `trusted_vault_histograms` is
//! not in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `StandaloneTrustedVaultFrontend` (`standalone_trusted_vault_frontend.{h,cc}`)
//!   is in no slice and has no crate. [`standalone_trusted_vault_client`] takes
//!   it as the trait `StandaloneTrustedVaultFrontend`.
//! - `ICloudRecoveryKey::Create` and `Retrieve` (`icloud_recovery_key_mac.{h,cc}`)
//!   use the macOS iCloud Keychain. They are taken as the trait
//!   `ICloudRecoveryKeyStore`. The C++ `CreateForTest` and the synchronous
//!   helpers in `icloud_recovery_key_mac.cc` are not ported.
//! - `trusted_vault_throttling_connection.h` has no crate. It is taken as the
//!   trait `TrustedVaultThrottlingConnection`.
//! - `LocalRecoveryFactor` is not implemented for `ICloudKeychainRecoveryFactor`.
//!   Its `LocalRecoveryFactorType` has a `kICloudKeychain` value only on macOS.
//!   The factor's methods are inherent methods, and the factor type is passed in.
//! - The network traffic annotation: `create_traffic_annotation_tag` returns the
//!   annotation's name. The annotation is not registered with any annotation
//!   table.
//! - `net::SimpleURLLoader` and `network::mojom::URLLoaderFactory` are the
//!   traits `UrlLoader` and `UrlLoaderFactory`. No network is used.
//! - `google_apis/credentials_mode.h` is not in any crate. The credentials mode
//!   is the constant `CredentialsMode::OmitBug775438Workaround`.
//!
//! ## Tests not ported
//!
//! `standalone_trusted_vault_client_unittest.cc` has 12 `TEST_F`s. Each one
//! builds the client on the real `StandaloneTrustedVaultFrontend`, which is in
//! no slice, so none can run in this crate:
//! - ShouldPreEnrollOnStartup
//! - ShouldFallbackToKeyRetrievalWhenPreEnrollmentRejected
//! - ShouldFollowKeyRotationOnUserEnrolment
//! - ShouldResolveErrorAndRegisterFactorsAfterFollowingKeyRotation
//! - ShouldReadKeysAndStateFromDiskOnClientRestart
//! - ShouldShareFrontendAndRouteDomainNotifications
//! - ShouldStoreAndFetchKeysAcrossDomains
//! - ShouldMigrateFromLegacyStorageOnRestart
//! - ShouldCheckCanEnrollEligibility
//! - ShouldEnroll
//! - ShouldFollowKeyRotationOnSecondClientAfterEnroll
//! - ShouldReRegisterLocalRecoveryFactorsOnDisjointStoreKeysAfterReset
//!
//! The 17 tests of `legacy_standalone_trusted_vault_storage_unittest.cc` and
//! the 15 tests of `trusted_vault_request_unittest.cc` are ported under the
//! snake_case names of the C++ tests.
//!
//! ## Differences from the C++
//!
//! - Digests: the file format needs MD5 and SHA-256. No crate offers them to
//!   call, so the legacy storage takes them as the trait `FileDigests`. Tests
//!   use SHA-256 from `crypto-s1` and an RFC 1321 MD5 that exists only in the
//!   tests.
//! - Protocol buffer: the generated `LocalTrustedVaultFileContent` checks its
//!   `serialized_local_trusted_vault` field as UTF-8. The C++ `string` holds any
//!   bytes, so the file's message is decoded with its own fields 1 to 3 as
//!   `Vec<u8>`. The wire format is the same.
//! - Unknown data versions: the C++ CHECKs the data version in each upgrade step.
//!   Here an unknown version makes `read_data_from_disk` use empty data
//!   (`UnsupportedDataVersion`), and nothing is written.
//! - Files: the C++ writes with `base::ImportantFileWriter`. The Rust writes a
//!   new temporary file with mode 0600, syncs it, and renames it into place.
//!   It does not sync the directory, as `ImportantFileWriter` does.
//! - Storage mutators: `mutate_user_vault` and `batch_mutate_storage` take
//!   `&mut dyn FnMut`. A mutator that calls back into the storage panics, since
//!   the storage uses a `RefCell`.
//! - Callbacks: the C++ posts callbacks to the current task runner. The Rust
//!   posts them to the per-thread `current_default_task_queue` (a leaked
//!   `TaskQueue`). The `BackoffEntry` clock is the same queue.
//! - Feature flags: the C++ reads the global `FeatureList`. The Rust
//!   `ICloudKeychainDependencies` takes an `Rc<FeatureList>`.
//! - `ICloudKeychainRecoveryFactor`: where the C++ CHECKs that an ongoing entry
//!   exists in a callback, the Rust does nothing. The callback's token shows that
//!   its entry was removed, so the C++ CHECK cannot fail.
//! - A download result that has an icloud key with no public key counts as a
//!   corrupted membership (in recovery) or is skipped (in registration).
//! - `OnRegistered`: the C++ NOTREACHED()s on `RegistrationNotAttempted` and
//!   `RegistrationCancelled`. The Rust does nothing else with those statuses and
//!   still runs the callback.
//! - Histograms are per thread (`thread_local!`).

pub mod icloud_keychain_recovery_factor;
pub mod legacy_standalone_trusted_vault_storage;
pub mod standalone_trusted_vault_client;
pub mod trusted_vault_histograms;
pub mod trusted_vault_request;
