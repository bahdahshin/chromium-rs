// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components`:
//!
//! - `audio/audio_devices_pref_handler_stub.h` and `.cc`:
//!   [`audio_devices_pref_handler_stub`]
//! - `boca/babelorca/babel_orca_controller.h`: [`babel_orca_controller`]
//! - `boca/babelorca/request_data_wrapper.h` and `.cc`: [`request_data_wrapper`]
//! - `boca/babelorca/tachyon_authed_client.h`: [`tachyon_authed_client`]
//! - `boca/babelorca/tachyon_constants.h`: [`tachyon_constants`]
//! - `boca/babelorca/tachyon_request_data_provider.h`:
//!   [`tachyon_request_data_provider`]
//! - `boca/boca_session_util.h` and `.cc`: [`boca_session_util`]
//! - `boca/invalidations/invalidation_service_delegate.h`:
//!   [`invalidation_service_delegate`]
//! - `boca/screen_presenter_factory.h`: [`screen_presenter_factory`]
//! - `boca/spotlight/spotlight_constants.h`: [`spotlight_constants`]
//! - `boca/spotlight/spotlight_frame_consumer.h` and `.cc`:
//!   [`spotlight_frame_consumer`]
//! - `boca/student_screen_presenter.h`: [`student_screen_presenter`]
//! - `boca/teacher_screen_presenter.h`: [`teacher_screen_presenter`]
//! - `carrier_lock/common.h`: [`carrier_lock_common`]
//! - `cryptohome/common_types.h`: [`cryptohome_common_types`]
//! - `cryptohome/auth_factor.h` and `.cc`: [`auth_factor`]
//! - `cryptohome/constants.h`: [`cryptohome_constants`]
//! - `dbus/constants/attestation_constants.h` and `.cc`: [`attestation_constants`]
//! - `dbus/constants/cryptohome_key_delegate_constants.h` and `.cc`:
//!   [`cryptohome_key_delegate_constants`]
//! - `dbus/fwupd/dbus_constants.h`: [`fwupd_dbus_constants`]
//! - `dbus/fwupd/fwupd_device.h` and `.cc`: [`fwupd_device`]
//! - `dbus/fwupd/fwupd_properties.h`: [`fwupd_properties`]
//! - `dbus/fwupd/fwupd_request.h` and `.cc`: [`fwupd_request`]
//! - `dbus/fwupd/fwupd_update.h` and `.cc`: [`fwupd_update`]
//! - `dbus/hermes/constants.h` and `.cc`: [`hermes_constants`]
//! - `dbus/hermes/hermes_response_status.h` and `.cc`: [`hermes_response_status`]
//! - `dbus/session_manager/policy_descriptor.h` and `.cc`: [`policy_descriptor`]
//! - `growth/action_performer.h`: [`action_performer`]
//! - `growth/campaigns_constants.h`: [`campaigns_constants`]
//! - `growth/campaigns_manager_client.h`: [`campaigns_manager_client`]
//! - `login/auth/public/recovery_types.h`: [`recovery_types`]
//!
//! ## Not ported
//!
//! - `dbus/session_manager/policy_descriptor.cc`: `MakePolicyDescriptor` builds a
//!   `login_manager::PolicyDescriptor`. That protocol buffer is generated from
//!   `login_manager/policy_descriptor.proto`, which is not in the source tree, and no
//!   crate has it. The caller supplies the message through the trait
//!   [`policy_descriptor::PolicyDescriptorMessage`]. The function's logic, which
//!   sets the three fields, is ported against it.
//! - `boca/babelorca/babel_orca_controller.h`, `tachyon_authed_client.h`,
//!   `tachyon_request_data_provider.h`, `boca/invalidations/invalidation_service_delegate.h`,
//!   `boca/screen_presenter_factory.h`, `boca/student_screen_presenter.h`,
//!   `boca/teacher_screen_presenter.h`, `dbus/fwupd/fwupd_properties.h` and
//!   `growth/action_performer.h` are interfaces. Their implementations are not in
//!   this slice, and the caller implements the traits of the same names.
//! - `growth/campaigns_manager_client.h` is an interface. Its implementation is not
//!   in this slice.
//! - `dbus/hermes/hermes_response_status.cc` compares D-Bus error names that are
//!   constants of `cros_system_api`, which is not in the source tree. The names are
//!   taken from the caller through [`hermes_response_status::HermesErrorNames`].
//!   `DBUS_ERROR_NO_REPLY` is a libdbus constant and is written in the module.
//! - `cryptohome/auth_factor.cc` reads the version number with
//!   `version_info::GetVersionNumber()`, which is declared in
//!   `base/version_info/version_info.h`. No crate ports that header yet, so the
//!   version number is a parameter of
//!   [`auth_factor::AuthFactorCommonMetadata::with_chrome_version`].
//! - `TachyonResponse`, which the request wrapper is given, is defined in
//!   `boca/babelorca/tachyon_response.h`, which is not in this slice. The wrapper is
//!   generic over the response type.
//! - `spotlight_frame_consumer.h` uses `webrtc::DesktopFrame`, which is not in this
//!   crate. The caller implements [`spotlight_frame_consumer::DesktopFrame`].
//! - `base::i18n::LanguageTag`, used by the campaigns client, is not in
//!   `chromium-base`. The locale is returned as its string.
//!
//! ## Tests not ported
//!
//! None. The 4 `TEST_F` of `boca/boca_session_util_unittest.cc`
//! are ported in [`boca_session_util`]. The 2 `TEST_F` of
//! `dbus/session_manager/policy_descriptor_unittest.cc` are ported in
//! [`policy_descriptor`], with a test message in place of the generated protocol
//! buffer. They check that the three fields are set, but not the wire values of the
//! `login_manager` enums, which are not in the source tree.
//!
//! ## Differences from the C++
//!
//! - Methods of interfaces that are not `const` in C++ take `&mut self`, and `const`
//!   methods take `&self`. `base::OnceCallback` is `Box<dyn FnOnce(..)>`, and
//!   `base::RepeatingCallback` is `Rc<dyn Fn(..)>`.
//! - [`audio_devices_pref_handler_stub::AudioDevicesPrefHandlerStub`] keeps its state
//!   in `RefCell`s, because the trait takes `&self`. Its getters for the preference
//!   maps return copies. `GetInputGainValue` with no device gives the output
//!   default (75.0).
//! - `hermes_constants` keeps the two timeouts per thread, so that a test that
//!   changes one does not change it for other threads.
//! - `AuthFactorCommonMetadata` built with [`auth_factor::AuthFactorCommonMetadata::with_chrome_version`]
//!   has the lockout policy `Unknown`.
//! - `AuthFactorsSet` is a `BTreeSet`, so it can hold any type. The C++ `EnumSet`
//!   holds the types from `kPassword` to `kKiosk`.
//! - The C++ getters of [`auth_factor::AuthFactor`] that use `std::get` return
//!   `Option`, which is `None` where the C++ `std::get` would fail. `CHECK` is an
//!   `assert!`, and the constructors and accessors that have it have a `# Panics`
//!   note.
//! - [`auth_factor`] reads `Time::Now()` from the system clock.
//! - Binary data is kept as `Vec<u8>`: the DER public key of a smart card and the
//!   mediator public key. Salts and labels are `String`.
//! - `StrongAlias` types are newtypes with `value()`, `new()` and `into_inner()`.
//! - The request wrapper copies the URL, which the C++ keeps as a `string_view`.
//! - [`spotlight_frame_consumer`] copies the pixels of the frame into the bitmap. If
//!   the frame does not fit its bitmap, the bitmap is the empty default one.
//! - `carrier_lock_common::Result` is named as in C++, so it hides `std::result::Result`
//!   inside that module only.
//! - `kMaxValue` constants are `MAX_VALUE`.
//! - `operator<<` of `HermesResponseStatus` is `Display`.

pub mod action_performer;
pub mod attestation_constants;
pub mod audio_devices_pref_handler_stub;
pub mod auth_factor;
pub mod babel_orca_controller;
pub mod boca_session_util;
pub mod campaigns_constants;
pub mod campaigns_manager_client;
pub mod carrier_lock_common;
pub mod cryptohome_common_types;
pub mod cryptohome_constants;
pub mod cryptohome_key_delegate_constants;
pub mod fwupd_dbus_constants;
pub mod fwupd_device;
pub mod fwupd_properties;
pub mod fwupd_request;
pub mod fwupd_update;
pub mod hermes_constants;
pub mod hermes_response_status;
pub mod invalidation_service_delegate;
pub mod policy_descriptor;
pub mod recovery_types;
pub mod request_data_wrapper;
pub mod screen_presenter_factory;
pub mod spotlight_constants;
pub mod spotlight_frame_consumer;
pub mod student_screen_presenter;
pub mod tachyon_authed_client;
pub mod tachyon_constants;
pub mod tachyon_request_data_provider;
pub mod teacher_screen_presenter;
