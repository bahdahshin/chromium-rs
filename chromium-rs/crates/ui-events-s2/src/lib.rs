// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `ui/events` in this slice.
//!
//! Covered C++ files:
//!
//! - `ui/events/keycodes/keysym_to_unicode.h` and `.cc`: `keysym_to_unicode`.
//! - `ui/events/ozone/evdev/input_device_settings_evdev.h` and `.cc`:
//!   `input_device_settings_evdev`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `keysym_to_unicode.h`: the `KEYCODES_X_EXPORT` macro, which is a symbol
//!   visibility annotation and has no Rust form.
//! - `input_device_settings_evdev.h`: the `COMPONENT_EXPORT(EVDEV)` annotation,
//!   for the same reason.
//! - `input_device_settings_evdev.cc`: the `ash/constants/ash_features.h`
//!   include is not used. The C++ file does not use any symbol from it.
//!
//! ## Tests not ported
//!
//! None. The C++ directory has no unit test for these two files. The tests of
//! this crate were written from the C++ code and the values in its table.
//!
//! ## Differences from the C++
//!
//! - `keysym_to_unicode`: the X keysym values are taken from the system
//!   `/usr/include/X11/keysymdef.h`, `XF86keysym.h` and `Sunkeysym.h`, because
//!   `third_party/x11proto/keysymdef.h` is not in the source tree. Every
//!   `XK_` name of the table was found there, and no value was made up. The
//!   values were not compared with the Chromium copy of the header.
//! - `keysym_to_unicode`: the table is a Rust array of
//!   `KeysymToUnicodeEntry`, in the order of the C++ table. That is the name
//!   of the C++ struct `KeysymToUnicode`, which is renamed because the C++
//!   class `KeySymToUnicode` has the same name with another capital letter.
//! - `keysym_to_unicode`: the C++ `base::NoDestructor` singleton is a
//!   `std::sync::OnceLock`.
//! - `input_device_settings_evdev`: the C++ constructor reads the feature flag
//!   from the global `base::FeatureList`. Here `with_features` takes the
//!   `FeatureList` as an argument, and `new()` uses the default feature states
//!   of the Linux build.
//! - `input_device_settings_evdev`: the C++ `ShouldEnablePerDeviceSettings`
//!   depends on `BUILDFLAG(IS_CHROMEOS)`. Here the build is a parameter,
//!   `is_chromeos`, of `with_features`. Both builds are ported.
//! - `input_device_settings_evdev`: the C++ maps are `mutable`, so a const
//!   getter can add an entry. Here a const getter returns a default value
//!   without storing it. The values seen through the getters are the same.
//! - `input_device_settings_evdev`: the C++ `const` and non-`const` getters
//!   are separate Rust methods with the suffix `_mut` on the non-`const` ones,
//!   for example `get_touchpad_settings` and `get_touchpad_settings_mut`.
//! - `input_device_settings_evdev`: `internal_keyboard_allowed_keys` holds the
//!   `uint32_t` values of `ui::DomCode`. The `DomCode` type is not in any crate
//!   of this port.
//! - `input_device_settings_evdev`: the settings structs derive `Clone`, which
//!   is the C++ copy constructor, and have `Default` values that are the
//!   default member initializers of the C++ structs.

pub mod input_device_settings_evdev;
pub mod keysym_to_unicode;
