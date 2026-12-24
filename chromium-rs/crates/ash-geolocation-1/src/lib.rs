// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Device geolocation for the ChromeOS system services.
//!
//! This crate ports the C++ files of `chromeos/ash/components/geolocation`:
//!
//! - `cache_eviction_options.h` and `.cc`: [`cache_eviction_options`]
//! - `cached_location_provider.h` and `.cc`: [`cached_location_provider`]
//! - `geoposition.h` and `.cc`: [`geoposition`]
//! - `geoposition_context.h` and `.cc`: [`geoposition_context`]
//! - `live_location_provider.h` and `.cc`: [`live_location_provider`]
//! - `location_fetcher.h` and `.cc`: [`location_fetcher`]
//! - `location_provider.h` and `.cc`: [`location_provider`]
//! - `simple_geolocation_request.h` and `.cc`: [`simple_geolocation_request`]
//! - `simple_geolocation_request_test_monitor.h` and `.cc`: [`simple_geolocation_request_test_monitor`]
//! - `system_location_provider.h` and `.cc`: [`system_location_provider`]
//! - `test_utils.h` and `.cc`: `test_utils`, which exists only for the tests
//!
//! The C++ also needs files outside this slice. Those are small plain types
//! or traits here: [`network_util`] for the scan data, [`geolocation_handler`]
//! for the scan source, and [`location_fetcher::HttpTransport`] for the HTTP
//! calls. The caller supplies the implementations. The timers and the clock
//! come from [`chromium_base::task::TaskQueue`]. The histograms come from
//! [`chromium_base::metrics::Histograms`], one set per thread.
//!
//! ## Not ported
//!
//! - `system_location_provider.cc`: `Initialize`, `GetInstance` and
//!   `DestroyForTesting`. The C++ is a global singleton. The caller creates
//!   and owns the [`system_location_provider::SystemLocationProvider`].
//! - `system_location_provider.h`: `OnGeolocationResponse`. The C++ never
//!   calls it, since the response goes straight to the callback.
//! - `location_fetcher.cc`: the constructor that finds the network handler
//!   through `NetworkHandler::Get()`. The handler is always passed in.
//! - `location_fetcher.h` and `.cc`: `GetSharedURLLoaderFactoryForTesting` and
//!   `SetSharedUrlLoaderFactoryForTesting`. The transport is passed in.
//! - `simple_geolocation_request.cc`: the UMA record of
//!   `device::NetworkLocationRequestSource`. That enum lives outside this
//!   slice, so its value is not known here.
//! - `simple_geolocation_request.cc`: the lookup of the ChromeOS system
//!   geolocation API key (`google_apis::GetCrosSystemGeoAPIKey`). The key is
//!   passed in, and the key cache is not ported.
//! - `simple_geolocation_request.cc`: the `SimpleURLLoader` load flags,
//!   credentials mode and traffic annotation. They belong to the transport.
//! - `simple_geolocation_request.h`: `OnRequestCreated` of the test monitor.
//!   See the differences below.
//! - `cached_location_provider.cc`: the `NoDestructor` cache of the strategies
//!   under test. They are built on each call instead.
//!
//! ## Tests not ported
//!
//! - `system_location_provider_unittest.cc`: `SystemLocationProviderWirelessTest`
//!   (`WiFiExists`, `CellularExists`). These use the Shill manager fake and the
//!   `GeolocationHandlerImpl`, which are outside this slice.
//! - `system_location_provider_unittest.cc`: the API key test checks the
//!   URL that the key is added to. It passes the key in directly, instead of
//!   through the API key cache.
//!
//! Every other test of the four unit test files is ported, with the same inputs
//! and expected values. Tests whose C++ uses `HistogramTester` check the
//! counts with the same names. They do not check that no other histogram
//! starts with the same prefix.
//!
//! ## Differences from the C++
//!
//! - URLs are strings. [`url_util`] splits off the query and fragment, and
//!   gives the origin. Other `GURL` normalization is not done.
//! - JSON is parsed by the strict parser of chromium-base. Comments are
//!   removed first, as the Chromium extensions allow. Error messages do not
//!   repeat the Chromium parser's wording. The message starts with the same
//!   words.
//! - Histograms are a stub that keeps one number per sample. The
//!   cache eviction histograms record the lower bound of the bucket of the
//!   sample, since the stub keeps no buckets. Counts per bucket are the same.
//!   The UMA exact-linear histogram of request intervals clamps the sample to
//!   0..=24, which is the range of its buckets.
//! - The distance in meters is converted to `int` with `as`, which saturates.
//!   The C++ conversion is undefined for values out of range.
//! - Callbacks are boxed `FnOnce` values. A callback whose owner is gone is
//!   dropped and never runs, as a `WeakPtr`-bound callback does in C++.
//! - Timers are tasks on a [`chromium_base::task::TaskQueue`]. Stopping a
//!   timer cancels its task.
//! - Feature parameters come from a [`chromium_base::feature::FeatureList`]
//!   that is passed in, not from a global. The feature name
//!   `CachedLocationProvider` and its default are assumed. The parameter
//!   values are read as `"true"` and `"false"` for booleans.
//! - Places where the C++ uses `CHECK` or `NOTREACHED` return a neutral value
//!   instead of crashing. A cache entry without a context is not usable. A
//!   histogram name for a mismatched strategy and degree is not recorded. A
//!   duplicate observer is not added, and a missing one is not removed.
//! - `Geoposition` keeps the same sentinel values. Its `%f` output uses Rust
//!   formatting with six decimals, and it prints `nan` and `inf` as printf does.
//! - [`network_util`] has only the fields that this slice reads or sends.
//! - The test monitor has only `on_start`. The C++ calls `OnRequestCreated`
//!   from the destructor of the request. The destructor here has no handle to
//!   pass, and no test uses that call. So it is not ported.
//! - The request body is always written by the same JSON writer, so the C++
//!   fallback for a failed write is unreachable. It is not written here.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod cache_eviction_options;
pub mod cached_location_provider;
pub mod geolocation_handler;
pub mod geoposition;
pub mod geoposition_context;
pub mod live_location_provider;
pub mod location_fetcher;
pub mod location_provider;
pub mod metrics;
pub mod network_util;
pub mod simple_geolocation_request;
pub mod simple_geolocation_request_test_monitor;
pub mod system_location_provider;
pub mod url_util;

#[cfg(test)]
mod test_utils;
