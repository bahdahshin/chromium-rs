// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's ChromeOS, content and cc code (slice 49).
//!
//! ## State
//!
//! This crate has not been accepted, because most of its files are not ported.
//!
//! ## Ported
//!
//! - `chromeos/ash/experiences/arc/session/serial_number_util.h` and `.cc`,
//!   in `serial_number_util`.
//! - `content/browser/renderer_host/global_routing_id.cc`, except
//!   `WriteIntoTrace`, in `global_routing_id`. Its tests are in
//!   `global_routing_id::tests`.
//!
//! ## Not ported
//!
//! - `chromeos/ash/experiences/arc/bitmap/bitmap_mojom_traits.h` and `.cc`.
//! - `chromeos/ash/services/bluetooth_config/discovered_devices_provider_impl.h`
//!   and `.cc`.
//! - `chromeos/ash/services/device_sync/cryptauth_device_registry_impl.h` and
//!   `.cc`.
//! - `content/browser/bluetooth/bluetooth_util.h` and `.cc`.
//! - `content/browser/loader/shared_cors_origin_access_list_impl.h` and `.cc`.
//! - `content/browser/preloading/proxy_lookup_client_impl.h` and `.cc`.
//! - `GlobalRenderFrameHostId::WriteIntoTrace` in
//!   `content/browser/renderer_host/global_routing_id.cc`: tracing output.
//! - `content/browser/webui/web_ui_message_handler.cc`.
//! - `content/renderer/skia_graphics_pressure_listener.h` and `.cc`.
//! - `cc/base/list_container.h`.
//!
//! ## Tests not ported
//!
//! - The tests of the files above, in `cc/base/list_container_unittest.cc`,
//!   `chromeos/ash/services/bluetooth_config/discovered_devices_provider_impl_unittest.cc`,
//!   `chromeos/ash/services/device_sync/cryptauth_device_registry_impl_unittest.cc`,
//!   `content/browser/bluetooth/bluetooth_util_unittest.cc`,
//!   `content/browser/preloading/proxy_lookup_client_impl_unittest.cc` and
//!   `content/browser/webui/web_ui_message_handler_unittest.cc`.
//!
//! The tests of `serial_number_util_unittest.cc` are ported in
//! `serial_number_util`. Its `ReadSaltOnDisk_OnUIThread` test calls the same
//! branch directly, with `on_ui_thread` set, instead of a `BrowserTaskEnvironment`.
//!
//! ## Differences from the C++
//!
//! - The Local State preference is taken through the `LocalStatePrefs` trait,
//!   which `PrefService` implements. The tests use an in-memory fake.
//! - `GenerateFakeSerialNumber` and `GetOrCreateSerialNumber` take the hash
//!   primitives and the random source as `&dyn` parameters, instead of using
//!   the global `crypto::` functions.
//! - The salt and the ARC salt file are bytes (`Vec<u8>` and `&[u8]`).
//! - The log messages of `serial_number_util.cc` are not ported.
//! - `ReadSaltOnDisk` takes `on_ui_thread` as a parameter instead of checking
//!   the current thread. Debug builds return an empty salt for it, as the C++
//!   does with DCHECKs on.

pub mod global_routing_id;
pub mod serial_number_util;
