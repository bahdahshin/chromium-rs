// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `ui/display/mojom/display_constants_mojom_traits.{h,cc}`:
//!   [`display_constants_mojom_traits`], with the wire types of
//!   `display_constants.mojom` in [`display_constants_mojom`].
//! - `ui/display/types/display_mode.{h,cc}`: [`display_mode`].
//! - `ui/views/accessibility/ax_attribute_changed_callbacks.{h,cc}`:
//!   [`ax_attribute_changed_callbacks`].
//! - `ui/views/style/typography.h`: [`typography`].
//! - `ui/base/ime/ash/extension_ime_util.{h,cc}`: [`extension_ime_util`].
//! - `ui/base/ime/ash/ime_keyboard.{h,cc}`: [`ime_keyboard`].
//! - `ui/base/ime/ash/fake_ime_keyboard.{h,cc}`, which the tests of
//!   `ime_keyboard` use: [`fake_ime_keyboard`].
//! - `ui/ozone/common/features.{h,cc}`: [`ozone_common_features`].
//! - `ui/ozone/platform/drm/common/scoped_drm_types.{h,cc}`:
//!   [`scoped_drm_types`].
//! - `ui/ozone/public/input_controller.h`: [`input_controller`].
//!
//! Short headers that no crate has and that these files use, ported here:
//! `ui/events/devices/stylus_state.h` ([`stylus_state`]) and
//! `ui/events/devices/haptic_touchpad_effects.h`
//! ([`haptic_touchpad_effects`]).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The Windows, Apple, Android and Fuchsia branches are not in the crate. No
//!   function of these files is only for those systems.
//! - `ui/events/keycodes/dom/dom_code.h` (`ui::DomCode`) is not ported. The
//!   [`input_controller::InputController`] trait takes it as an associated type.
//! - `ui/ozone/public/mojom/gesture_properties_service.mojom` is not generated
//!   in `chromium-mojom`. [`input_controller::InputController`] takes its
//!   `mojo::PendingReceiver` as an associated type.
//! - libdrm (`xf86drmMode.h`) is not linked. [`scoped_drm_types`] takes its
//!   free functions through [`scoped_drm_types::DrmFreeFunctions`].
//! - The `base::FreeDeleter` of three drm types is `free(3)` in C++. See
//!   [`scoped_drm_types`].
//!
//! ## Tests not ported
//!
//! None. Every `TEST` of `extension_ime_util_unittest.cc` and `TEST_F` of
//! `ime_keyboard_unittest.cc` is ported: 8 and 3 tests. `typography.h` and
//! `features.cc` have no tests in C++.
//!
//! ## Differences from the C++
//!
//! - `base::FeatureList::IsEnabled` and `FeatureParam::Get` read the list that
//!   the caller passes, not the process-wide list.
//! - The `ImeKeyboard` base class is the trait [`ime_keyboard::ImeKeyboard`]
//!   with a state accessor. Its observers are `Rc<dyn ImeKeyboardObserver>`,
//!   held weakly, as `base::ObserverList` holds them.
//! - `ImeKeyboard::Result` is [`ime_keyboard::ImeKeyboardResult`].
//! - `AXAttributeChangedCallbacks` callbacks receive one `&(attribute, value)`
//!   tuple. The value of a string or list attribute is cloned into the tuple.
//! - `extension_ime_util` takes `&str`. Its byte cuts are made on the bytes, and
//!   a cut inside a multi-byte character gives U+FFFD. `CHECK` is `assert!`.
//! - The branding-dependent extension IDs are both kept. The functions use the
//!   branding of the build, `GOOGLE_CHROME_BRANDING`, which is `false` here.
//! - `InputController::GetAutoRepeatRate` returns its two out-parameters as a
//!   pair.
//! - `ui::DisplayMode` has `clone_mode`, not `Clone`, and `less_than` and
//!   `greater_than`, not `PartialOrd`. Its `Display` is `ToString`.
//! - `display::ModesetFlags` is a `BTreeSet`. Its bitmask is the one of
//!   `base::EnumSet`: bit N is the flag with value N.
//! - `typography.h`: the enums are `u32` constants.
//! - `flat_map` is a `BTreeMap`.
//! - `base::RecordAction("CapsLock_Toggled")` in `ImeKeyboard::SetCapsLockEnabled`
//!   is the trait method [`ime_keyboard::ImeKeyboard::record_user_action`]. The
//!   Rust base crate has no user-action recorder, so each implementation must
//!   supply it. The fake keeps the recorded actions.

pub mod ax_attribute_changed_callbacks;
pub mod display_constants_mojom;
pub mod display_constants_mojom_traits;
pub mod display_mode;
pub mod extension_ime_util;
pub mod fake_ime_keyboard;
pub mod haptic_touchpad_effects;
pub mod ime_keyboard;
pub mod input_controller;
pub mod ozone_common_features;
pub mod scoped_drm_types;
pub mod stylus_state;
pub mod typography;
