// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `chrome/installer/setup`, and of the
//! device and service code that the same slice covers.
//!
//! # C++ files it covers
//!
//! - `chrome/installer/setup/configure_app_container_sandbox.{h,cc}`
//! - `chrome/installer/setup/last_breaking_installer_version.{h,cc}`
//! - `chrome/installer/setup/modify_params.h`
//! - `chrome/installer/setup/scoped_thread_pool.{h,cc}`
//! - `chrome/installer/util/delete_after_reboot_helper.{h,cc}`
//! - `chrome/installer/util/html_dialog.h`
//! - `chrome/installer/util/registry_util.{h,cc}`
//! - `chrome/installer/util/self_cleaning_temp_dir.{h,cc}`
//! - `chrome/services/readaloud/decoded_audio_segment.{h,cc}`
//! - `chrome/services/readaloud/word_timing.h`
//! - `chrome/services/speech/audio_source_consumer.h`
//! - `device/bluetooth/dbus/bluetooth_le_advertising_manager_client.{h,cc}`
//! - `device/fido/enclave/types.{h,cc}`
//! - `device/fido/fido_discovery_base.{h,cc}`
//! - `device/fido/json_request.{h,cc}`
//! - `device/fido/public/authenticator_selection_criteria.{h,cc}`
//!
//! # Not ported
//!
//! - `installer::EulaHTMLDialog` and `installer::CreateNativeHTMLDialog`
//!   (`chrome/installer/util/html_dialog.cc`) are not in this slice. Only
//!   their interfaces are declared, as `EulaHtmlDialog` and
//!   `HtmlDialogFactory` in `chrome::installer::util::html_dialog`. No
//!   implementation is provided.
//! - The `#ifndef NDEBUG` block in `MoveFileEx` of
//!   `delete_after_reboot_helper.cc` only writes a debug log, so it is left
//!   out.
//! - Windows operating system calls are not made directly. They go through
//!   the `WindowsApi` trait in `windows_api` and `AppContainerApi` in
//!   `chrome::installer::setup::configure_app_container_sandbox`. No
//!   implementation of either trait talks to Windows in this crate.
//!
//! # Tests not ported
//!
//! No C++ test is left out. All 19 C++ `TEST`s are ported. Each one has a
//! Rust test of the same name, or the same name with a `test_` prefix
//! where the C++ name is not a valid Rust name. Tests that need the real
//! Windows registry, file system or administrator rights run against
//! `test_support::FakeWindows` and `test_support::TempDir` instead. There
//! is one extra Rust test, `every_path_is_tried_after_a_failure`, which
//! checks behavior the C++ tests do not cover.
//!
//! # Differences from the C++
//!
//! - Windows-only code is ported without `other-system` markers. The C++
//!   files have no preprocessor condition that excludes Linux, so the port
//!   keeps the logic and puts the OS calls behind traits.
//! - `base::FilePath` and `std::wstring` are `&str` or `String` here. Paths
//!   are treated as UTF-8. Registry data is `Vec<u8>` in the UTF-16LE form
//!   that the registry stores. An odd last byte is ignored, as in the C++
//!   code. A value that does not end with two NUL units, or that is not
//!   UTF-16, fails with `E_INVALIDARG` in `multi_sz_bytes_to_string_array`.
//! - `base::OnceCallback` is `Box<dyn FnOnce>`. A nullable callback is
//!   `Option`. `RefCountedThreadSafe` objects are `Rc` in this crate,
//!   because the audio buffer type does not implement `Send`.
//! - `base::ThreadPoolInstance` is the `ThreadPoolInstance` trait in
//!   `chrome::installer::setup::scoped_thread_pool`.
//! - `base::CommandLine::FromString` is not in chromium-base.
//!   `program_of_command_line` in `registry_util` reads the program with the
//!   quote and backslash rules of `CommandLineToArgvW`.
//! - `ProgramCompare`, `SelfCleaningTempDir` and the delete-after-reboot
//!   functions take a `WindowsApi` argument. The C++ code calls the Windows
//!   API directly.
//! - `base::win::RegKey` with a create access mask (`KEY_SET_VALUE`,
//!   `KEY_CREATE_SUB_KEY` or `KEY_CREATE_LINK`) is `reg_create`. Any other
//!   mask is `reg_open`. This follows `base/win/registry.cc`. Only
//!   `remove_from_moves_pending_reboot` uses the constructor form.
//! - `base::DeletePathRecursively` returns true for a missing path. The
//!   Rust `delete_path_recursively` does the same.
//! - `ModifyParams` uses type parameters for `InstallerState`,
//!   `InstallationState` and `Version`, which are not ported in this slice.
//! - `FidoDiscoveryBase` stores its observer as a `Weak` reference. The
//!   event stream's callback holds a `Weak` reference to the stream's shared
//!   state, so there are no reference cycles.
//! - Bluetooth calls go through `BluezDBusClient` from
//!   `device_bluetooth_s1::dbus::bluez_dbus_client`, and the BlueZ names
//!   are copied as constants because the `cros_system_api` header is not
//!   ported.
//! - `DecodedAudioSegment` keeps an `Option<Rc<AudioBuffer>>`. The C++ type
//!   uses `scoped_refptr`.
//!
//! # Missing dependencies
//!
//! `InstallerState`, `InstallationState`, `base::Version`,
//! `FidoAuthenticator` (the type parameter `A`), the `cros_system_api`
//! `service_constants.h` names, and the Windows API that backs `WindowsApi`
//! and `AppContainerApi`.

pub mod chrome;
pub mod device;
pub mod windows_api;

#[cfg(test)]
mod test_support;
