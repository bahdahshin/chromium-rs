// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parts of Chromium's `chrome/browser/google` and `chrome/browser/local_discovery`
//! code, ported to safe Rust.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chrome/browser/glic/suggestions/contextual_cueing_enums.h`:
//!   [`contextual_cueing_enums`]. The whole file is ported.
//! - `chrome/browser/google/google_brand_code_map_chromeos.h` and
//!   `chrome/browser/google/google_brand_code_map_chromeos.cc`:
//!   [`google_brand_code_map_chromeos`]. The whole file is ported, with its test.
//! - `chrome/browser/local_discovery/service_discovery_client.h` and
//!   `chrome/browser/local_discovery/service_discovery_client.cc`:
//!   [`service_discovery_client`]. The interfaces and `ServiceDescription` are
//!   ported.
//! - `chrome/browser/local_discovery/service_discovery_client_impl.h` and
//!   `chrome/browser/local_discovery/service_discovery_client_impl.cc`:
//!   [`service_discovery_client_impl`]. The whole file is ported, with its tests.
//!
//! ## Not ported
//!
//! Nothing in the covered files is left out. The mDNS client that the
//! implementation runs on is [`net_dns_s4::mdns_client`], and the record types
//! are from `net_dns_s3` and `net_dns_14`.
//!
//! ## Tests not ported
//!
//! - `chrome/browser/google/google_brand_code_map_chromeos_unittest.cc`: its one
//!   test, `GoogleBrandCodeMapTest.GetRlzBrandCode`, is ported in
//!   [`google_brand_code_map_chromeos`] with the same inputs and expected values.
//! - `chrome/browser/local_discovery/service_discovery_client_unittest.cc`: all
//!   12 tests are ported in [`service_discovery_client_impl::tests`]: the 8 of
//!   `ServiceDiscoveryTest` and the 4 of `ServiceResolverTest`. The mock socket
//!   factory is a fake of the mock network of `net::MockMDnsSocketFactory`. The
//!   gmock expectations are checked as the recorded events and sends.
//!
//! ## Differences from the C++
//!
//! - The brand codes and the TXT strings are bytes (`&[u8]`, `Vec<Vec<u8>>`), as
//!   in C++. A service name or an SRV target that is not UTF-8 cannot be stored
//!   in the Rust `String` of a [`service_discovery_client::ServiceDescription`]
//!   or of a host. The PTR domain of a record that is not UTF-8 is ignored. An SRV
//!   target that is not UTF-8 ends the resolution with
//!   `RequestStatus::RequestTimeout`. The C++ keeps the raw bytes.
//! - Callbacks are `Rc<dyn Fn>` for watcher updates, and `Box<dyn FnOnce>` for
//!   resolutions, since they run once. The C++ `RepeatingCallback` and
//!   `OnceCallback` have the same run counts.
//! - Deferred updates and requeries run on the [`chromium_base::task::TaskQueue`]
//!   that the client is given. The C++ uses the current thread's default task
//!   runner.
//! - The C++ `ServiceWatcherImpl::GetServiceType` reads the name of the PTR
//!   listener. The port returns the service type it was created with, which is
//!   the same name.
//! - The C++ `SetActivelyRefreshServices` iterates the live map. The port takes the
//!   service names first, and then refreshes each one that is still present.
//! - The mDNS `RecordParsed` callbacks are reached through per-listener delegates
//!   that hold the watcher weakly, so that a listener started from inside a
//!   callback does not borrow a delegate that is already borrowed.
//! - `CHECK` and `NOTREACHED` in the C++ become `assert!` and `unreachable!`, with
//!   a `# Panics` note on the functions that have them.

pub mod contextual_cueing_enums;
pub mod google_brand_code_map_chromeos;
pub mod service_discovery_client;
pub mod service_discovery_client_impl;
