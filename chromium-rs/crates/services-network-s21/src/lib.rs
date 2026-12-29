// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice 21 of `services/network` and of the other files that it
//! lists: the restricted cookie manager, UKM and trace helpers, WebNN and viz
//! mojom traits, remoting host helpers, and one generated D-Bus interface.
//!
//! The slice is NOT complete. The restricted cookie manager is ported except
//! for the functions listed under "Not ported". Most of its unit tests are not
//! ported (see below). The tests of `install_receiver`, of the cookie access
//! set and of the shared version are in this crate.
//! `PORTED.tsv` says which rows are missing.
//!
//! ## State
//!
//! This crate has not been accepted, because 65 of the 72 C++ tests of the
//! restricted cookie manager are not ported, and the class has not been
//! compared with the C++.
//!
//! ## C++ files covered
//!
//! - `services/metrics/ukm_recorder_interface.{h,cc}`: [`ukm_recorder_interface`].
//! - `services/viz/public/cpp/compositing/vertical_scroll_direction_mojom_traits.h`:
//!   [`vertical_scroll_direction_mojom_traits`].
//! - `services/webnn/public/mojom/package_version_mojom_traits.h`:
//!   [`package_version_mojom_traits`].
//! - `services/webnn/public/mojom/tensor_usage_mojom_traits.h`: [`tensor_usage_mojom_traits`].
//! - `services/tracing/public/cpp/trace_json_event_parser.{h,cc}`: [`trace_json_event_parser`].
//! - `remoting/base/ecdh_key_exchange.{h,cc}`: [`ecdh_key_exchange`].
//! - `remoting/base/vlog_net_log.{h,cc}`: [`vlog_net_log`].
//! - `remoting/host/audio_volume_filter.{h,cc}`: [`audio_volume_filter`].
//! - `remoting/host/crash/crashpad_db_tool.cc`: [`crashpad_db_tool`].
//! - `remoting/host/linux/dbus_interfaces/org_freedesktop_systemd1_Manager.h`:
//!   [`org_freedesktop_systemd1_manager`].
//! - `services/network/restricted_cookie_manager.{h,cc}`: [`restricted_cookie_manager`],
//!   without the functions listed under "Not ported".
//!
//! ## Not ported
//!
//! - `services/network/restricted_cookie_manager.{h,cc}`:
//!   - `GetCookiesString` through the mojo interface: its callback gets `None`
//!     where the C++ one gets the shared memory region. The generated
//!     `ReadOnlySharedMemoryRegion` of `chromium-mojom` holds only a
//!     `bindings::Handle`, and this crate has no conversion from its
//!     `ReadOnlyVersionRegion` to such a handle, so the mojo method cannot
//!     return the region. The region itself is returned by
//!     [`restricted_cookie_manager::RestrictedCookieManagerInner::get_and_prepare_shared_memory_region`]
//!     and by `get_cookies_string_with_region`, as a
//!     [`shared_memory_version::ReadOnlyVersionRegion`].
//!   - `CookieAccesses` is a `Vec` kept in the order of `RefUniqueKey()`, and
//!     searched by binary search with
//!     [`restricted_cookie_manager::cookie_with_access_result_cmp_key`] and
//!     [`restricted_cookie_manager::cookie_key_cmp_with_access_result`], as the
//!     C++ `std::set` is. The one-argument comparison
//!     [`restricted_cookie_manager::cookie_with_access_result_less`] has no
//!     environment, so it compares name, domain and path only; the set does not
//!     use it.
//! - `remoting/host/crash/crashpad_db_tool.cc`, `main`. The C++ `main` is
//!   ported as [`crashpad_db_tool::crashpad_db_tool_main`], which takes the
//!   platform, the Crashpad library and the output streams. The binary's own
//!   `fn main` is outside the library and calls it.
//!
//! ## Tests not ported
//!
//! - `services/network/restricted_cookie_manager_unittest.cc`: 7 of the 72 tests
//!   are ported, each for the four parameter sets of the C++ instantiation:
//!   `GetAllForUrlEmptyFilter`, `GetAllForUrlEqualsMatch`,
//!   `GetAllForUrlStartsWithMatch`, `GetAllForUrlHttpOnly`,
//!   `GetAllForUrlFromWrongOrigin`, `GetAllForUrlFromOpaqueOrigin` and
//!   `GetAllForUrlFromMismatchingIsolationInfoFrameOrigin`. They are in
//!   `restricted_cookie_manager_unittest.rs`, which has a fake cookie store
//!   (`FakeCookieStore`) that stands in for `net::CookieMonster`. The fake stores
//!   the cookies and checks them with the set and inclusion rules of
//!   `net-cookies-s1`. It has no change notifications and no deletion by
//!   predicate. The other 65 tests are not ported yet, and this crate is not
//!   complete until they are: the 69 tests of `RestrictedCookieManagerTest` and
//!   the 3 of `RestrictedCookieManagerInstallReceiverTest`. The open names are:
//!   `RestrictedCookieManagerTest.CookieVersion`, `RestrictedCookieManagerTest.GetAllForUrlBlankFilter`, `RestrictedCookieManagerTest.GetAllForUrlEqualsMatch_WithStorageAccess`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_RejectsGetAllForUrl`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_RejectsGetCookiesString`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_RejectsSetCanonicalCookie`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_RejectsSetCookieFromString`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_RejectsAddChangeListener`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_RejectsCookiesEnabledFor`, `RestrictedCookieManagerTest.StorageAccessNotPotentiallyAllowed_FeatureDisabledAllowsAccess`, `RestrictedCookieManagerTest.StripsStorageAccessGrantEligibleOverride`, `RestrictedCookieManagerTest.GetAllForUrlSkipAccessNotification`, `RestrictedCookieManagerTest.GetAllForUrlCantSkipAccessNotificationForTooManyCookies`, `RestrictedCookieManagerTest.GetCookiesStringFromWrongOrigin`, `RestrictedCookieManagerTest.GetCookiesStringFromOpaqueOrigin`, `RestrictedCookieManagerTest.GetAllAdTagged`, `RestrictedCookieManagerTest.SetCookieAdTagged`, `RestrictedCookieManagerTest.GetAllForUrlPolicy`, `RestrictedCookieManagerTest.FilteredCookieAccessEvents`, `RestrictedCookieManagerTest.GetAllForUrlPolicyWarnActual`, `RestrictedCookieManagerTest.SetCanonicalCookie`, `RestrictedCookieManagerTest.SetCanonicalCookie_WithStorageAccess`, `RestrictedCookieManagerTest.SetCanonicalCookieHttpOnly`, `RestrictedCookieManagerTest.SetCookieFromString`, `RestrictedCookieManagerTest.SetCookieFromStringCrossOrigin`, `RestrictedCookieManagerTest.SetCanonicalCookieFromWrongOrigin`, `RestrictedCookieManagerTest.SetCookieFromStringWithMismatchingDomain`, `RestrictedCookieManagerTest.SetCookieFromStringWithPublicSuffixDomain`, `RestrictedCookieManagerTest.SetCookieFromStringWithNonStandardSchemeUppercaseHost`, `RestrictedCookieManagerTest.SetCookieFromStringWithNonStandardSchemeUppercaseHost_UnrelatedErrorRecorded`, `RestrictedCookieManagerTest.SetCanonicalCookieFromOpaqueOrigin`, `RestrictedCookieManagerTest.SetCanonicalCookieWithMismatchingDomain`, `RestrictedCookieManagerTest.SetCanonicalCookieWithPublicSuffixDomain`, `RestrictedCookieManagerTest.SetCanonicalCookieFromPublicSuffixOrigin`, `RestrictedCookieManagerTest.SetCanonicalCookieWithInvalidDomain`, `RestrictedCookieManagerTest.SetCanonicalCookieFromIpAddressOrigin`, `RestrictedCookieManagerTest.SetCanonicalCookieRejectEmptyNameAmbiguous`, `RestrictedCookieManagerTest.SetCookieFromStringRejectEmptyNameAmbiguous`, `RestrictedCookieManagerTest.SetCookieFromStringWrongOrigin`, `RestrictedCookieManagerTest.SetCookieFromStringInvalidCookieAndWrongOrigin`, `RestrictedCookieManagerTest.SetCookieFromStringInvalidCookieAndWrongOriginNoObserver`, `RestrictedCookieManagerTest.PreferBoundCookieContextForScriptGet`, `RestrictedCookieManagerTest.PreferBoundCookieContextForScriptSet`, `RestrictedCookieManagerTest.PreferBoundCookieContextForCookieStoreSet`, `RestrictedCookieManagerTest.PreferBoundCookieContextForCookiesEnabledFor`, `RestrictedCookieManagerTest.PreferBoundCookieContextForTopFrameOrigin`, `RestrictedCookieManagerTest.PreferBoundCookieContextForChangeListener`, `RestrictedCookieManagerTest.SetCanonicalCookiePolicy`, `RestrictedCookieManagerTest.SetCanonicalCookiePolicyWarnActual`, `RestrictedCookieManagerTest.CookiesEnabledFor`, `RestrictedCookieManagerTest.CookiesEnabledFor_WithStorageAccess`, `RestrictedCookieManagerTest.SameSiteCookiesSpecialScheme`, `RestrictedCookieManagerTest.ChangeDispatch`, `RestrictedCookieManagerTest.ChangeSettings`, `RestrictedCookieManagerTest.AddChangeListenerFromWrongOrigin`, `RestrictedCookieManagerTest.AddChangeListenerFromOpaqueOrigin`, `RestrictedCookieManagerTest.ChangeNotificationIncludesAccessSemantics`, `RestrictedCookieManagerTest.NoChangeNotificationForNonlegacyCookie`, `RestrictedCookieManagerTest.PartitionedCookies`, `RestrictedCookieManagerTest.PartitionKeyFromScript`, `RestrictedCookieManagerTest.PartitionKeyWithNonce_SetUnpartitionedCookie`, `RestrictedCookieManagerTest.PartitionKeyWithNonce_SetPartitionedCookie`, `RestrictedCookieManagerInstallReceiverTest.BindsToHighPriorityTaskRunnerWhenFeatureEnabled`, `RestrictedCookieManagerInstallReceiverTest.UsesDefaultTaskRunnerWhenFeatureDisabled`, `RestrictedCookieManagerInstallReceiverTest.FallsBackToDefaultWithoutNetTaskScheduler`.
//!   The earlier open failure of `GetAllForUrlFromMismatchingIsolationInfoFrameOrigin`
//!   was in the test fixture, not in the manager: the fixture's sync helper passed
//!   the devtools third-party override as `force_disable_third_party_cookies`,
//!   where the C++ helper leaves it at its default of false. The test is ported now.
//! - `services/tracing/public/cpp/trace_json_event_parser_unittest.cc`:
//!   `ParsesRealPerfettoExportJsonOutput`. It runs Perfetto's trace processor
//!   and `ExportJson`, which are third-party code that no crate has. The Rust
//!   test `parses_exported_events_in_any_chunk_size` uses a fixture written by
//!   hand, with the same kind of events: a thread name, a name with a quote and
//!   a newline, and a debug annotation with braces. It checks the same chunk
//!   parity, at one byte and at the whole text.
//!
//! `mojo/public/cpp/base/shared_memory_version_unittest.cc` (not in this slice,
//! its class is [`shared_memory_version`]): its four tests are ported in
//! `shared_memory_version::tests`. `SetVersion` has no C++ test; its two tests
//! there are written from the C++ code.
//!
//! The other tests of the C++ files are ported under the same names in
//! snake case: the seven `EcdhKeyExchangeTest` tests of
//! `remoting/base/ecdh_key_exchange_unittest.cc`, the six
//! `TraceJsonEventParserTest` tests except the Perfetto one, and the five
//! `AudioVolumeFilterTest` tests. The ECDH tests run a fake P-384 key library
//! (Diffie-Hellman in a 61-bit group, with an HMAC-based AEAD), so they check the
//! exchange and the crypter logic, not the curve.
//!
//! The C++ `ukm_recorder_interface`, `vlog_net_log`, `tensor_usage` and
//! `package_version` mojom traits have no unit tests. The tests of
//! `vlog_net_log`, `tensor_usage` and `package_version` were written from
//! reading the C++. `ukm_recorder_interface` has none. The
//! `org_freedesktop_systemd1_manager` test checks the constants against the
//! header.
//!
//! ## Differences from the C++
//!
//! - `LOG(WARNING)`, `LOG(ERROR)` and `VLOG` are not written, except the
//!   `VLOG(4)` output of `vlog_net_log`, which goes to a caller's sink.
//! - The trace parser reads bytes. Invalid UTF-8 becomes U+FFFD, as with
//!   `JSON_REPLACE_INVALID_CHARACTERS`. `chromium_base::value` has no option for
//!   that and no option for unpaired surrogates, so the parser rewrites lone
//!   surrogate escapes to `\uFFFD` before it reads the text.
//! - `EcdhKeyExchange` is generic over the key library (`crypto_s2`'s
//!   `KeyLibrary`) and takes the AEAD library and the HKDF primitives as
//!   arguments. The nonce comes from the `SecureRandom` the caller passes.
//!   `AesGcmCrypter` borrows the AEAD library.
//! - `UkmRecorderInterface` holds a `Weak` recorder, where the C++ holds a raw
//!   pointer. `create` returns the `Receiver`, which the caller keeps, where the
//!   C++ `MakeSelfOwnedReceiver` keeps the object itself.
//! - `AudioVolumeFilter` is generic over an `AudioLevelSource`, where the C++
//!   class has a virtual `GetAudioLevel`. The product of a sample and the level
//!   wraps, and the result is truncated to 16 bits.
//! - `RemotingCrashpadDatabaseTool` writes to a `ToolOutput`, where the C++
//!   writes to `std::cout` and `std::cerr`.
//! - The mojom data view of `ep_package_info` (`PackageVersionDataView`) is not
//!   in `chromium-mojom`. It is the trait `PackageVersionDataView` here.
//! - `EcdhKeyExchange::PublicKeyBase64` is `public_key_base64`, and
//!   `public_key_bytes` is a method.
//! - The shared memory version (`mojo::SharedMemoryVersionController`) is
//!   [`shared_memory_version`]. Its region is a value that shares the state with
//!   the controller, not a mapped memory object. Allocation does not fail, so the
//!   C++ fallback to `kInvalidVersion` does not exist here.
//! - The restricted cookie manager is a [`restricted_cookie_manager::RestrictedCookieManager`]
//!   that derefs to [`restricted_cookie_manager::RestrictedCookieManagerInner`],
//!   which holds the methods. The cookie store is `Rc<RefCell<dyn RcmCookieStore>>`.
//!   The 100 ms batching and the expiry of the shared version are run by the
//!   caller (`flush_cookie_access_notifications`, `run_shared_memory_invalidation_timer`).
//!   The UMA samples are recorded under the C++ names, each gated by a
//!   subsampling draw at `HISTOGRAM_SAMPLE_PROBABILITY`. The draw is the std
//!   hash seed, not `base::ShouldRecordSubsampledMetric`'s shared sampler. The
//!   C++ bucket limits are not kept: `chromium_base::metrics::Histograms`
//!   stores the samples only. Durations are microseconds from `std::time::Instant`.
//!   Bad messages are returned by `take_bad_messages`. The current time has
//!   microsecond precision. IDNA is not available (see `NoIdna`): ICU's UTS 46
//!   tables are not in the source tree, so a host that must be converted is
//!   rejected, and a non-ASCII host is not converted.

pub mod audio_volume_filter;
pub mod crashpad_db_tool;
pub mod ecdh_key_exchange;
pub mod org_freedesktop_systemd1_manager;
pub mod package_version_mojom_traits;
pub mod restricted_cookie_manager;
#[cfg(test)]
mod restricted_cookie_manager_unittest;
pub mod shared_memory_version;
pub mod tensor_usage_mojom_traits;
pub mod trace_json_event_parser;
pub mod ukm_recorder_interface;
pub mod vertical_scroll_direction_mojom_traits;
pub mod vlog_net_log;
