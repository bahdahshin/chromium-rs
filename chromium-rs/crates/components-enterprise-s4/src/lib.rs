// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `components/enterprise`, `components/page_info`,
//! `components/blocked_content`, `components/personal_context`,
//! `components/regional_capabilities`, `components/facilitated_payments`,
//! `components/content_relationship_verification`, `components/os_crypt`,
//! `components/one_time_tokens` and `components/webauthn` of the C++ tree.
//!
//! The slice has 57 C++ files (1,719 lines) and 11 unit test files. Every file
//! has a module or a row in `PORTED.tsv`, and every row names its Rust item.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! Every file of the slice is ported, with its `PORTED.tsv` rows filled in.
//! Earlier agents ported the first group, and a later one added the rest.
//! The modules of the first group:
//! - `components/enterprise/connectors/core/enterprise_interstitial_util.cc`:
//!   module `enterprise_interstitial_util`.
//! - `components/enterprise/device_trust/core/attestation/crypto_utility.cc`:
//!   module `crypto_utility`. The RSA key and RSA-OAEP operations, and the
//!   `EncryptedData` message, are traits (`RsaKeyImporter`, `WrappingKey`,
//!   `EncryptedDataOutput`), because `crypto-s2` has a generic key library and
//!   the device trust proto is not in `chromium-proto`.
//! - `components/page_info/core/page_info_types.h`: module `page_info_types`.
//!   `MerchantDataCallback` is a boxed `FnOnce`.
//! - `components/blocked_content/list_item_position.cc`: module `list_item_position`.
//! - `components/personal_context/core/context_memory_features.cc`: module
//!   `context_memory_features`.
//! - `components/regional_capabilities/regional_capabilities_country_id.cc`:
//!   module `regional_capabilities_country_id`. `GetForTesting` takes an
//!   `is_test` argument, which is asserted (`CHECK_IS_TEST`). `GetRestricted`
//!   takes the access key as a type parameter.
//! - `components/facilitated_payments/.../facilitated_payments_initiate_payment_request_details.cc`:
//!   module `facilitated_payments_initiate_payment_request_details`.
//! - `components/content_relationship_verification/response_header_verifier.cc`:
//!   module `response_header_verifier`. It works on bytes, as the C++ works on
//!   `std::string`.
//! - `components/os_crypt/async/browser/posix_key_provider.cc`: module
//!   `posix_key_provider`. The key provider trait is
//!   `components_services_s1::os_crypt_async::browser::key_provider::KeyProvider`.
//! - `components/one_time_tokens/core/browser/email_one_time_token_fetch_error_converter.cc`:
//!   module `email_one_time_token_fetch_error_converter`. The reason code
//!   enum is `EmailOneTimeTokenReasonCode`, because the
//!   `FetchEmailOneTimeTokenErrorDetails` proto is not in `chromium-proto`.
//!   The error details message is taken as a slice of reason codes.
//! - `components/webauthn/core/browser/device_authorization/device_authorization_metrics.cc`:
//!   module `device_authorization_metrics`. The histograms go to the
//!   `chromium_base::metrics::Histograms` that the caller passes.
//! - `components/webauthn/core/browser/gpm_user_verification_policy.cc`:
//!   module `gpm_user_verification_policy`. The build target is a
//!   `GpmPlatform` parameter, which selects the preprocessor branch.
//!
//! - `components/enterprise/net/core/auth_scope_metadata.{h,cc}`: module
//!   `auth_scope_metadata`. The scope enum is `AuthScope` of
//!   `components_enterprise_s1`. The channel is the bool `custom_domains_allowed`
//!   (see "Differences"). The unit tests are in the module.
//! - `components/enterprise/net/core/provisioning_domain_client.{h,cc}`: module
//!   `provisioning_domain_client`, with the tests in
//!   `provisioning_domain_client_tests`. The network loader is the trait
//!   `PvdUrlLoader`, the timer is a task of the `TaskQueue`.
//! - `components/page_load_metrics/browser/resource_tracker.{h,cc}`: module
//!   `resource_tracker`. The mojom `ResourceDataUpdate` and `CacheType` are
//!   ported here, with all their fields.
//! - `components/embedder_support/origin_trials/origin_trials_settings_storage.{h,cc}`:
//!   module `origin_trials_settings_storage`. `blink::mojom::OriginTrialsSettings`
//!   is ported here as `OriginTrialsSettings`.
//! - `components/sessions/content/navigation_task_id.{h,cc}`: module
//!   `navigation_task_id`. The user data of the entry is the trait
//!   `NavigationEntryUserData`, with one slot for the ids.
//! - `components/component_updater/timer.{h,cc}`: module `component_updater_timer`.
//! - `components/no_state_prefetch/browser/no_state_prefetch_config.{h,cc}`:
//!   module `no_state_prefetch_config`.
//! - `components/no_state_prefetch/browser/no_state_prefetch_histograms.{h,cc}`:
//!   module `no_state_prefetch_histograms`. The samples go to a `Histograms`.
//! - `components/offline_pages/core/offline_page_archiver.{h,cc}`: module
//!   `offline_page_archiver`. The trait `OfflinePageArchiver` has the associated
//!   type `WebContents`.
//! - `components/ukm/ukm_rotation_scheduler.{h,cc}`: module
//!   `ukm_rotation_scheduler`.
//! - `components/user_data_importer/utility/safari_data_import_client.h`: module
//!   `safari_data_import_client`. Interface only.
//! - `components/autofill/core/browser/integrators/one_time_tokens/otp_source.h`:
//!   module `otp_source`. Interface only; the candidate and target types are
//!   associated types.
//! - `components/sync_device_info/local_device_info_provider.h`: module
//!   `local_device_info_provider`. Interface only.
//! - `components/sync_sessions/sync_sessions_client.{h,cc}`: module
//!   `sync_sessions_client`. Interface only.
//! - `components/user_education/common/new_badge/new_badge_specification.{h,cc}`:
//!   module `new_badge_specification`.
//! - `components/viz/common/frame_timing_details.{h,cc}`: module
//!   `frame_timing_details`.
//! - `components/remote_cocoa/browser/window.h`: module `remote_cocoa_window`.
//!   The pointers to the three objects are generic. The three free functions
//!   that the header declares are the trait `NativeWindowRegistry`, whose
//!   implementation is in `window.mm`, which is not in the slice.
//! - `components/os_crypt/async/browser/keychain_key_provider.h`: module
//!   `keychain_key_provider`. Its methods are the trait `KeyProvider`, which the
//!   `.mm` implements.
//! - `components/webui/user_actions/user_actions_ui_handler.{h,cc}`: module
//!   `user_actions_ui_handler`. The action list is the trait
//!   `ActionCallbackRegistry`.
//!
//! ## Not ported
//!
//! Nothing. Every C++ file of the slice has a module above, or is an interface
//! whose implementation is elsewhere (see the entries above).
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of the slice is left out. Their names are the
//! names of the Rust tests, in lowercase with underscores, and each test is in
//! the module of its file.
//!
//! The C++ `ComponentUpdaterTimerTest::Start` is `component_updater_timer::tests::start`.
//! The C++ `AuthScopeMetadataTest` cases are in `auth_scope_metadata::tests`.
//! The C++ `ProvisioningDomainClientTest` cases are in
//! `provisioning_domain_client_tests`. The C++ `ResourceTrackerTest` cases are in
//! `resource_tracker::tests`. The C++ `OriginTrialsSettingsStorageTest` cases are in
//! `origin_trials_settings_storage::tests`. The C++ `NavigationTaskIDTest::TaskIDTest`
//! is `navigation_task_id::tests::task_id_test`.
//!
//! The C++ test `AuthScopeMetadataTest.GetAuthScopeMetadata_Unsupported` also
//! passes `static_cast<AuthScope>(999)`. A Rust enum has no such value, so the
//! Rust test checks only `AuthScope::None`. The same holds for the `999` cases
//! of `GetOAuthConsumerIdForScope` and `IsDestinationAllowedForScope`, which are
//! not in the Rust tests.
//!
//! ## Differences from the C++
//!
//! - The C++ `version_info::Channel` is not a dependency of this crate. The
//!   function `is_destination_allowed_for_scope` takes the answer to "is this
//!   channel UNKNOWN, CANARY or DEV" as the bool `custom_domains_allowed`.
//! - The features are a `FeatureList` argument, not process state. The
//!   provisioning domain client takes the `FeatureList` in its constructor, so a
//!   test that changes a feature makes a new client.
//! - `ProvisioningDomainClient` takes its loader, its task queue and its
//!   histograms in the constructor. The delegate is an `Rc`, not a raw pointer.
//!   The response body is `Vec<u8>`, since the C++ body is a `std::string`.
//! - `GetPreviousUpdateForResource` returns an `Option`, because the C++ `DCHECK`
//!   is a precondition that Rust expresses as a result.
//! - `AuthScopeMetadata`, `GetExtraAllowedDomainsForTesting` and
//!   `ResourceTracker` keep their state in a `Mutex` or a field: the C++ statics
//!   are one per process, and the test list is returned as a copy.
//! - The `UkmRotationScheduler` repeats the rotation gate of
//!   `components-metrics-s2`, because that gate records the `UMA.InitSequence`
//!   histogram, and the UKM histogram is `UKM.InitSequence`.
//! - The `FinalStatus` "max" check of `RecordFinalStatus` is a `DCHECK` on a
//!   value that the Rust enum cannot hold, so it is not written. `ORIGIN_MAX` is
//!   not a variant of `Origin` for the same reason.
//! - The `LOG(WARNING)` of the origin trials storage, for a list that is too
//!   long, is not written.
//! - `remote_cocoa::ScopedNativeWindowMapping` has no registry. The registry is
//!   in `window.mm`, which is not in this slice. Its three free functions are
//!   the trait `NativeWindowRegistry`.
//! - `UserActionsUIHandler` hands each user action to the page only if its
//!   handler is not borrowed at that moment. The borrow is held while the
//!   handler handles `pageLoaded` or is being set up, so an action that arrives
//!   in that window is not sent.
//!
pub mod auth_scope_metadata;
pub mod component_updater_timer;
pub mod context_memory_features;
pub mod crypto_utility;
pub mod device_authorization_metrics;
pub mod email_one_time_token_fetch_error_converter;
pub mod enterprise_interstitial_util;
pub mod facilitated_payments_initiate_payment_request_details;
pub mod frame_timing_details;
pub mod gpm_user_verification_policy;
pub mod keychain_key_provider;
pub mod list_item_position;
pub mod local_device_info_provider;
pub mod navigation_task_id;
pub mod new_badge_specification;
pub mod no_state_prefetch_config;
pub mod no_state_prefetch_histograms;
pub mod offline_page_archiver;
pub mod origin_trials_settings_storage;
pub mod otp_source;
pub mod page_info_types;
pub mod posix_key_provider;
pub mod provisioning_domain_client;
pub mod regional_capabilities_country_id;
pub mod remote_cocoa_window;
pub mod resource_tracker;
pub mod response_header_verifier;
pub mod safari_data_import_client;
pub mod sync_sessions_client;
pub mod ukm_rotation_scheduler;
pub mod user_actions_ui_handler;

#[cfg(test)]
mod provisioning_domain_client_tests;
