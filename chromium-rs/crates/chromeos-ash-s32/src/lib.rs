// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of the `chromeos/ash/components` slice s32.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ReceiverHandlerDelegate::GetFcmHandler` and `GetRemotingClient` return
//!   associated types, because the FCM handler and the Spotlight remoting client
//!   manager have no crate in the tree.
//! - `base::Time::FromUTCString` (NSPR `PR_ParseTimeString`) is not ported.
//!   `factory_ping_embargo_check` takes a [`factory_ping_embargo_check::UtcTimeParser`].
//!
//! ## Tests not ported
//!
//! - `remote_device_cache_unittest.cc`,
//!   `DISABLED_TestSetRemoteDevices_RemoteDeviceCacheDoesNotUpdateWithStaleRemoteDevice`:
//!   disabled in the C++ (crbug.com/856746).
//! - `proximity_monitor_impl_unittest.cc`,
//!   `DISABLED_IsUnlockAllowed_DeviceNotKnownToAdapter`: disabled in the C++ on
//!   all platforms, pending a fix.
//!
//! ## Differences from the C++
//!
//! - Observers are `ObserverList<dyn Trait>` held in `Rc`s. Weak pointers of the C++
//!   callbacks become `Weak` references or generation numbers.
//! - Feature state, the timezone settings handle, the clock and the UTC parser are
//!   passed in, not read from globals. `ScopedTimezoneSettings::from_instance`
//!   reads the settings that `get_timezone_settings_instance` returns for this
//!   thread, which is the C++ `TimezoneSettings::GetInstance()`.
//! - `InvalidConnectionDisconnector::new` runs the grace period on the task queue
//!   that the caller passes, in place of the current sequence of the C++
//!   `base::OneShotTimer`. `with_timer` takes any [`invalid_connection_disconnector::OneShotTimer`].
//! - `quick_start_types::Base64String` and `Base64UrlString` hold bytes, as the C++
//!   `std::string` does. Bytes that are not UTF-8 never transcode, since they are not
//!   base64.
//! - `ScanRecord` derives `Default`, so every field starts at zero and an empty
//!   collection.
//! - `device_settings_cache::retrieve_into` clears the caller's policy and keeps the
//!   fields that were parsed before a failure, as `ParseFromString` does. It
//!   returns `false` on a failure. `retrieve` gives `None` in that case.
//! - The tests of `gms_core_notifications_state_tracker_impl` take their devices
//!   from `CreateRemoteDeviceRefListForTest`: the device ID is the base64 of the
//!   public key `publicKey0` to `publicKey2`, and every name is `remote device`.
//! - `join_session_request`'s tests send the request to a fake
//!   `URLLoaderFactory` in the test module, not to a test server. The fake
//!   answers through the client pipe and records the request.
//! - `get_gemini_status_request::GetGeminiStatusRequest::on_success` takes the
//!   parsed `Value`, because `BocaRequestDelegate::on_success` does. The C++
//!   branch for a null response has no equivalent here, so a null response
//!   never reaches the delegate.

pub mod auth_request;
pub mod device_settings_cache;
pub mod factory_ping_embargo_check;
pub mod get_gemini_status_request;
pub mod gms_core_notifications_state_tracker_impl;
pub mod invalid_connection_disconnector;
pub mod join_session_request;
pub mod notification_processor;
pub mod proximity_monitor;
pub mod proximity_monitor_impl;
pub mod quick_start_types;
pub mod receiver_handler_delegate;
pub mod register_receiver_request;
pub mod remote_device_cache;
pub mod scan_record;
pub mod scoped_timezone_settings;
pub mod speech_recognition_event_handler;
