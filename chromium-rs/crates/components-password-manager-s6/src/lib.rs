// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files, for Linux and ChromeOS:
//!
//! - `components/password_manager/core/browser/password_reuse_detector.{h,cc}`
//! - `components/password_manager/core/browser/password_reuse_manager.h`
//! - `components/password_manager/core/browser/password_store/password_store_util.{h,cc}`
//! - `components/password_manager/core/browser/password_store/psl_matching_helper.{h,cc}`
//! - `components/password_manager/core/browser/sync/password_store_sync.{h,cc}`
//! - `components/password_manager/core/common/password_manager_util.{h,cc}`
//! - `components/policy/core/common/cloud/cloud_policy_util.{h,cc}`
//! - `components/policy/core/common/remote_commands/remote_command_job.{h,cc}`
//!
//! The modules have the names of the C++ files. Each has a `#[cfg(test)]` module
//! with the unit tests of its C++ file, where there is a C++ unit test.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ReverseStringLess::operator()` is defined in a `.cc` file that is not in
//!   this slice. Only the type is here.
//! - The `Windows`, `Android` and `Apple` parts are not ported: the Windows
//!   `GetBrowserDeviceIdentifierAsync`, the Android feature
//!   `kReportAndroidMachineName` and the iOS feature `kIOSReportMachineName`.
//!   The Windows branch of `GetNetworkName` (which skips the Wi-Fi query on
//!   Windows 11 24H2) is not ported either.
//! - The logging is not ported: `LOG_POLICY`, `VLOG_POLICY`, `LOG`, the
//!   `ToString` of a remote command is ported and used in no log line, and the
//!   log of the payload that is only enabled for debugging.
//! - The `DCHECK`s are `debug_assert!`s.
//! - `RemoteCommandJob::Status::STATUS_TYPE_SIZE` is the count of the statuses for
//!   the histograms, not a status, so it is not a variant.
//! - `signin::IdentityManager` and `PasswordManagerClient` are classes that no
//!   crate has. The header only passes them on, so the traits with these names
//!   have no methods, and the methods are not ported.
//! - The `base::ThreadChecker` of the remote command job. The job holds `Rc`s, so
//!   it is used on one thread only.
//!
//! ## Tests not ported
//!
//! - `cloud_policy_util_unittest.cc`: `GetMachineNameAndroidCustomDeviceNameSet`,
//!   `GetMachineNameAndroidEmptyDeviceNameFallsBackToModel` and
//!   `GetMachineNameAndroidFeatureDisabled` are compiled only for Android.
//!   `GetNetworkName_FeatureDisabledDoesNotQueryOnWin11_24H2` is compiled only for
//!   Windows.
//! - `password_manager_util_unittest.cc`, `IsLikelyOtp_True`: its first two
//!   assertions need the `kOneTimePwdRe` pattern matched by an ICU regular
//!   expression engine. The crate takes the engine as `RegexEngine`, and the test
//!   has none. The third assertion, on the autocomplete attribute, is ported.
//!   The tests `IsRendererRecognizedCredentialFormWith...` run with an engine that
//!   compiles no pattern. They pass without a regex match, and do not test the
//!   regular expressions.
//!
//! ## Differences from the C++
//!
//! - The public suffix list. The C++ uses the built-in list. The Rust functions
//!   take the URL functions (`deps`) and the list of public suffixes (`graph`), as
//!   `net_base_s1::registry_controlled_domain` does. The tests use a list of two
//!   rules, `com` and `org`, which is enough for their cases. They test the
//!   matching logic, not the list.
//! - The regular expressions. `IsRendererRecognizedCredentialForm` and
//!   `IsLikelyOtp` take the `RegexEngine` of `autofill_regexes`.
//! - `JoinPasswordStoreChanges` takes its input by value, because
//!   `PasswordStoreChange` holds a `StoredCredential`, which is not `Clone`. The
//!   C++ test that checks the input after the call is therefore not ported as
//!   written.
//! - `GetActionableErrorFromPasswordStores` takes the `StoreErrorSource` trait,
//!   which every `PasswordStoreInterface` implements. It has the one method that
//!   the function calls, so that the tests can use a stand-in.
//! - `IsMeaningfulNameOrId` uses `char::is_alphabetic`, which is the Unicode
//!   `Alphabetic` property. ICU's `u_isalpha` tests the letter categories. The two
//!   differ for some combining marks. Unpaired surrogates count as U+FFFD, which is
//!   not alphabetic.
//! - Linux functions read the host name, the OS release and the user name from
//!   `/proc` and `/etc/passwd`, since the crate uses std only. The architecture is
//!   `std::env::consts::ARCH`, the architecture the crate was built for. The C++
//!   reads the `uname` machine name instead, which differs on some architectures
//!   (for example, ARM reports `armv7l` in `uname` and `arm` here).
//!   `GetOSPlatform` is the constant "Linux" in every build of this crate. The C++
//!   returns "ChromeOS" or "ChromiumOS" on ChromeOS. The machine name keeps the C++ limit
//!   of `HOST_NAME_MAX` (64 bytes). A name of 64 bytes or more gives the empty
//!   string, since no NUL terminator fits in the buffer.
//! - ChromeOS: `GetDeviceName` and `GetOSUsername` have a ChromeOS version that
//!   takes the statistics provider and the session manager through
//!   `ChromeOsSystemState`. The Linux version is `get_device_name` and
//!   `get_os_username`.
//! - `GetNetworkName` takes the feature list and the Wi-Fi name function as
//!   parameters. `net::GetWifiSSID()` needs ioctl calls that std does not offer.
//! - `IsExtensionInstallPolicySupportedOnThisVersion` takes the major version of
//!   the browser as a parameter. `IsChromePolicyType` and `IsUserLevelPolicyType`
//!   use the Linux Chrome user policy type.
//! - `PasswordReuseDetector::CheckReuse` and `PasswordReuseManager::CheckReuse` take
//!   the consumer as `&mut dyn PasswordReuseDetectorConsumer<MatchingReusedCredential>`.
//! - The observers of `PasswordReuseManager` are passed as
//!   `&Rc<dyn PasswordReuseManagerObserver>`. The C++ passes raw pointers.
//! - `RemoteCommandJob` is a struct that holds a `RemoteCommandBehavior` trait
//!   object, which has the virtual functions. The callbacks of a run hold a `Weak`
//!   to the job's state and a run number. `Terminate` changes the run number, so a
//!   late callback does nothing, as the C++ `WeakPtr` invalidation does.
//!   `signed_command()` is public and returns a copy, because the behaviour does
//!   not see the job.
//! - `get_regex_for_psl_federated_matching` does not escape the dots of the
//!   registered domain, so a dot in the expression matches any character. The C++
//!   `GetRegexForPSLFederatedMatching` is the same.

pub mod cloud_policy_util;
pub mod password_manager_util;
pub mod password_reuse_detector;
pub mod password_reuse_manager;
pub mod password_store_sync;
pub mod password_store_util;
pub mod psl_matching_helper;
pub mod remote_command_job;
