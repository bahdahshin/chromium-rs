// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the shared alternative service files of `net/http`:
//! `alternative_service.h`/`.cc`, `broken_alternative_services.h`/`.cc` and
//! `http_server_properties.h`/`.cc`.
//!
//! ## State
//!
//! Every function was compared with the C++.
//!
//! ## Not ported
//!
//! - `HttpServerPropertiesManager` (`net/http/http_server_properties_manager.h`)
//!   is not ported. The crate only has the trait
//!   [`http_server_properties::HttpServerPropertiesManager`], which the owner
//!   implements. The prefs loading that calls `OnPrefsLoaded` is the owner's job.
//! - The pref delegate, [`http_server_properties::PrefDelegate`], is only a
//!   trait. No prefs are read or written here.
//! - `DefaultSupportedQuicVersions()` is in `net-cert-s1`. The caller passes
//!   its versions to `HttpServerProperties::new`.
//! - `quic::QuicBandwidth` is not in the quiche crate of this tree. A small
//!   stand-in, `http_server_properties::QuicBandwidth`, holds bits per second.
//! - The `DLOG` messages of `http_server_properties.cc` are not written.
//!
//! ## Tests not ported
//!
//! None of the unit tests of `alternative_service_unittest.cc`,
//! `broken_alternative_services_unittest.cc` and
//! `http_server_properties_unittest.cc` are left out. Each C++ test has a Rust
//! test with the same name in snake case, in the module of the same name:
//! 11, 28 and 77 tests. The C++ fixtures pass a null pref delegate, so none of
//! them needs a pref delegate or a manager.
//!
//! ## Differences from the C++
//!
//! - Port checks come from `net_http_s8::port_util`: `IsPortAllowedForScheme`
//!   takes the `FeatureList` and the `Histograms` as arguments. The
//!   `PortRestrictions` trait of the first port is gone.
//! - The usage value of `Net.AlternateProtocolUsage` is
//!   `AlternateProtocolUsage::MappingMissing` from `net-http-s4`, as an `i64`.
//! - `base::LRUCache` is the private `lru_cache` module, without the memory
//!   consumer.
//! - Time is passed in. `HttpServerProperties` takes `now` (a `Time`) and
//!   `now_ticks` (a `TimeTicks`) instead of reading clocks, and keeps a clone of
//!   the `FeatureList` it was built with.
//! - Timers are not in this crate. `broken_alternative_services` reports the
//!   expiration timer as `expiration_timer_due()` and is fired by
//!   `on_expiration_timer_fired()`. The prefs timer of `HttpServerProperties` is
//!   reported by `prefs_update_due()` and fired by `on_prefs_update_timer_fired()`.
//!   The owner of `HttpServerProperties` must fire the first one with
//!   `fire_broken_alternative_services_timer`.
//! - `base::flat_map` is a `BTreeMap`. Iterators are keys.
//! - `WildcardAlternativeServiceKey` is an owned struct with `as_ref()`, which
//!   returns the borrowed `WildcardAlternativeServiceKeyRef`.
//! - Callbacks of `Clear` and `FlushWritePropertiesForTesting` are returned
//!   or passed to the manager, instead of posted to a task runner.
//! - `Histograms` is passed to `HttpServerProperties::new`.

pub mod alternative_service;
pub mod broken_alternative_services;
pub mod http_server_properties;
mod lru_cache;

#[cfg(test)]
mod broken_alternative_services_unittest;

#[cfg(test)]
mod alternative_service_unittest;

#[cfg(test)]
mod http_server_properties_unittest;
