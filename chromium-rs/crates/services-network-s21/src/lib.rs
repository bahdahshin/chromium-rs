// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice 21 of `services/network` and of the other files that it
//! lists: the restricted cookie manager, UKM and trace helpers, WebNN and viz
//! mojom traits, remoting host helpers, and one generated D-Bus interface.
//!
//! The slice is NOT complete. The restricted cookie manager is ported in full,
//! with its unit tests except for two of the three
//! `RestrictedCookieManagerInstallReceiverTest` tests (see "Tests not ported").
//! The trace parser test that runs Perfetto is only partly ported. `PORTED.tsv`
//! says which rows are missing.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `remoting/host/crash/crashpad_db_tool.cc`, `main`. The C++ `main` is
//!   ported as [`crashpad_db_tool::crashpad_db_tool_main`], which takes the
//!   platform, the Crashpad library and the output streams. The binary's own
//!   `fn main` is outside the library and calls it.
//!
//! ## Tests not ported
//!
//! - `services/network/restricted_cookie_manager_unittest.cc`: all 69
//!   `RestrictedCookieManagerTest` tests are ported, each for the four parameter
//!   sets of the C++ instantiation, and one of the three
//!   `RestrictedCookieManagerInstallReceiverTest` tests. The ported tests are in
//!   `restricted_cookie_manager_unittest.rs` and its `part_*` modules. They use a
//!   fake cookie store (`FakeCookieStore`) that stands in for `net::CookieMonster`.
//!   The fake stores the cookies, checks them with the rules of `net-cookies-s1`,
//!   and dispatches the changes through `net-cert-s6`'s
//!   `CookieMonsterChangeDispatcher`. It deletes by deletion info and by predicate,
//!   and it leaves a cookie in an unpartitioned read only if the collection of
//!   keys allows unpartitioned access. The change listeners are synchronous, so
//!   the C++ `WaitForChange()` is a flush of the queued notifications. The
//!   fixture rebuilds the manager when the settings change, and it hands the
//!   access cache of the old manager to the new one.
//!   The two `RestrictedCookieManagerInstallReceiverTest` tests that are not
//!   ported are:
//!   - `BindsToHighPriorityTaskRunnerWhenFeatureEnabled`. The C++ binds the
//!     receiver to the highest-priority net task runner (`net::GetTaskRunner`).
//!     The mojo pipe of `chromium-mojom` keeps the one task queue it was created
//!     with, so the receiver cannot move to another queue. The test needs a pipe
//!     whose receiver side is bound to a queue given at bind time. That is a
//!     change to `chromium-mojom`, not to this crate.
//!   - `UsesDefaultTaskRunnerWhenFeatureDisabled`. In the pipe of
//!     `chromium-mojom`, binding the receiver checks whether the remote is closed,
//!     and that check runs in the first queued slot. So the disconnect handler
//!     runs before a default-priority task that was posted earlier, where the C++
//!     runs it after. The test needs that check to run only when the remote closes.
//!     That is a change to `chromium-mojom`, not to this crate.
//!
//!   The ported one is `falls_back_to_default_without_net_task_scheduler`.
//!
//! - `services/tracing/public/cpp/trace_json_event_parser_unittest.cc`:
//!   `ParsesRealPerfettoExportJsonOutput`. The C++ test builds a trace with the
//!   Perfetto protos, runs the Perfetto trace processor and `ExportJson`. Perfetto
//!   is not in the source tree, so those steps are not ported. The Rust test
//!   `parses_exported_events_in_any_chunk_size` runs the rest of the C++ test: the
//!   reference parse of the export, the three event checks, and the chunk parity
//!   at one byte and at the whole text. The export it parses is a fixture written
//!   from the C++ expectations, not the output of Perfetto.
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
//! - `install_receiver` binds the receiver to the queue of the pending receiver.
//!   It does not read `kBindRestrictedCookieManagerToHighPriorityTaskRunner`, so
//!   the feature has no effect here (see the tests above).
//! - The access cache holds `kCookieAccessCacheSize` entries (100 by default)
//!   while `kIncreaseCookieAccessCacheSize` is on, read from the feature list of
//!   the cookie settings. Otherwise it holds 32.
//! - `AddChangeListener` asks the cookie access delegate whether the URL is
//!   trustworthy once, when the listener is added. The C++ asks at each change.
//! - The region of `GetCookiesString` is kept in a per-thread table in
//!   [`shared_memory_version`], and the mojo callback gets its handle number.
//!   `region_from_handle` takes the region out of the table, so the receiver of
//!   the handle calls it once.
//! - `bound_top_frame_origin` gives the opaque origin when the isolation info has
//!   no top frame origin.
//! - `CookieAccesses` is a `Vec` kept in the order of `RefUniqueKey()`, and
//!   searched by binary search with
//!   [`restricted_cookie_manager::cookie_with_access_result_cmp_key`] and
//!   [`restricted_cookie_manager::cookie_key_cmp_with_access_result`], as the C++
//!   `std::set` is. The one-argument comparison
//!   [`restricted_cookie_manager::cookie_with_access_result_less`] has no
//!   environment, so it compares name, domain and path only; the set does not
//!   use it.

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
