// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of the `chromeos/ash` slice s39: the ARC Bluetooth
//! type converters, the ARC video encode mojom traits, the System Web App
//! delegate, the device sync network request error, the Bluetooth device image
//! info, and the interfaces of the Bluetooth adapter state controller and the
//! device name manager.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `chromeos/ash/experiences/system_web_apps/types/system_web_app_delegate.h`:
//!   `SystemWebAppDelegate::GetWindowForLaunch` and
//!   `SystemWebAppDelegate::LaunchAndNavigateSystemWebApp` are declared there.
//!   Their definitions are in `chrome/browser/ui/ash/system_web_apps/`, which is
//!   outside this slice. They are required methods of the trait, with no
//!   default body, so each implementer gives its own behaviour.
//! - The Bluetooth implementations of the adapter state controller and the
//!   device name manager. Only their interfaces are in this crate.
//!
//! ## Tests not ported
//!
//! - Every test of `bluetooth_type_converters_unittest.cc` (19 tests) and of
//!   `video_encode_accelerator_mojom_traits_unittest.cc` (6 tests) is in its
//!   module, with the same inputs and expected values.
//! - The tests of `device_image_info_unittest.cc` are in [`device_image_info`].
//!
//! ## Differences from the C++
//!
//! - The ARC mojom types of `bluetooth.mojom` and `video_encode_accelerator.mojom`
//!   are not generated in this tree. [`bluetooth_type_converters`] and
//!   [`video_encode_accelerator_mojom_traits`] mirror their fields in Rust. The
//!   C++ `TypeConverter` and `StructTraits` specialisations are free functions.
//!   The C++ `arc::mojom::BluetoothSdpAttributeType` is the BlueZ attribute type.
//! - `bdaddr_t` of `<bluetooth/bluetooth.h>` is the struct `Bdaddr`.
//! - Where the C++ `CHECK`s that a `base::Value` holds an integer, a string or a
//!   boolean, the Rust panics with the same check. Where the C++ reaches
//!   `NOTREACHED()` on a mojom attribute id that Android does not use, the Rust
//!   skips the entry.
//! - The profile version lookup compares the UUID of a descriptor with
//!   `as_int()`: a descriptor whose UUID is not an integer does not match.
//! - The service id of a descriptor is written in decimal, as
//!   `base::NumberToString` does, and read as the hexadecimal digits of a UUID.
//! - The L2CAP protocol descriptor takes the RFCOMM channel number as its
//!   version, as the C++ does.
//! - `bdaddr_from_address` keeps the first six bytes of the address and writes
//!   zeros to the rest of `b`.
//! - `AdapterStateController` and `DeviceNameManager` are traits. Their
//!   observers are `Rc<dyn ...>` values in an `ObserverList`, which holds them
//!   weakly. The C++ methods that are not `const` take `&self` here, so that
//!   the objects can be shared, and implementations keep their state in
//!   `RefCell`.
//! - `DeviceNameManager::SetPrefs` takes a `Weak<PrefService>` instead of a raw
//!   pointer.
//! - `NetworkRequestError` implements `Display` for the C++ `operator<<`.
//! - `SystemWebAppDelegate` is a trait. Its fields are in
//!   `SystemWebAppDelegateData`, which holds the profile as a `Weak`. The
//!   types that no crate has yet are associated types of the trait:
//!   `WebAppInstallInfo`, `AppLaunchParams`, `BrowserDelegate`,
//!   `WebAppProvider` and `Profile`. The background task info and the tab
//!   context menu command are the types of their crates. The allowed tab menu
//!   commands are a `HashSet`, since the command type has no `Ord`, so their
//!   iteration order is not the sorted order of the C++ `flat_set`.
//! - `get_origin` needs a URL whose scheme is standard. The `chrome://` scheme
//!   is registered by the browser, not by this crate.

pub mod adapter_state_controller;
pub mod bluetooth_type_converters;
pub mod device_image_info;
pub mod device_name_manager;
pub mod network_request_error;
pub mod system_web_app_delegate;
pub mod video_encode_accelerator_mojom_traits;
