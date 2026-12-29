// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/policy/core/common`,
//! `components/policy/` (export headers) and `components/search_engines`, for
//! Linux.
//!
//! ## C++ files covered
//!
//! - `components/policy/core/common/features.{h,cc}`: [`features`].
//! - `components/policy/core/common/policy_pref_names.h`: [`policy_pref_names`].
//! - `components/policy/core/common/management/management_service.{h,cc}`:
//!   [`management::management_service`].
//! - `components/policy/core/common/policy_scheduler.{h,cc}`:
//!   [`policy_scheduler`].
//! - `components/policy/core/common/policy_types.h`: [`policy_types`].
//! - `components/policy/core/common/schema_internal.h`: [`schema_internal`].
//! - `components/policy/core/common/system_features_disable_list_constants.h`:
//!   [`system_features_disable_list_constants`].
//! - `components/policy/policy_export.h` and
//!   `components/policy/proto/policy_proto_export.h`: export macros, not needed.
//! - `components/search_engines/`: `template_url_id.h`, `choice_made_location.h`,
//!   `regulatory_extension_type.h`, `search_engine_type.h`,
//!   `search_engines_pref_names.h`, `search_engines_switches.{h,cc}`,
//!   `template_url_service_client.h`, `template_url_service_observer.h` and
//!   `search_engine_choice/search_engine_choice_switches.{h,cc}`: see
//!   [`search_engines`].
//!
//! ## Not ported
//!
//! - `scoped_critical_policy_section.{h,cc}`: Windows only. It calls
//!   `EnterCriticalPolicySection` from `userenv` and uses `HANDLE`.
//! - The Windows branch of
//!   `ManagementService::GetManagementAuthorityTrustworthinessForPolicyLoadingImpl`,
//!   which skips the Azure AD provider. On Linux the general trustworthiness
//!   is returned.
//! - `ScopedBlockingCall` and `AssertBlockingAllowed` in the management service.
//!   The port has no thread restrictions.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` checks. The port is single threaded.
//! - Names declared only for Windows, macOS, Android, iOS or ChromeOS in
//!   `policy_pref_names.h`, `search_engines_pref_names.h` and
//!   `search_engines_switches.{h,cc}`. Android-only features in `features.h`,
//!   the desktop Android policy features, and the iOS and Android features of
//!   `search_engines_switches.h` are also not here, nor the Windows-only
//!   `kRejectWeakKeywordHashes`.
//! - The platform management status providers (Azure AD, MDM and the others).
//!   They are not in this slice.
//!
//! ## Tests not ported
//!
//! - `scoped_critical_policy_section_unittest.cc`: all tests. The class is
//!   Windows only.
//! - `management_service_unittest.cc`: the Windows tests that use
//!   `AzureActiveDirectoryStatusProvider`, `AzureActiveDirectoryDeviceStatusProvider`
//!   and `PlatformManagementService`, which are Windows only. The other tests
//!   are ported.
//! - `management_service_unittest.cc`: `ScopedManagementServiceOverrideForTesting`
//!   is a helper in a header outside this slice. The test module has a local
//!   helper with the same behaviour.
//!
//! ## Differences from the C++
//!
//! - Ownership uses `Rc` and `Weak`. A `PrefService` cache is held as a `Weak`,
//!   which is the non-owning `raw_ptr` of C++.
//! - `ManagementStatusProvider` is a trait. Its base-class logic is provided
//!   methods over a [`management::management_service::ProviderCache`].
//! - There is no thread pool. `ManagementStatusProvider::fetch_authority_async`
//!   runs the fetch on the calling thread and posts the reply to the
//!   `TaskQueue` that the service was given. The reply therefore runs later,
//!   on the same queue, as in C++.
//! - `PolicyScheduler::new` and `ManagementService::new` take the `TaskQueue`
//!   that they post to, in place of the current default task runner.
//! - Callbacks are `Box<dyn FnOnce>` and `Rc<dyn Fn>`. Observers use
//!   `chromium_base::observers::ObserverList`.
//! - `EnterpriseManagementAuthority` is a wrapper of `i32` with the flag
//!   constants, since C++ converts any `int` to it. The trustworthiness and
//!   the policy enums are Rust enums, with the variants in the same order.
//! - `schema_internal::RestrictionNode` is an enum, where C++ uses a union.
//! - `features` and `search_engines_switches` read the `FeatureList` that the
//!   caller passes, in place of the global list.
//! - `TemplateUrlId` is a small `i64` ID with 0 as the invalid value, because
//!   `base::IdType64` is not in the crates.
//! - `TemplateUrlService` is a marker trait, because the class is not in any
//!   crate yet. The client's methods take it as `Option<&dyn TemplateUrlService>`.
//! - `TemplateURLServiceClient::SetKeywordSearchTermsForURL` takes the term as
//!   `&[u16]`, as `std::u16string` may hold unpaired surrogates.
//! - `ui::ImageModel` and `gfx::Image` come from `ui-base-s1` and `ui-gfx-s1`.
//!   The base class has no icon, so both getters return `None`.
//! - The `ManagementService` virtual methods with empty base bodies are plain
//!   methods that do the same.
//! - Test helpers: `TestingPrefServiceSimple` is replaced by a `PrefService`
//!   from `PrefServiceFactory`, with an in-memory user store.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod features;
pub mod management;
pub mod policy_pref_names;
pub mod policy_scheduler;
pub mod policy_types;
pub mod schema_internal;
pub mod search_engines;
pub mod system_features_disable_list_constants;
