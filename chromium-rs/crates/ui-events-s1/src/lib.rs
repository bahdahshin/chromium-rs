// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `ui/events` in this slice.
//!
//! Covered C++ files:
//!
//! - `ui/events/devices/input_device.h` and `input_device.cc`: `input_device`.
//! - `ui/events/event_constants.h`: `event_constants`.
//! - `ui/events/gesture_detection/gesture_listeners.h` and `.cc`:
//!   `gesture_listeners`.
//! - `ui/events/keycodes/keyboard_codes_posix.h`: `keyboard_codes_posix`.
//! - `ui/events/keycodes/xkb_keysym.h`: `xkb_keysym`.
//! - `ui/events/keycodes/dom_us_layout_data.h`: `dom_us_layout_data`.
//! - `ui/events/ozone/features.h` and `features.cc`: `ozone_features`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `xkb_keysym.h`: the four keysyms `XKB_KEY_dead_lowline`,
//!   `XKB_KEY_dead_aboveverticalline`, `XKB_KEY_dead_belowverticalline` and
//!   `XKB_KEY_dead_longsolidusoverlay` are not written. Their `XK_` values are
//!   in no header of the source tree or of the system, so no value was made up.
//! - `xkb_keysym.h`: the `BUILDFLAG(USE_XKBCOMMON)` branch, which includes the
//!   xkbcommon headers, is not written. Only the X11 branch is, and its values
//!   were not compared with the xkbcommon headers, which are not in the tree.
//! - `xkb_keysym.h`: the X11 values come from the system `keysymdef.h`,
//!   `XF86keysym.h` and `Sunkeysym.h`, because `third_party/x11proto/keysymdef.h`
//!   is not in the source tree.
//! - `dom_us_layout_data.h`: the tables are keyed by `ui::DomCode` and
//!   `ui::DomKey`, which no crate has as `ui` types. See "Differences from the
//!   C++".
//!
//! ## Tests not ported
//!
//! None. All tests of `ui/events/devices/input_device_unittest.cc` are ported
//! (`TestDescription` and `InputDeviceTypeDescriptions`).
//!
//! ## Differences from the C++
//!
//! - `ui::InputDevice::type` is the field `device_type`. The C++ `virtual
//!   DescribeForLog` is a method, since no subclass exists in Rust.
//!   `DescribeForLog` writes to a `std::io::Write`, not an `std::ostream`, and
//!   writes the sys path as its raw bytes.
//! - `ui::InputDeviceType` is a newtype over `i32` with the four values as
//!   constants, because the C++ enum takes any `int`. The unknown value is
//!   formatted as `static_cast<unsigned int>` does.
//! - `base::FilePath` is `std::path::PathBuf`.
//! - `ui::GestureListener` and `ui::DoubleTapListener` are traits. The
//!   `ui::MotionEvent` class is in no crate yet, so `MotionEvent` is a marker
//!   trait in `gesture_listeners`, and the methods take `&dyn MotionEvent`.
//! - The C++ `base::Feature` globals are `static`s. Their states and
//!   parameters are read from an explicit `chromium_base::feature::FeatureList`.
//!   Feature names are the C++ names without the `k`.
//! - The enums that are used as bit flags (`EventFlags`, `KeyEventFlags`,
//!   `MouseEventFlags`, `TouchEventFlags`, `EventResult`, `EventPhase`,
//!   `EventDeviceId`, `KeyboardCode`) are type aliases with one constant for
//!   each value, because some values are shared between names (VKEY_KANA and
//!   VKEY_HANGUL). Enums that the C++ uses as values (`ScrollEventPhase`,
//!   `EventMomentumPhase`, `EventPointerType`, `GestureDeviceType`,
//!   `GestureScrollRailsMode`) are Rust enums.
//! - `BUILDFLAG` branches: the constants of both sides are defined. For
//!   example `EF_PLATFORM_ACCELERATOR_APPLE` and `EF_PLATFORM_ACCELERATOR_OTHER`
//!   with `EF_PLATFORM_ACCELERATOR` = the Linux value, and
//!   `EF_MAX_KEY_EVENT_FLAGS_VALUE_CHROMEOS` and `..._LINUX`. The ChromeOS-only
//!   `VKEY_` entries and `EF_IS_CUSTOMIZED_FROM_BUTTON` are defined too.
//! - `dom_us_layout_data.h`: the tables keep the C++ names, the values and the
//!   order. A function takes a lookup from name to `DomCode` or `DomKey`, and
//!   returns `UnknownDomName` for a name it does not know. Both POSIX and
//!   ChromeOS blocks are included, and the header has no other branches.
//! - `ui::kEnableFakeMouseHeuristic` is enabled by default, as in the C++.
//!   The other features are disabled by default.

pub mod dom_us_layout_data;
pub mod event_constants;
pub mod gesture_listeners;
pub mod input_device;
pub mod keyboard_codes_posix;
pub mod ozone_features;
pub mod xkb_keysym;
