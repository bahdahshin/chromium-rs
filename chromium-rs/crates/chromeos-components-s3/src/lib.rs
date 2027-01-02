// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's ChromeOS components: slice `chromeos-components-s3`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `ash/constants/devicetype.h` and `.cc`: [`devicetype`].
//! - `ash/constants/tray_background_view_catalog.h`: [`tray_background_view_catalog`].
//! - `chromeos/components/quick_answers/public/cpp/quick_answers_prefs.h` and `.cc`:
//!   [`quick_answers_prefs`].
//! - `chromeos/components/quick_answers/public/cpp/controller/quick_answers_controller.h`
//!   and `.cc`: [`quick_answers_controller`].
//! - `chromeos/components/mahi/public/cpp/mahi_media_app_content_manager.h` and `.cc`:
//!   [`mahi_media_app_content_manager`].
//! - `chromeos/components/cdm_factory_daemon/cdm_factory_daemon_proxy.h` and `.cc`:
//!   [`cdm_factory_daemon_proxy`].
//! - `chromeos/components/cdm_factory_daemon/chromeos_cdm_context.h`:
//!   [`chromeos_cdm_context`].
//! - `chromeos/components/cdm_factory_daemon/mojom/cdm_key_information_mojom_traits.h`
//!   and `.cc`: [`cdm_key_information_mojom_traits`].
//! - `chromeos/components/cdm_factory_daemon/mojom/decrypt_config_mojom_traits.h`
//!   and `.cc`: [`decrypt_config_mojom_traits`].
//! - `ash/webui/scanner_feedback_ui/scanner_feedback_browser_context_data.h` and `.cc`:
//!   [`scanner_feedback_browser_context_data`].
//! - `ash/webui/scanning/scanning_metrics_handler.h` and `.cc`:
//!   [`scanning_metrics_handler`].
//! - `ash/webui/scanning/mojom/scanning_mojom_traits.h` and `.cc`:
//!   [`scanning_mojom_traits`].
//!
//! - `chromeos/components/cdm_factory_daemon/remote_cdm_context.h` and `.cc`:
//!   [`remote_cdm_context`].
//! - `chromeos/components/sensors/ash/sensor_hal_dispatcher.h` and `.cc`:
//!   [`sensor_hal_dispatcher`], with its unit test file.
//!
//! ## Not ported
//!
//! - The mojo serialization of the structs and enums in the `mojom` traits. The
//!   data views of [`cdm_key_information_mojom_traits`] and
//!   [`decrypt_config_mojom_traits`] stand for the values that the generated
//!   readers give to `Read`.
//! - The methods of `cdm::mojom::BrowserCdmFactory`, which are generated from
//!   `browser_cdm_factory.mojom`. [`cdm_factory_daemon_proxy`] binds receivers of
//!   that interface but calls none of its methods, so the trait has none here.
//! - The lorgnette protocol types are in [`scanning_mojom_traits::lorgnette`]. Their
//!   numbers are not in the source tree, and the conversions match them by name.
//! - The sensor interfaces `SensorService`, `SensorHalServer` and `SensorHalClient`
//!   of `chromeos/components/sensors/mojom` are traits with the calls that the
//!   dispatcher makes. The methods of `SensorService`, which the dispatcher does
//!   not call, are left out.
//! - The service name of the IIO Sensor service (`mojo_services::kIioSensor`) is
//!   a parameter of [`sensor_hal_dispatcher::SensorHalDispatcher::initialize`].
//!   Its constant is in `cros_system_api`, which is not in the source tree.
//!
//! ## Tests not ported
//!
//! - `chromeos/components/cdm_factory_daemon/remote_cdm_context.cc` has no unit
//!   test file. The three tests of [`remote_cdm_context`] were written for this
//!   port, and are not ports of C++ tests.
//!
//! ## Differences from the C++
//!
//! - Singletons (`g_instance` in the C++ files) are per thread and hold a `Weak`.
//!   [`quick_answers_controller::get`], [`mahi_media_app_content_manager::get`] and
//!   the registration types set and clear them.
//! - `ScannerFeedbackInfo` is read through a closure: the C++ returns a pointer into
//!   the map, which a `RefCell` cannot give out. The closure must not reenter the
//!   browser context.
//! - `DecryptConfig` from the mojom data view is checked before the constructor
//!   runs. The C++ constructor CHECKs the same values, which ends the process. This
//!   port rejects the value, as the C++ reader rejects a value it cannot convert.
//! - `GetDeviceBluetoothName` takes the device type and the hash function as
//!   parameters. The C++ reads the device type of the process, and hashes with
//!   `base::PersistentHash`, which is SuperFastHash and is not in the source tree.
//! - `ChromeOsCdmContext` is the full interface. `media-base-s10` has a marker trait
//!   with the same name, which its `CdmContext` returns.
//! - The secure buffer of `AllocateSecureBuffer` is passed as an `OwnedFd`, the part
//!   of `mojo::PlatformHandle` that the caller uses.
//! - `CdmFactoryDaemonProxy` takes its task queue as a parameter, in place of
//!   `SequencedTaskRunner::GetCurrentDefault()`.
//! - The scanning metrics handler records each enum value as its number, which is
//!   what the C++ `UmaHistogramEnumeration` records.

pub mod cdm_factory_daemon_proxy;
pub mod cdm_key_information_mojom_traits;
pub mod chromeos_cdm_context;
pub mod decrypt_config_mojom_traits;
pub mod devicetype;
pub mod mahi_media_app_content_manager;
pub mod quick_answers_controller;
pub mod quick_answers_prefs;
pub mod remote_cdm_context;
pub mod scanner_feedback_browser_context_data;
pub mod scanning_metrics_handler;
pub mod scanning_mojom_traits;
pub mod sensor_hal_dispatcher;
pub mod tray_background_view_catalog;
