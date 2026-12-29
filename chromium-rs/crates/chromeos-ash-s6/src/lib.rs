// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components`:
//!
//! - `boca/babelorca/babel_orca_speech_recognizer.h`:
//!   [`babel_orca_speech_recognizer`]
//! - `boca/babelorca/pref_names.h`: [`pref_names`]
//! - `boca/babelorca/tachyon_utils.h` and `.cc`: [`tachyon_utils`]
//! - `boca/babelorca/token_data_wrapper.h`: [`token_data_wrapper`]
//! - `boca/babelorca/token_fetcher.h`: [`token_fetcher`]
//! - `boca/babelorca/token_manager.h`: [`token_manager`]
//! - `boca/babelorca/token_manager_impl.h` and `.cc`: [`token_manager_impl`]
//! - `boca/boca_window_observer.h`: [`boca_window_observer`]
//! - `boca/spotlight/spotlight_notification_constants.h`:
//!   [`spotlight_notification_constants`]
//! - `boca/on_task/notification_constants.h` and `.cc`:
//!   [`notification_constants`]
//! - `boca/on_task/on_task_extensions_manager.h`: [`on_task_extensions_manager`]
//! - `boca/session_api/json_proto_converters.h` and `.cc`:
//!   [`json_proto_converters`]
//! - `boca/spotlight/spotlight_audio_stream_consumer.h` and `.cc`:
//!   [`spotlight_audio_stream_consumer`]
//! - `carrier_lock/metrics.h`: [`carrier_lock_metrics`]
//! - `cryptohome/auth_factor_input.h` and `.cc`: [`auth_factor_input`]
//! - `dbus/fwupd/fwupd_properties_dbus.h` and `.cc`:
//!   [`fwupd_properties_dbus`]
//! - `demo_mode/utils/dimensions_utils.h` and `.cc`: [`dimensions_utils`]
//! - `hid_detection/bluetooth_hid_detector.h` and `.cc`:
//!   [`bluetooth_hid_detector`]
//! - `kcer/kcer_notifier_net.h` and `.cc`: [`kcer_notifier_net`]
//! - `login/auth/public/auth_session_status.h`: [`auth_session_status`]
//! - `login/auth/public/auth_types.h`: [`auth_types`]
//! - `login/auth/public/key.h` and `.cc`: [`key`]
//! - `metrics_reporting/sampler.h`: [`sampler`]
//! - `metrics_reporting/collector_base.h` and `.cc`: [`collector_base`]
//! - `mojo_proxy/mojo_core/public/c/system/functions.h`: [`mojo_legacy_functions`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `cryptohome/auth_factor_conversions.h` and `.cc`: they convert to and from
//!   `user_data_auth` protocol buffers. No crate has these messages, since
//!   `chromium-proto` has no `cryptohome/UserDataAuth.proto`.
//! - `feature_usage/feature_usage_metrics.h` and `.cc`: the class observes the
//!   power suspend of the system, and it times usage with a `base::OneShotTimer`
//!   on a tick clock. No crate has the power observer as a trait, and the timer
//!   is not in `chromium-base`. The histograms are in `chromeos-ash-s8`, which
//!   this crate does not depend on.
//! - `metrics_reporting/collector_base.cc`: `CollectorBase::CheckOnSequence`
//!   only checks the sequence, and the crate has no sequence checker. The
//!   other functions are ported.
//!
//! ## Tests not ported
//!
//! - `boca/babelorca/token_manager_impl_unittest.cc`: ported, with the same
//!   inputs and expected values. The Rust tests use a `TestClock` in place of
//!   `base::SimpleTestClock`.
//! - `boca/session_api/json_proto_converters_unittest.cc`: ported.
//! - `boca/spotlight/spotlight_audio_stream_consumer_unittest.cc`: ported, but
//!   the packet is compared with `PartialEq`, not with `EqualsProto`.
//! - `cryptohome/auth_factor_conversions_unittest.cc`: not ported, see above.
//! - `feature_usage/feature_usage_metrics_unittest.cc`: not ported, see above.
//! - `login/auth/public/key_unittest.cc`: ported, with the real hashes of
//!   `crypto_s1::reference::ReferencePrimitives`.
//! - `demo_mode`, `hid_detection`, `kcer` and `metrics_reporting` have no
//!   unit tests in this slice.
//!
//! ## Differences from the C++
//!
//! - `CanonicalizeDimension` takes the bytes of the value and the ICU case
//!   folder as a trait argument.
//! - `TokenManager::GetTokenString` returns a copy of the token, not a pointer
//!   into the manager.
//! - `base::DefaultClock` is [`token_manager_impl::DefaultClock`], which reads
//!   `std::time::SystemTime`.
//! - `GetRequestHeaderTemplate` uses `SystemRandom` for the request id.
//! - The observer lists hold weak pointers, and `KcerNotifierNet` stops
//!   observing when it is dropped.
//! - `Key::transform` takes the hashing primitives as an argument.
//! - `AuthSessionStatus` is a `BTreeSet` of [`auth_session_status::AuthSessionLevel`],
//!   not a `base::EnumSet`.
//! - `AuthFactorInput::get_type` panics for `Fingerprint` and
//!   `LegacyFingerprint`, as the C++ `NOTREACHED()` does, since the C++
//!   function has no case for them.
//! - `CollectorBase::Collect` takes the task queue to post to. The C++ checks
//!   that there is a current default sequence, which the argument replaces.
//! - `BluetoothHidDetector` holds a weak pointer to its delegate. A
//!   notification does nothing when no delegate is set, or when the delegate
//!   was dropped.
//! - `FwupdDbusProperties` holds a `PropertySet` instead of inheriting from
//!   it. It is in an `Rc`, which the properties need.
//! - Callbacks and observers run on the calling thread. The sequence checks
//!   of the C++ code are left out.

pub mod auth_factor_input;
pub mod auth_session_status;
pub mod auth_types;
pub mod babel_orca_speech_recognizer;
pub mod bluetooth_hid_detector;
pub mod boca_window_observer;
pub mod carrier_lock_metrics;
pub mod collector_base;
pub mod dimensions_utils;
pub mod fwupd_properties_dbus;
pub mod json_proto_converters;
pub mod kcer_notifier_net;
pub mod key;
pub mod mojo_legacy_functions;
pub mod notification_constants;
pub mod on_task_extensions_manager;
pub mod pref_names;
pub mod sampler;
pub mod spotlight_audio_stream_consumer;
pub mod spotlight_notification_constants;
pub mod tachyon_utils;
pub mod token_data_wrapper;
pub mod token_fetcher;
pub mod token_manager;
pub mod token_manager_impl;
