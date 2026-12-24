// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial port of Chromium's device geolocation service in
//! `services/device/geolocation/`.
//!
//! Covered C++ files (the non-Mojo logic of the slice):
//!
//! - `position_cache.h`, `position_cache_impl.h`, `position_cache_impl.cc`
//!   → [`position_cache`]
//! - `wifi_data.h`, `wifi_data.cc` → [`wifi_data`]
//! - `wifi_data_provider.h`, `wifi_data_provider.cc` → [`wifi_data_provider`]
//! - `network_location_request.h`, `network_location_request.cc`
//!   → [`network_location_request`]
//! - `network_location_provider.h`, `network_location_provider.cc`
//!   → [`network_location_provider`]
//! - `public_ip_address_geolocator.h`, `public_ip_address_geolocator.cc`
//!   → [`public_ip_address_geolocator`]
//! - `public_ip_address_location_notifier.h`,
//!   `public_ip_address_location_notifier.cc`
//!   → [`public_ip_address_location_notifier`]
//! - `location_provider_manager.h`, `location_provider_manager.cc`
//!   → [`location_provider_manager`]
//!
//! The interface that the providers implement,
//! `services/device/public/cpp/geolocation/location_provider.h`, is in
//! [`location_provider`]. The Mojo structs, such as `mojom::Geoposition`, are
//! plain Rust types in [`types`]. The shared services (task queue and clock,
//! histograms) are in [`env`].
//!
//! The test helpers that the C++ tests use from other files are in
//! [`test_support`], under `cfg(test)` only.
//!
//! ## Not ported
//!
//! - `public_ip_address_geolocation_provider.h` and
//!   `public_ip_address_geolocation_provider.cc`. Each method either binds a
//!   Mojo receiver or creates a `PublicIpAddressGeolocator` on a Mojo
//!   `UniqueReceiverSet`. There is no logic of its own to port.
//! - The Mojo bindings of `mojom::Geolocation`, and the Mojo `ReportBadMessage`
//!   path. A bad message is passed to a callback instead (see
//!   [`public_ip_address_geolocator`]).
//! - Registering as a network change observer. The C++ classes add themselves
//!   to `NetworkChangeNotifier` or `NetworkConnectionTracker`. The caller in
//!   Rust forwards the events to `on_network_changed` or `on_connection_changed`.
//! - The network service: `SharedURLLoaderFactory`, `SimpleURLLoader`,
//!   `ResourceRequest`, and the `NetworkTrafficAnnotationTag`. The HTTP
//!   transfer is behind [`network_location_request::LocationTransport`]. The
//!   traffic annotation is not used.
//! - `WifiDataProviderHandle` (`wifi_data_provider_handle.cc`), the factory of
//!   handles, and the platform Wi-Fi providers. The handle is replaced by
//!   [`network_location_provider::WifiDataHandle`], which the caller creates.
//! - `WifiPollingPolicy` and its diagnostics. The manager does not fill the
//!   `wifi_polling_policy_diagnostics` field.
//! - `GeolocationSystemPermissionManager` and the Apple system source. The
//!   manager's `OnPermissionManagerShuttingDown` does nothing.
//! - The platform location providers (`NewSystemLocationProvider`, Android,
//!   Apple, Linux portal, Windows, ChromeOS, and the custom providers) and the
//!   fallback code that is specific to them. The caller supplies them through
//!   [`location_provider_manager::LocationProviderFactory`].
//! - `features::GetLocationProviderManagerMode()` and the default mode per
//!   platform. The caller passes the mode to
//!   [`location_provider_manager::LocationProviderManager::new`].
//! - `GEOLOCATION_LOG`, `VLOG`, `DVLOG`, `LOG` and `DLOG` output. Logging is
//!   not part of the behaviour that is ported.
//! - `ValidateGeoposition` from `public/cpp/geolocation/geoposition.cc` is
//!   outside this slice. A copy is in [`types::validate_geoposition`].
//! - `FakeLocationProvider`, `FakePositionCache`, `MockWifiDataProvider` and
//!   the URL loader fakes. These are outside this slice. The test doubles that
//!   the tests need are ported to [`test_support`] and to the test modules.
//!
//! ## Tests not ported
//!
//! - `location_provider_manager_unittest.cc`: `PlatformOnly`. It is built only
//!   on Windows, macOS and Android, and it uses the platform factory.
//! - `position_cache_impl_perftest.cc` is a performance test, which is not a
//!   unit test, and is not ported.
//! - `geolocation_provider_impl_unittest.cc`, `geolocation_impl_unittest.cc`,
//!   `core_location_provider_unittest.cc`, `location_provider_linux_portal_unittest.cc`
//!   and the `wifi_data_provider_*_unittest.cc` files test code that is outside
//!   this slice.
//!
//! The tests of the five unit test files in the slice that do not use Mojo are
//! ported to the test modules of the files they test:
//! `position_cache_impl_unittest.cc` ([`position_cache`]),
//! `network_location_provider_unittest.cc` ([`network_location_provider`]),
//! `public_ip_address_geolocator_unittest.cc`
//! ([`public_ip_address_geolocator`]),
//! `public_ip_address_location_notifier_unittest.cc`
//! ([`public_ip_address_location_notifier`]) and
//! `location_provider_manager_unittest.cc`
//! ([`location_provider_manager`]). The manager tests use a fake provider.
//!
//! ## Differences from the C++
//!
//! - Shared state. Components that a callback or a timer can reach hold their
//!   state in an `Rc<RefCell<...>>`. Timers and callbacks hold a `Weak`
//!   reference. No borrow is held while a caller's callback runs, so a
//!   callback can call back into the component.
//! - Callbacks. A `LocationProviderUpdateCallback` does not receive the
//!   provider pointer. The manager gives each provider a callback that knows
//!   which provider it is.
//! - `PositionCache::FindPosition` returns a copy of the position, not a
//!   pointer into the cache.
//! - Network transfers. A request is started with
//!   [`network_location_request::LocationTransport::post`], which returns a
//!   guard. Dropping the guard cancels the request, as resetting the
//!   `SimpleURLLoader` does. A completion from a replaced request is ignored.
//! - Timers are tasks on [`env::Env`]'s queue. Timers for the position cache
//!   are cancelled when their entry is removed, and when the cache is dropped.
//! - `WifiData::access_point_data` is a map keyed by MAC address. Inserting an
//!   access point with a MAC address that is already present keeps the old one,
//!   as `std::set::insert` does.
//! - The callbacks of `WifiDataProvider` are run in the order of their `Rc`
//!   address, which is not fixed. A callback that is removed before its turn is
//!   not run.
//! - `PublicIpAddressLocationNotifier` takes its callbacks out before it runs
//!   them, and drops the request first. A callback that asks again then gets a
//!   fresh request, or waits for a network change.
//! - The JSON is written and read with `chromium_base::value`. It does not
//!   accept Chromium's JSON parser extensions.
//! - The request URL escapes the API key with the RFC 3986 unreserved set. A
//!   space becomes `+`. Chromium's `EscapeQueryParamValue` may keep a few more
//!   characters unescaped.
//! - The origin in the technical error message is computed from the URL text.
//!   It keeps the scheme, the host, and a port that is not the default.
//! - An access point without a MAC address is skipped when the request is
//!   built.
//! - `NetworkLocationProvider::on_wifi_data_update` does nothing when there is
//!   no handle. C++ assumes a handle exists while the provider is started.
//! - UMA values are recorded through [`chromium_base::metrics::Histograms`],
//!   which takes `i64` samples. The bucket layouts of the C++ histograms
//!   (`UMA_HISTOGRAM_CUSTOM_COUNTS` with its min, max and bucket count, and
//!   `UmaHistogramCustomTimes`) are not carried over. The sample values are the
//!   same.
//! - `LocationProviderManager::initialize_provider` accepts a factory that returns
//!   no provider. It then reports that no provider is available.
//! - The manager's diagnostics return after the provider's own diagnostics, as
//!   the C++ `switch` does. The position cache and polling-policy fields are
//!   not filled.
//! - When the platform provider reports an error from inside one of its own
//!   calls, the fallback stops it after that call returns, not during it.

pub mod env;
pub mod location_provider;
pub mod location_provider_manager;
pub mod network_location_provider;
pub mod network_location_request;
pub mod position_cache;
pub mod public_ip_address_geolocator;
pub mod public_ip_address_location_notifier;
pub mod types;
pub mod wifi_data;
pub mod wifi_data_provider;

#[cfg(test)]
mod test_support;
