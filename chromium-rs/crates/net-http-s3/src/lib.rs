// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the shared alternative service files of `net/http`:
//! `alternative_service.h`/`.cc`, `broken_alternative_services.h`/`.cc` and
//! `http_server_properties.h`/`.cc`.
//!
//! ## Not ported
//!
//! - `HttpServerPropertiesManager` (`net/http/http_server_properties_manager.h`)
//!   is not ported. It is the trait [`http_server_properties::HttpServerPropertiesManager`],
//!   which the owner implements. The prefs loading that calls the
//!   `OnPrefsLoaded` path is the owner's job.
//! - `DefaultSupportedQuicVersions()` is in `net-cert-s1`. The caller passes
//!   its versions to `HttpServerProperties::new`.
//! - `quic::QuicBandwidth` is not in the quiche crate of this tree. A small
//!   stand-in, `http_server_properties::QuicBandwidth`, holds bits per second.
//! - `net/base/port_util` is not ported. `IsPortAllowedForScheme` is the trait
//!   `alternative_service::PortRestrictions`.
//! - The `DLOG` messages of `http_server_properties.cc` are not written.
//!
//! ## Tests not ported
//!
//! The unit tests of `http_server_properties_unittest.cc` that need the
//! manager (the prefs round trips, the `Clear` and flush callbacks with a
//! mock manager, and the timer tests) are not ported.
//!
//! Many tests that do not need it are missing too, so this crate has not been
//! accepted. The `tests` modules cover part of
//! `http_server_properties_unittest.cc` and
//! `broken_alternative_services_unittest.cc`. Among the missing ones are the
//! tests of canonical and broken alternative services, of QUIC hints and of the
//! exponential backoff.
//!
//! ## Differences from the C++
//!
//! - `net/base/port_util` is not ported. The port checks of
//!   `IsPortAllowedForScheme` are passed in as a trait.
//! - `base::LRUCache` is the private `lru_cache` module, without the memory
//!   consumer.
//! - Timers are not in this crate. See `broken_alternative_services`. The
//!   prefs timer of `HttpServerProperties` is reported by
//!   `prefs_update_due()` and fired by `on_prefs_update_timer_fired()`.
//! - `base::flat_map` is a `BTreeMap`. Iterators are keys.
//! - Callbacks of `Clear` and `FlushWritePropertiesForTesting` are returned
//!   or passed to the manager, instead of posted to a task runner.
//! - `Histograms` is passed to `HttpServerProperties::new`. The usage value
//!   `ALTERNATE_PROTOCOL_USAGE_MAPPING_MISSING` is the value 3, as an `i64`. The
//!   enum is in `net-http-s4`.

pub mod alternative_service;
pub mod broken_alternative_services;
pub mod http_server_properties;
mod lru_cache;
