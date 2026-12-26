// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components`:
//!
//! - `dbus/audio/audio_node.h` and `.cc`, `dbus/audio/voice_isolation_ui_appearance.h`
//!   and `.cc`, `dbus/audio/volume_state.h` and `.cc`,
//!   `dbus/shill/shill_property_changed_observer.h`
//! - `audio/audio_device.h` and `.cc`, `audio/audio_device_encoding.h` and `.cc`,
//!   `audio/audio_device_id.h` and `.cc`, `audio/audio_pref_observer.h`,
//!   `audio/audio_devices_pref_handler.h`, `audio/device_activate_type.h`
//! - `boca/session_api/constants.h` and `.cc`
//! - `cryptohome/error_types.h` and `.cc`, `cryptohome/error_util.h` and `.cc`
//! - `login/auth/public/auth_session_intent.h`, `cryptohome_key_constants.h` and `.cc`
//! - `mojo_proxy/mojo_core/core/configuration.h` and `.cc`,
//!   `mojo_proxy/mojo_core/core/embedder/configuration.h`,
//!   `mojo_proxy/mojo_core/core/ports/name.h` and `.cc`,
//!   `mojo_proxy/mojo_core/public/c/system/macros.h`, `types.h` and `data_pipe.h`
//! - `multidevice/logging/log_buffer.h` and `.cc`, `multidevice/logging/logging.h`
//!   and `.cc`
//! - `network/network_connection_observer.h` and `.cc`, `network/network_policy_observer.h`,
//!   `network/network_profile.h` and `.cc`, `network/network_profile_observer.h`,
//!   `network/onc/onc_translator.h`, `network/tether_constants.h` and `.cc`
//!
//! ## Not ported
//!
//! - `chromeos/ash/components/audio/audio_devices_pref_handler.h` is an interface.
//!   The implementation, `audio_devices_pref_handler_impl.cc`, is not in this crate.
//!   The caller implements [`audio_devices_pref_handler::AudioDevicesPrefHandler`].
//! - `chromeos/ash/components/network/onc/onc_translator.h` is an interface. The
//!   translator is in `onc_translator_onc_to_shill.cc` and
//!   `onc_translator_shill_to_onc.cc`, which are not in this crate. The caller
//!   implements [`onc_translator::OncTranslator`].
//! - `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/data_pipe.h`
//!   declares Mojo system functions. Their implementation is not in this crate. The
//!   caller implements [`mojo_data_pipe::MojoDataPipeSystem`].
//! - `mojo_proxy/mojo_core/public/c/system/types.h` has two macros,
//!   `MOJO_LEGACY_WATCH_CONDITION_SATISFIED` and `MOJO_LEGACY_WATCH_CONDITION_NOT_SATISFIED`,
//!   that alias the `MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_*` constants of `trap.h`. That header
//!   is not in this slice, so they are not ported.
//! - `mojo_proxy/mojo_core/public/c/system/macros.h`: `MOJO_LEGACY_POINTER_FIELD` adds
//!   padding for 32-bit pointers, and `MOJO_LEGACY_STATIC_ASSERT` checks C struct sizes.
//!   Rust structs need neither. `MOJO_LEGACY_ALIGNAS` is `#[repr(align)]`.
//! - The `cras::AudioEffectType` values come from cros_system_api's
//!   `dbus/audio/dbus-constants.h`, which is not in the source tree. The bit values
//!   are written in `audio_node.rs` and are not checked against that header.
//! - `cryptohome::ErrorWrapper` holds `user_data_auth` types, generated from a
//!   protocol buffer that is not in this tree. They are taken as the trait
//!   [`error_types::CryptohomeErrorTypes`].
//! - `base/logging.h` is not in this crate. The standard logging system is the trait
//!   [`logging::StandardLogging`]. Without an installed one, messages go only to the
//!   [`log_buffer::LogBuffer`].
//! - `audio/audio_device_selection_test_base.cc` is a test fixture. Only its node
//!   helpers `NewInputNode`, `NewOutputNode` and `NewNode` are ported, in `test_support.rs`.
//!
//! ## Tests not ported
//!
//! - `chromeos/ash/components/network/onc/onc_translator_unittest.cc`: 6 tests,
//!   `ONCTranslatorOncToShillTest.TranslateOncToShill`,
//!   `ONCTranslatorOncToShillSourceTest.TranslateOncToShill`,
//!   `ONCTranslatorOncToShillTest.TranslateCellularApnRevamp`,
//!   `ONCTranslatorOncToShillTest.TranslateCellularApnRevampOnApnPoliciesOff`,
//!   `ONCTranslatorShillToOncTest.Translate`, and
//!   `ONCTranslatorShillToOncTest.TranslateCellularApnRevamp`. They read JSON and ONC
//!   test data files that are not in the source tree, and they test the translator
//!   in `onc_translator_*.cc`, which is not in this crate.
//!
//! Every other C++ test in the slice is ported: 2 in `audio_device_encoding_unittest.cc`,
//! 3 in `audio_device_id_unittest.cc`, 2 in `voice_isolation_ui_appearance_unittest.cc`,
//! 3 in `ports/name_unittest.cc`, and 3 in `multidevice/logging/logging_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `LogBuffer` is per thread. Each thread has its own buffer, returned by
//!   `LogBuffer::get_instance`, so tests on several threads do not share logs. The
//!   standard logging system, the verbose flag of `ScopedDisableLoggingForTesting` and
//!   the configuration of `Configuration` are per thread too. `LogBuffer::logs`
//!   returns a copy of the list.
//! - Observers of `LogBuffer` are called after the lock on the buffer is released, so
//!   an observer can add a log message or change observers. The observers are held
//!   weakly, as in `ObserverList`.
//! - `AudioDevicesPrefHandler` methods take `&self`, because the handler is shared.
//!   `GetDeviceActive` returns `Option<(bool, bool)>` instead of out-parameters.
//!   `GetMostRecentActivatedDeviceIdList` returns a copy of the list.
//! - `ToString` is `to_string_repr`, so it does not clash with `ToString`.
//! - The copy constructor and copy assignment of `ErrorWrapper` are `Clone::clone`
//!   and `Clone::clone_from`. Its info is an `Option` value, not a `unique_ptr`.
//! - `ParseDeviceId` converts a negative number to `u64` as the C++ does, so `-1`
//!   gives `u64::MAX`. If no part is left after trimming and dropping blank parts
//!   (for example `" : "`), the result is `None`.
//! - `Configuration` is per thread. `get_configuration` returns a copy of it, and
//!   `set_configuration` replaces it.
//! - `MojoInitializeOptions` keeps `argv` and `mojo_core_path` as byte vectors. Their
//!   lengths are the vector lengths, so the separate length fields are not kept.
//! - `Name` is printed with `Display`, in upper-case hex, as the C++ `operator<<`.
//! - `ScopedLogMessage` writes its message to a `String`. The standard logging system
//!   gets the message only when it is installed.
//! - `PA_LOG(severity) << ...` is `pa_log!(Severity, ...)`, which takes `write!`
//!   arguments.
//! - `PA_LOG` with `LOGGING_FATAL` does not abort the process. The C++
//!   `LogMessage` aborts after a fatal message, and `base/logging` is not in this
//!   crate. Here the message is recorded and emitted, and the caller decides what
//!   happens next.

pub mod audio_device;
pub mod audio_device_encoding;
pub mod audio_device_id;
pub mod audio_devices_pref_handler;
pub mod audio_node;
pub mod audio_pref_observer;
pub mod auth_session_intent;
pub mod boca_constants;
pub mod configuration;
pub mod cryptohome_key_constants;
pub mod device_activate_type;
pub mod embedder_configuration;
pub mod error_types;
pub mod error_util;
pub mod log_buffer;
pub mod logging;
pub mod mojo_data_pipe;
pub mod mojo_macros;
pub mod mojo_types;
pub mod network_connection_observer;
pub mod network_policy_observer;
pub mod network_profile;
pub mod network_profile_observer;
pub mod onc_translator;
pub mod ports_name;
pub mod shill_property_changed_observer;
pub mod tether_constants;
pub mod voice_isolation_ui_appearance;
pub mod volume_state;

#[cfg(test)]
mod test_support;
