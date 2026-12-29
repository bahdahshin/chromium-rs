// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the files of `components/policy/core` (the browser, common and cloud
//! policy code) in this slice.
//!
//! ## Files ported
//!
//! - `components/policy/core/browser/configuration_policy_handler_parameters.h`
//! - `components/policy/core/browser/developer_tools_availability.h`
//! - `components/policy/core/browser/signin/profile_separation_policies.h` and `.cc`
//! - `components/policy/core/browser/url_list/url_list_policy_pref_names.h`
//! - `components/policy/core/browser/webui/policy_webui_constants.h` and `.cc`
//! - `components/policy/core/browser/webui/statistics_collector.h` and `.cc`
//! - `components/policy/core/common/cloud/chrome_browser_cloud_management_metrics.h`
//! - `components/policy/core/common/cloud/client_data_delegate.h`
//! - `components/policy/core/common/cloud/cloud_policy_client_proto_types.h` and `.cc`
//! - `components/policy/core/common/cloud/cloud_policy_constants.h` and `.cc`
//! - `components/policy/core/common/cloud/cloud_policy_client_types.h` and `.cc`
//! - `components/policy/core/common/cloud/cloud_policy_refresh_scheduler_observer.h`
//! - `components/policy/core/common/cloud/component_cloud_policy_service_observer.h`
//! - `components/policy/core/common/cloud/dm_auth.h` and `.cc`
//! - `components/policy/core/common/cloud/dm_token.h` and `.cc`
//! - `components/policy/core/common/cloud/enterprise_metrics.h`
//! - `components/policy/core/common/cloud/network_name_cache.h` and `.cc`
//! - `components/policy/core/common/cloud/policy_invalidation_scope.h`
//! - `components/policy/core/common/cloud/policy_value_validator.h`
//! - `components/policy/core/common/cloud/signing_service.h`
//! - `components/policy/core/common/json_schema_constants.h` and `.cc`
//! - `components/policy/core/common/policy_namespace.h` and `.cc`
//! - `components/policy/core/common/policy_paths.h` and `.cc`
//! - `components/policy/core/common/policy_switches.h` and `.cc`
//! - `components/policy/core/common/proxy_settings_constants.h` and `.cc`
//! - `components/policy/core/common/remote_commands/remote_commands_factory.h` and `.cc`
//! - `components/policy/core/common/remote_commands/remote_commands_fetch_reason.h`
//! - `components/policy/core/common/values_util.h` and `.cc`
//!
//! Each C++ file pair has a module with the same name, in one flat folder.
//!
//! ## Not ported
//!
//! - `kForceDeviceOwnership` in `policy_switches`: only built for Android.
//! - `NetworkNameCache::NetworkNameCache(PassKey<BrowserPolicyConnector>)`: the
//!   C++ uses `net::GetWifiSSID()`, which is not in `net-base-s5`. Its Rust
//!   version is `new_with_wifi_ssid`, and the caller supplies the query. The
//!   `PassKey` is not needed, since only the caller decides who creates it.
//! - The Android and iOS branches of `GetChromeUserPolicyType()` are not built.
//!   Here the platform is an argument, so the Android and iOS values are
//!   returned when asked for.
//!
//! ## Tests not ported
//!
//! - `values_util_unittest.cc`: the items of type BINARY in `SkipInvalidItem` and
//!   `InvalidValues`. `chromium_base::value::Value` has no binary type, so those
//!   items are left out. The other items and expected values are the same.
//!
//! All other C++ tests are ported, including the 14 of `network_name_cache_unittest.cc`.
//! Those tests use threads, a real clock and `NetworkChangeNotifier`. The port
//! runs them on a deterministic background sequence and a `TaskQueue`, and it
//! calls the network change observer directly.
//!
//! ## Differences from the C++
//!
//! - `NetworkNameCache` runs the Wi-Fi query on the [`BackgroundSequence`] that the
//!   caller supplies, and delivers the reply to the owner's `TaskQueue`. The
//!   query type is not `Send`, so this trait cannot run queries on another
//!   thread as it is. The timeout timer is a delayed task on the `TaskQueue`, and
//!   the clock is the queue's clock.
//! - `NetworkNameCache` is an `Rc`-based object, and callbacks are boxed `FnOnce`.
//! - `Histograms` keeps the raw samples. The buckets of
//!   `UmaHistogramCustomCounts` are not applied.
//! - `PolicyValueHash` and `PolicyNamespaceHash` use the standard library hasher
//!   for strings and namespaces, so their values differ from the C++.
//!   Only equal and unequal hashes are relied on.
//! - `ALLOW_FAKE_DMSERVER` is `false`, the setting for official builds. The build
//!   flag is not in this crate.
//! - `POLICY_PATH` is the Chromium one. The branding flags are not in this crate,
//!   so [`policy_paths::policy_path`] takes the [`policy_paths::Branding`] as an
//!   argument, and returns the value of each branding.
//! - `GetChromeUserPolicyType()` takes a `BuildPlatform` argument, instead of
//!   choosing the value at build time.
//! - `ExtensionsProvider` is shared with `Rc`, instead of the C++ `raw_ref`.
//! - `PolicyDomain` defaults to `Chrome`. The C++ default constructor leaves it
//!   uninitialized.
//! - `DMAuth` is not `Clone`, as in the C++, and `clone_auth` makes the copy
//!   explicit.
//! - A `DCHECK` is a `debug_assert!`. The `CHECK` in
//!   `PolicyTypeToFetch::with_extensions_provider` is an `assert!`, with a
//!   `# Panics` note.
//! - Scheduler, service and remote commands types are not in this crate. The
//!   observers and factories take them as parameters or associated types.
//! - `ProfileSeparationPolicies` keeps the integers that the policies hold, not
//!   the enum values.

pub mod chrome_browser_cloud_management_metrics;
pub mod client_data_delegate;
pub mod cloud_policy_client_proto_types;
pub mod cloud_policy_client_types;
pub mod cloud_policy_constants;
pub mod cloud_policy_refresh_scheduler_observer;
pub mod component_cloud_policy_service_observer;
pub mod configuration_policy_handler_parameters;
pub mod developer_tools_availability;
pub mod dm_auth;
pub mod dm_token;
pub mod enterprise_metrics;
pub mod json_schema_constants;
pub mod network_name_cache;
pub mod policy_invalidation_scope;
pub mod policy_namespace;
pub mod policy_paths;
pub mod policy_switches;
pub mod policy_value_validator;
pub mod policy_webui_constants;
pub mod profile_separation_policies;
pub mod proxy_settings_constants;
pub mod remote_commands_factory;
pub mod remote_commands_fetch_reason;
pub mod signing_service;
pub mod statistics_collector;
pub mod url_list_policy_pref_names;
pub mod values_util;
