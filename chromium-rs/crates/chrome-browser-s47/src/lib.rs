// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `chrome/browser` (Dino, Glic, launchpad, lookalikes,
//! media router discovery).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chrome/browser/dino/dino_prefs.h` and `.cc`: [`dino_prefs`].
//! - `chrome/browser/extensions/api/declarative_content/content_condition.h`
//!   and `.cc`: [`content_condition`].
//! - `chrome/browser/glic/gemini_enterprise/geic_guest_url.h` and `.cc`:
//!   [`geic_guest_url`], with all the tests of `geic_guest_url_unittest.cc`.
//! - `chrome/browser/glic/gemini_enterprise/geic_url_allowlist.h` and `.cc`:
//!   [`geic_url_allowlist`], with all the tests of `geic_url_allowlist_unittest.cc`.
//! - `chrome/browser/glic/glic_settings_util.h` and `.cc`, and the `Open*`
//!   functions of `glic_settings_util_desktop.cc`: [`glic_settings_util`].
//! - `chrome/browser/glic/host/glic_drive_picker_account_util.h` and `.cc`:
//!   [`glic_drive_picker_account_util`], with all the tests of its unittest.
//! - `chrome/browser/glic/public/glic_conversation_util.h` and `.cc`:
//!   [`glic_conversation_util`].
//! - `chrome/browser/launchpad/tasks_store.h` and `.cc`: [`tasks_store`].
//! - `chrome/browser/lookalikes/lookalike_url_tab_storage.h` and `.cc`:
//!   [`lookalike_url_tab_storage`].
//! - `chrome/browser/media/router/discovery/discovery_network_info.h` and
//!   `.cc`: [`discovery_network_info`].
//! - `chrome/browser/context_hub/project_resume/project_card_sanitizer.h` and
//!   `.cc`: [`project_card_sanitizer`], with all the tests of its unittest.
//!   The proto `ProjectResumeResponse` is not generated into `chromium-proto`,
//!   so the messages are mirrored by local structs with the field numbers of
//!   `project_resume.proto` and `common_data.proto`.
//!   The mirrors hold only the fields the sanitizer reads or writes. The other
//!   scalar fields of the reference messages (ids, titles, timestamps, and the
//!   `DateTime` and `Timestamp` values) are not mirrored. `PendingAction` and
//!   `Resource` carry `target_url`, which the sanitizer holds without changing.
//! - `chrome/browser/enterprise/encryption/cache_encryption_provider_impl.h`
//!   and `.cc`: [`cache_encryption_provider_impl`], with all the tests of its
//!   unittest, and the mojo binding `BindNewRemote`.
//! - `chrome/browser/extensions/service_worker_startup_deferral.h` and `.cc`:
//!   [`service_worker_startup_deferral`]. The class is ported with its own
//!   tests; see "Tests not ported" for the client parts.
//!
//! ## Not ported
//!
//! - The `LOG`, `DVLOG` and `LOG_POLICY` calls of the C++ files.
//! - The Windows and macOS branches of `glic_settings_util_desktop.cc`
//!   (`_win` and `_mac` help suffixes). Only the ChromeOS (`_chromeos`) and
//!   Linux (`_linux`) suffixes are modelled, because the other systems are not
//!   built for this slice.
//!
//! ## Tests not ported
//!
//! - `DinoPrefsTest.TestingProfileRegistersDinoPrefs`: it needs `TestingProfile`
//!   (`chrome/test/base/testing_profile.cc`), which is in no slice, and a
//!   `PrefService` built on the registry. `PrefRegistrySyncable` of
//!   `components-prefs-s2` owns its registry and exposes only `registry()` as
//!   `&PrefRegistry`, while `PrefService::new` needs an `Rc<PrefRegistry>`.
//! - `ServiceWorkerStartupDeferralTest.FeatureDisabledDoesNotArmDeferral`: the
//!   feature gate is in `chrome/browser/extensions/chrome_extensions_browser_client.cc`
//!   (class `ChromeExtensionsBrowserClient`), which has no row in `INDEX.tsv`,
//!   so it is in no slice.
//! - The client-level parts of the `service_worker_startup_deferral` tests:
//!   `ArmServiceWorkerStartupDeferral` idempotence and re-arming after
//!   completion, the one-shot arm of `NonPositiveTimeoutDoesNotArmDeferral`,
//!   the arm-after-teardown check of `StartTearDownDisarmsDeferralWithoutNotifying`,
//!   and `StartTearDownDuringCallbackNotificationIsSafe`.
//!   They call `ChromeExtensionsBrowserClient` methods (`Arm`, `StartTearDown`,
//!   `RegisterOnServiceWorkerStartupDeferralComplete`,
//!   `MonitorFirstWebContentsPaintForStartupDeferral`) that are in no slice.
//!   The class-level behaviour they exercise is covered by
//!   `deferral_state_transitions_and_callbacks`, `non_positive_timeout_does_not_arm_deferral`,
//!   `negative_timeout_does_not_arm_deferral` and `dropping_deferral_disarms_it_without_notifying`.
//!
//! `glic_settings_util_unittest.cc` (`GetHelpCenterUrl`), `tasks_store_unittest.cc`,
//! `glic_conversation_util_unittest.cc`, `content_condition_unittest.cc`,
//! `dino_prefs_unittest.cc` (its first test), `geic_guest_url_unittest.cc`,
//! `geic_url_allowlist_unittest.cc`, `glic_drive_picker_account_util_unittest.cc`,
//! `project_card_sanitizer_unittest.cc` and `cache_encryption_provider_impl_unittest.cc`
//! are ported.
//!
//! ## Differences from the C++
//!
//! - `GetGeminiConversationId` returns `Option<&str>`.
//! - `CacheEncryptionProviderImpl::BindNewRemote` takes the
//!   `EncryptorToMojom` typemap. The mojom reply carries a data struct whose
//!   keys are shared memory, and `components-services-s1` keeps the keys of an
//!   `Encryptor` private, so the conversion is passed in, as in
//!   `services-network-s20`. The `OSCryptAsync` is shared as an `Rc`, and the
//!   class is used through an `Rc` so that its receivers can hold a `Weak`
//!   reference to it. The tests of the mojo path use an empty mojom encryptor
//!   from the typemap and count the conversions.
//! - `LookalikeUrlTabStorage` is stored as user data of the `WebContents`
//!   through `content_public_s3`, and its parameters sit in a `RefCell`.
//! - `TasksStore::new` reads the `MaxTasksCacheSize` parameter from the
//!   `FeatureList` it is given. The LRU cache has no mutable lookup, so a
//!   status update rebuilds the order of the entries.
//! - The dino prefs test reads the defaults of the registry, not the values of
//!   a `PrefService`, because a `PrefService` needs an `Rc` of the registry.
//! - `GetHelpCenterUrl` takes the value of "p" as text: a value that is not
//!   UTF-8 leaves the URL unchanged.
//! - The `Open*` functions take a [`glic_settings_util::GlicSettingsBrowser`]
//!   instead of a `Profile*`. The promo bubble always uses the arrow
//!   `kBottomRight` and the singleton tab mode, which the C++ sets too.
//! - `geic_guest_url` and `geic_url_allowlist` do not use RE2. Their patterns
//!   are hand-written matchers over the path and the host. The C++
//!   `GetGeminiAgentCidPathPattern` is [`geic_guest_url`]'s matcher of the
//!   `cid` path. The feature-setup tests of `geic_url_allowlist_unittest.cc`
//!   are ported without the `ScopedFeatureList`, because no function of this
//!   crate reads the features.
//! - `glic_drive_picker_account_util` takes a [`glic_drive_picker_account_util::IdentityManager`]
//!   trait instead of `signin::IdentityManager`. The `kAvoidAutoTriggerListAccountsOnStale`
//!   and `FailOnFeatureAccess` setups of its unittest are not modelled, because
//!   the fake never fetches the cookie jar by itself.

pub mod cache_encryption_provider_impl;
pub mod content_condition;
pub mod dino_prefs;
pub mod discovery_network_info;
pub mod geic_guest_url;
pub mod geic_url_allowlist;
pub mod glic_conversation_util;
pub mod glic_drive_picker_account_util;
pub mod glic_settings_util;
pub mod lookalike_url_tab_storage;
pub mod project_card_sanitizer;
pub mod service_worker_startup_deferral;
pub mod tasks_store;

#[cfg(test)]
mod cache_encryption_provider_impl_tests;
#[cfg(test)]
mod geic_guest_url_tests;
#[cfg(test)]
mod geic_url_allowlist_tests;
#[cfg(test)]
mod glic_drive_picker_account_util_tests;
#[cfg(test)]
mod project_card_sanitizer_tests;
#[cfg(test)]
mod service_worker_startup_deferral_tests;
