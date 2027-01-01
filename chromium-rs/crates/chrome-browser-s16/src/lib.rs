// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files of Chromium's `chrome/browser`:
//!   `finds/core/finds_features`, `glic/actor/glic_actor_metrics`,
//!   `glic/host/glic_drive_picker_types`, `glic/host/glic_web_contents_manager`,
//!   `glic/service/glic_state_tracker`,
//!   `glic/service/metrics/glic_structured_metrics_conversions`,
//!   `infobars/confirm_infobar_creation_allowlist`, `launchpad/features`,
//!   `lifetime/xsmp_api_linux`, `local_discovery/service_discovery_device_lister`,
//!   `media/redirection_remoting_source_bridge`,
//!   `media/router/discovery/dial/dial_device_data`,
//!   `media/router/discovery/dial/parsed_dial_app_info`,
//!   `media/router/discovery/mdns/dns_sd_delegate`,
//!   `media/router/discovery/mdns/dns_sd_device_lister`,
//!   `media/router/discovery/media_sink_discovery_metrics`,
//!   `metrics/perf/cpu_identity`, and `nearby_sharing/certificates/constants`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The dynamic loader of `XsmpApi::Get`, `Load` and `LoadSymbol` in
//!   `lifetime/xsmp_api_linux.cc`. `dlopen` and `dlsym` need `unsafe` code, which
//!   this crate does not use. The logic of the three functions is ported, with the
//!   loader supplied by the caller through the trait `XsmpLoader`.
//! - The `friend` declarations of `ConfirmInfoBarCreationAllowlist`. They name
//!   classes in other crates. The pass key is the only gate in the port.
//!
//! ## Tests not ported
//!
//! - The part of `XsmpApiLinuxTest.LoadsAllSymbols` in
//!   `lifetime/xsmp_api_linux_unittest.cc` that opens the real libICE and libSM
//!   with `dlopen`. That needs `unsafe` code. Its other checks are ported against
//!   a fake loader in `xsmp_api_linux::tests`: every symbol lands in its field,
//!   and `XsmpApi::get` returns the same API on every call.
//!
//! All other tests of the five unit test files are ported: the two of
//! `dial_device_data_unittest.cc`, the six of `media_sink_discovery_metrics_unittest.cc`,
//! the twelve of `cpu_identity_unittest.cc` and the one of
//! `service_discovery_device_lister_unittest.cc`. The last one runs against fake
//! client, watcher and resolver types in the test code.
//!
//! ## Differences from the C++
//!
//! - `base::TimeTicks::Now()` in `glic_state_tracker` is read from a clock that
//!   the caller passes to each call, so that tests can move it.
//! - `DefaultClock` is a local clock on `std::time`, used by
//!   `DeviceCountMetrics` when no test clock is set.
//! - `UMA_HISTOGRAM_COUNTS_100` has an overflow bucket for counts above 100. A
//!   count above 100 is recorded as 100, which is the bucket the C++ test
//!   expects (`Bucket(100, 1)`).
//! - The histograms and user actions are thread-local. Read them with the
//!   `histograms()` function of each module.
//! - `MediaRouterChannelConnectResults`, `MediaRouterChannelError` and
//!   `SinkSource` are enums, so a value outside their range cannot be passed.
//!   The `CHECK_LT` calls on them are not in the port.
//! - `CHECK_CURRENTLY_ON(UI)` in `redirection_remoting_source_bridge` is not
//!   ported. The bridge holds `Rc`s, so it is not `Send`, and it stays on the
//!   thread that created it.
//! - The delegate and client pointers of `service_discovery_device_lister` and
//!   `dns_sd_device_lister` are `Weak` or `Rc` handles. `ServiceDiscoveryDeviceLister::create`
//!   returns the struct, since it has one implementation.
//! - The `GlicWebContentsManager` interface is a trait with associated types for
//!   `glic::Host`, `ScopedModalDialogManagerDelegate`,
//!   `GlicGuestContentsManager` and `content::WebContents`. The destructor's
//!   `will_destroy` callbacks run from `GlicWebContentsManagerBase::notify_will_destroy`,
//!   which the implementor calls in `Drop`.
//! - `mojom::ZoomAction`, the structured metrics enums and `kLaunchpad` are
//!   mirrored in this crate, since their generated headers are not in the tree.
//! - The build flags are taken as follows. `STRUCTURED_METRICS_ENABLED` is on, so
//!   the structured metrics conversions are ported. `ENABLE_SERVICE_DISCOVERY` is
//!   on, so `DnsSdDeviceLister::discover` creates and starts the device lister.
//!   `IS_CHROMEOS` and `IS_LINUX` are not compile-time flags here:
//!   `get_cpu_identity` takes `is_chromeos`, and both release strings are
//!   ported.
//! - The `char` constants of `nearby_sharing/certificates/constants.h` are `u8`.
//! - `GetCPUIdentity()` takes a `CpuInfo` trait object, and the flag for
//!   ChromeOS or Linux, since the values come from the system.

pub mod confirm_infobar_creation_allowlist;
pub mod cpu_identity;
pub mod dial_device_data;
pub mod dns_sd_delegate;
pub mod dns_sd_device_lister;
pub mod finds_features;
pub mod glic_actor_metrics;
pub mod glic_drive_picker_types;
pub mod glic_state_tracker;
pub mod glic_structured_metrics_conversions;
pub mod glic_web_contents_manager;
pub mod launchpad_features;
pub mod media_sink_discovery_metrics;
pub mod nearby_certificate_constants;
pub mod parsed_dial_app_info;
pub mod redirection_remoting_source_bridge;
pub mod service_discovery_device_lister;
pub mod xsmp_api_linux;
