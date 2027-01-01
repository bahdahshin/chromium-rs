// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the second slice of `google_apis/gaia` and of the files of
//! `device/vr`, `device/bluetooth/chromeos` and `device/gamepad` that are
//! listed with it.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `google_apis/gaia/oauth2_access_token_fetcher.h` and `.cc`: [`fetcher`].
//! - `google_apis/gaia/oauth2_access_token_fetcher_immediate_error.h` and
//!   `.cc`: [`fetcher_immediate_error`].
//! - `google_apis/gaia/oauth2_access_token_manager.h` and `.cc`:
//!   [`oauth2_access_token_manager`].
//! - `google_apis/classroom/classroom_api_material_response_types.h` and
//!   `.cc`: [`classroom_api_material_response_types`].
//! - `device/vr/util/sample_queue.h` and `.cc`: [`sample_queue`].
//! - `device/vr/util/sliding_average.h` and `.cc`: [`sliding_average`].
//! - `device/vr/public/cpp/xr_frame_sink_client.h` and `.cc`:
//!   [`xr_frame_sink_client`].
//! - `device/vr/public/cpp/vr_device_provider.h` and `.cc`:
//!   [`vr_device_provider`].
//! - `device/vr/public/mojom/vr_service_mojom_traits.h`:
//!   [`vr_service_mojom_traits`].
//! - `device/bluetooth/chromeos/bluetooth_connection_logger.h` and `.cc`:
//!   [`bluetooth_connection_logger`].
//! - `device/gamepad/gamepad_blocklist.h` and `.cc`: [`gamepad_blocklist`].
//!
//! ## Not ported
//!
//! - `google_apis/gaia/oauth2_access_token_fetcher_impl.cc` and the
//!   `GaiaAccessTokenFetcher` / `OAuth2MintAccessTokenFetcherAdapter` HTTP
//!   fetchers: not in this slice. The manager takes a fetcher through
//!   [`oauth2_access_token_manager::Delegate::create_access_token_fetcher`].
//! - `google_apis/gaia/oauth2_access_token_manager_test_util.*`: its helpers
//!   are rebuilt inside the tests.
//! - `device/gamepad/gamepad_id_list.cc`: not in this slice. Its table is
//!   copied into the tests of [`gamepad_blocklist`] only.
//! - The mojom types `VrDeviceProviderClient` / `XrFrameSinkClient` use
//!   (`RootCompositorFrameSinkParams`, `XRDeviceId`, `XRRuntime`,
//!   `WebContents`, the `device::mojom` data views) are not in the tree of
//!   this crate. They are associated types of the traits, or generic
//!   parameters.
//! - `device::mojom::*DataView` reads are modelled by the `PoseDataView`
//!   trait and the `IdTraits` / `RgbTupleF32Traits` / `PoseTraits` helpers of
//!   [`vr_service_mojom_traits`].
//! - The other-system (Windows, Apple, Android, Fuchsia) code paths: none in
//!   these files.
//!
//! ## Tests not ported
//!
//! Of the 30 `TEST_F`s of `google_apis/gaia/oauth2_access_token_manager_unittest.cc`,
//! 16 are ported in `oauth2_access_token_manager_tests`. The other 14 run the
//! real fetchers, which are not in this crate: `OAuth2MintAccessTokenFetcherAdapter`
//! (`google_apis/gaia/oauth2_mint_access_token_fetcher_adapter.cc`) and
//! `GaiaAccessTokenFetcher` (`google_apis/gaia/gaia_access_token_fetcher.cc`), over
//! `network::TestURLLoaderFactory`, or the real token service. Neither .cc file
//! has a row in `INDEX.tsv`. The tests are not ported:
//!
//! - `RecordsTokenServiceLatencyOnSuccess`,
//!   `RecordsTokenServiceLatencyOnFailure`,
//!   `RecordsTokenServiceLatencyPerAttempt`,
//!   `RecordsTokenServiceLatencyDuration`,
//!   `DoesNotRecordTokenServiceLatencyWhenTokenServiceCancels`: they need the
//!   real token service round trip.
//! - `DoesNotRecordNetworkLatencyForCacheHit`,
//!   `RecordsCumulativeNetworkLatencyOnFailure`,
//!   `RecordsCumulativeNetworkLatencyAcrossRetries`: they need the HTTP
//!   latency of the real fetcher.
//! - `RecordsCumulativeBackoffLatencyOnFailure`,
//!   `RecordsCumulativeBackoffLatencyAcrossRetries`,
//!   `DoesNotRecordBackoffLatencyForImmediateChallengeRetry`: they need the
//!   retry of the real fetcher, with its challenge.
//! - `RecordsChallengeSigningLatencyOnSuccess`,
//!   `RecordsCumulativeChallengeSigningLatencyOnFailure`,
//!   `DoesNotRecordChallengeSigningLatencyForCacheHit`: they need the token
//!   binding challenge of the real fetcher.
//!
//! The tests in `oauth2_access_token_manager_tests` that are not in the C++
//! file, `cached_token_is_used_and_expired_entry_is_dropped` and
//! `pending_requests_are_counted_and_joined`, cover the cache expiry and the
//! pending count with the fake fetcher.
//!
//! `fetcher_immediate_error` and the trait-only files have no C++ unit test.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded in the per-thread recorder of
//!   `chromium_base::metrics`, which [`histograms`] returns.
//! - The manager is a cloneable handle around `Rc` state. The traits
//!   (`Delegate`, `AccessTokenConsumer`, `DiagnosticsObserver`,
//!   `OAuth2AccessTokenFetcher`) take `&self` or `&mut self` as needed, so a
//!   callback can call back into the manager. No `RefCell` borrow is held
//!   while a delegate, observer or consumer runs.
//! - Requests and fetchers refer to each other through `Weak` pointers. The
//!   C++ `WeakPtr` and raw back-pointers are replaced by them.
//! - The task queue and the client credentials are passed to the manager
//!   instead of being read from globals.
//! - The maximum number of retries is per manager, set with
//!   `set_max_authorization_token_fetch_retries_for_testing`.
//! - Retry jitter uses the std `RandomState` hasher.
//! - `SampleQueue` uses wrapping arithmetic for the running sum. The C++ sum
//!   is signed `int64_t`, where overflow is undefined behaviour.

use chromium_base::metrics::Histograms;

pub mod bluetooth_connection_logger;
pub mod classroom_api_material_response_types;
pub mod fetcher;
pub mod fetcher_immediate_error;
pub mod gamepad_blocklist;
pub mod oauth2_access_token_manager;
pub mod sample_queue;
pub mod sliding_average;
pub mod vr_device_provider;
pub mod vr_service_mojom_traits;
pub mod xr_frame_sink_client;

thread_local! {
    /// The histograms that this thread records. The clones share the same
    /// samples.
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms recorded by the code of this crate on the calling thread.
/// `UmaHistogram*` of the C++ stands for [`Histograms::record`].
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

#[cfg(test)]
mod oauth2_access_token_manager_tests;
