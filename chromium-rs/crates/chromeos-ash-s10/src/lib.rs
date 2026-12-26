// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/components`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! The file list, with the C++ function each Rust item came from, is in
//! `PORTED.tsv`. The C++ files that are not listed in full are not ported:
//!
//! - `mojo_service_manager/connection.cc` and `.h` are ported in
//!   `mojo_service_manager_connection`. The Mojo bindings, the Unix socket and the
//!   Mojo invitation are behind [`mojo_service_manager_connection::ServiceManagerTransport`].
//! - Interfaces whose implementation is in another slice are ported as traits:
//!   `boca_interfaces`, `carrier_lock_interfaces`, `browser_tabs_metadata_fetcher`,
//!   `browser_tabs_model_provider`, `camera_roll_manager`, `persistent_host_scan_cache`,
//!   `shill_third_party_vpn_observer`, `recent_app_click_observer` and
//!   `notification_click_handler`.
//! - `phonehub/phone_hub_manager.h` is a trait with an associated type for each of
//!   its 23 pure virtual objects.
//! - Logging (`PA_LOG`, `LOG`, `DCHECK` messages) is not written. `base_log` in
//!   `chromeos-ash-s8` is private, so the messages have no Rust equivalent here.
//! - The Linux and POSIX system calls of `socket_utils_posix` are behind the
//!   `SocketOs` trait. The errno constants are Linux values typed in from memory,
//!   not checked against the system headers.
//! - `shill` and `cros_system_api` constants are not in the source tree. The values
//!   used are the ones the C++ tests expect (for example `SHILL_TYPE_WIFI`).
//! - `NetworkHandler`, `NetworkStateHandler`, `UserContext` and `SyncedSession` are
//!   not in any crate of this port. `network_event_log` takes the handler as a
//!   parameter instead of the process-wide singleton, and `browser_tabs_metadata_fetcher`
//!   is generic over the session type.
//! - The `mojo_proxy` `options_validation.h` reader is ported as a trait and a
//!   struct. The C++ macros become `options_struct_has_member!`.
//!
//! ## Tests not ported
//!
//! - `mojo_proxy/mojo_core/core/options_validation_unittest.cc`: `InvalidDeath`.
//!   It checks that a null or unaligned pointer is rejected. Safe Rust has no null
//!   or unaligned references, so the case cannot be written.
//! - `carrier_lock/fcm_topic_subscriber_unittest.cc`: `CarrierLockSubscribeTopicSuccess`,
//!   `CarrierLockTestNotifications`, `CarrierLockSubscribeTopicTwice`,
//!   `CarrierLockSubscribeTopicFail` and `CarrierLockGetTokenAndSubscribe`. They test
//!   the class `FcmTopicSubscriberImpl` in `fcm_topic_subscriber_impl.cc`, which is in
//!   no slice of this port.
//! - `carrier_lock/psm_claim_verifier_unittest.cc`: `CarrierLockCheckPsmClaimSuccess`,
//!   `CarrierLockCheckPsmClaimTwice`, `CarrierLockCheckPsmClaimFailedOprf` and
//!   `CarrierLockCheckPsmClaimFailedQuery`. They test the class `PsmClaimVerifierImpl`
//!   in `psm_claim_verifier_impl.cc`, which is in no slice of this port.
//!
//! ## Differences from the C++
//!
//! - C++ observer lists (`base::ObserverList`) are `ObserverList<dyn Observer>`
//!   from `chromium-base`, read through a trait method.
//! - C++ raw pointers and `WeakPtr` become `Rc<dyn Trait>`, `&dyn Trait`, or
//!   `Weak`. Owned callbacks become `Box<dyn FnOnce(..)>`.
//! - A pending `OneShotTimer` is a task on a `TaskQueue`, held by its `TaskId`.
//! - `base::Value` has no binary type. `sync_trusted_vault_keys` uses its own
//!   `JsValue` enum with `Blob` for the binary fields.
//! - `metric_reporting_controller` posts its trusted-values callback to the queue.
//!   The test therefore calls `run_until_idle` before the check that C++ makes
//!   right away.
//! - `metric_rate_controller` takes the `FeatureList` as a parameter. C++ reads a
//!   process-wide list.
//! - `socket_utils_posix::sendmsg_with_handles` uses `assert!` where C++ uses
//!   `CHECK`, and documents that in its `# Panics` section. Its `debug_assert!`s for
//!   an empty `iov` or descriptor list have no test.
//! - `mojo_service_manager_connection` makes a disconnect fatal with `panic!`, as
//!   `LOG(FATAL)` does in C++. The retry interval is a `TimeDelta` value, not a
//!   sleep on a global thread.
//! - Each `static` in C++ is a value the caller owns. Nothing is process-wide.
//! - `network_id` for a tether network keeps the first 8 bytes of the path, as the
//!   C++ `substr` does. If a multi-byte character is cut, its bytes become U+FFFD,
//!   since the Rust output is a `String`. Tether paths are GUIDs, which are ASCII.
//! - `PhoneHubManager::set_eche_connection_status_handler` and `set_system_info_provider`
//!   take an `Rc`. The C++ setters store a raw pointer that the caller owns.

pub mod boca_interfaces;
pub mod browser_tabs_metadata_fetcher;
pub mod browser_tabs_model_provider;
pub mod browser_type;
pub mod camera_roll_manager;
pub mod carrier_lock_interfaces;
pub mod common_types;
pub mod do_not_disturb_controller_impl;
pub mod enhanced_network_tts_constants;
pub mod feature_setup_connection_operation;
pub mod find_my_device_controller_impl;
pub mod metric_rate_controller;
pub mod metric_reporting_controller;
pub mod mojo_service_manager_connection;
pub mod nearby_scheduler;
pub mod network_event_log;
pub mod notification_click_handler;
pub mod notification_interaction_handler;
pub mod notification_interaction_handler_impl;
pub mod options_validation;
pub mod persistent_host_scan_cache;
pub mod phone_hub_manager;
pub mod recent_app_click_observer;
pub mod saml_password_attributes;
pub mod shill_third_party_vpn_observer;
pub mod socket_utils_posix;
pub mod sync_trusted_vault_keys;

#[cfg(test)]
mod test_support;
