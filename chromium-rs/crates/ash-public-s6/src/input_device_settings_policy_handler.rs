// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/system/input_device_settings/input_device_settings_policy_handler.h`
//! and `.cc`: reads the enterprise policies of the keyboard and mouse settings
//! from the preferences, and calls a callback when they change.
//!
//! The `mojom` policy structs of `ash/public/mojom/input_device_settings.mojom`
//! are defined here, because no crate of this port has them. The `value` of the
//! F-key and six-pack policies is the raw integer of the C++ `static_cast`, so
//! the handler keeps exactly the value that the preference has.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

use ash_constants_s2::ash_pref_names as prefs;
use chromium_base::value::Value;
use components_prefs_s2::pref_change_registrar::{NamedChangeCallback, PrefChangeRegistrar};
use components_prefs_s2::pref_service::PrefService;

/// `mojom::PolicyStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyStatus {
    /// `kManaged`: the policy is set by the administrator.
    Managed,
    /// `kRecommended`: the policy is a recommended value.
    Recommended,
}

/// `mojom::InputDeviceSettingsPolicy`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputDeviceSettingsPolicy {
    pub policy_status: PolicyStatus,
    pub value: bool,
}

/// `mojom::InputDeviceSettingsFkeyPolicy`. `value` is the raw
/// `ui::mojom::ExtendedFkeysModifier` integer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputDeviceSettingsFkeyPolicy {
    pub policy_status: PolicyStatus,
    pub value: i32,
}

/// `mojom::InputDeviceSettingsSixPackKeyPolicy`. `value` is the raw
/// `ui::mojom::SixPackShortcutModifier` integer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputDeviceSettingsSixPackKeyPolicy {
    pub policy_status: PolicyStatus,
    pub value: i32,
}

/// `mojom::KeyboardPolicies`. A `None` field is a null mojom pointer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardPolicies {
    pub top_row_are_fkeys_policy: Option<InputDeviceSettingsPolicy>,
    pub enable_meta_fkey_rewrites_policy: Option<InputDeviceSettingsPolicy>,
    pub f11_key_policy: Option<InputDeviceSettingsFkeyPolicy>,
    pub f12_key_policy: Option<InputDeviceSettingsFkeyPolicy>,
    pub home_and_end_keys_policy: Option<InputDeviceSettingsSixPackKeyPolicy>,
    pub page_up_and_page_down_keys_policy: Option<InputDeviceSettingsSixPackKeyPolicy>,
    pub delete_key_policy: Option<InputDeviceSettingsSixPackKeyPolicy>,
    pub insert_key_policy: Option<InputDeviceSettingsSixPackKeyPolicy>,
}

/// `mojom::MousePolicies`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MousePolicies {
    pub swap_right_policy: Option<InputDeviceSettingsPolicy>,
}

/// `ui::mojom::SixPackShortcutModifier::kAlt`, from
/// `ui/events/ash/mojom/six_pack_shortcut_modifier.mojom`. The insert key must
/// not be set to it.
const SIX_PACK_SHORTCUT_MODIFIER_ALT: i32 = 1;

/// `EnterprisePolicyCallback`: `base::RepeatingClosure`.
pub type EnterprisePolicyCallback = Rc<dyn Fn()>;

/// Returns the service of a `CHECK(pref_service)`.
fn required_service(service: Option<Rc<PrefService>>) -> Rc<PrefService> {
    match service {
        Some(service) => service,
        None => panic!("CHECK(pref_service) failed"),
    }
}

/// `GetBooleanPreferencePolicy`. Returns `None` for a missing preference, or one
/// with neither a managed nor a recommended value.
fn get_boolean_preference_policy(
    pref_service: &PrefService,
    pref_name: &str,
) -> Option<InputDeviceSettingsPolicy> {
    let pref = pref_service.find_preference(pref_name)?;
    if pref.is_managed() {
        let value = expect_bool(pref.get_value(), pref_name);
        return Some(InputDeviceSettingsPolicy {
            policy_status: PolicyStatus::Managed,
            value,
        });
    }
    // Prefs with recommended values use `get_recommended_value` instead of
    // `is_recommended`, which may return false for a pref that has one.
    let value = pref.get_recommended_value()?;
    Some(InputDeviceSettingsPolicy {
        policy_status: PolicyStatus::Recommended,
        value: expect_bool(value, pref_name),
    })
}

/// The status and integer value of an integer preference, for the F-key and
/// six-pack policies. Returns `None` as `get_boolean_preference_policy` does.
fn get_integer_preference_policy(
    pref_service: &PrefService,
    pref_name: &str,
) -> Option<(PolicyStatus, i32)> {
    let pref = pref_service.find_preference(pref_name)?;
    if pref.is_managed() {
        let value = expect_int(pref.get_value(), pref_name);
        return Some((PolicyStatus::Managed, value));
    }
    let value = pref.get_recommended_value()?;
    Some((PolicyStatus::Recommended, expect_int(value, pref_name)))
}

/// `GetFkeyPreferencePolicy`.
fn get_fkey_preference_policy(
    pref_service: &PrefService,
    pref_name: &str,
) -> Option<InputDeviceSettingsFkeyPolicy> {
    get_integer_preference_policy(pref_service, pref_name).map(|(policy_status, value)| {
        InputDeviceSettingsFkeyPolicy {
            policy_status,
            value,
        }
    })
}

/// `GetSixPackKeyPreferencePolicy`. The insert key may not be Alt.
fn get_six_pack_key_preference_policy(
    pref_service: &PrefService,
    pref_name: &str,
) -> Option<InputDeviceSettingsSixPackKeyPolicy> {
    get_integer_preference_policy(pref_service, pref_name).map(|(policy_status, value)| {
        if pref_name == prefs::INSERT_KEY_MODIFIER {
            assert!(
                value != SIX_PACK_SHORTCUT_MODIFIER_ALT,
                "CHECK failed: the insert key may not be Alt"
            );
        }
        InputDeviceSettingsSixPackKeyPolicy {
            policy_status,
            value,
        }
    })
}

/// `CHECK(value->is_bool())`.
fn expect_bool(value: Value, pref_name: &str) -> bool {
    match value {
        Value::Bool(value) => value,
        _ => panic!("CHECK failed: {pref_name} is not a bool"),
    }
}

/// `CHECK(value->is_int())`.
fn expect_int(value: Value, pref_name: &str) -> i32 {
    match value {
        Value::Int(value) => value,
        _ => panic!("CHECK failed: {pref_name} is not an int"),
    }
}

/// `ash::InputDeviceSettingsPolicyHandler`: keeps the keyboard and mouse
/// policies up to date from the user and local state preferences.
///
/// Created with [`InputDeviceSettingsPolicyHandler::new`], which returns an
/// `Rc` because the preference observers refer back to the handler weakly.
pub struct InputDeviceSettingsPolicyHandler {
    self_weak: Weak<Self>,
    keyboard_policy_callback: EnterprisePolicyCallback,
    mouse_policy_callback: EnterprisePolicyCallback,
    keyboard_policies: RefCell<KeyboardPolicies>,
    mouse_policies: RefCell<MousePolicies>,
    /// Tracks the prefs that may be controlled by enterprise policies.
    pref_change_registrar: PrefChangeRegistrar,
    /// Tracks the local state prefs.
    pref_change_registrar_local_state: PrefChangeRegistrar,
    /// Whether the handler was initialized with the user pref service.
    has_user_prefs: Cell<bool>,
}

impl InputDeviceSettingsPolicyHandler {
    /// The C++ constructor.
    pub fn new(
        keyboard_policy_callback: EnterprisePolicyCallback,
        mouse_policy_callback: EnterprisePolicyCallback,
    ) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            keyboard_policy_callback,
            mouse_policy_callback,
            keyboard_policies: RefCell::new(KeyboardPolicies::default()),
            mouse_policies: RefCell::new(MousePolicies::default()),
            pref_change_registrar: PrefChangeRegistrar::default(),
            pref_change_registrar_local_state: PrefChangeRegistrar::default(),
            has_user_prefs: Cell::new(false),
        })
    }

    /// `Initialize`: observes the prefs and reads the current policies. Either
    /// service may be `None`.
    pub fn initialize(
        &self,
        local_state: Option<&Rc<PrefService>>,
        pref_service: Option<&Rc<PrefService>>,
    ) {
        self.has_user_prefs.set(pref_service.is_some());
        if let Some(local_state) = local_state {
            self.pref_change_registrar_local_state.init(local_state);
            // The owner mouse pref is observed only without a user pref service.
            if pref_service.is_none() {
                self.pref_change_registrar_local_state.add(
                    prefs::OWNER_PRIMARY_MOUSE_BUTTON_RIGHT,
                    self.mouse_observer(),
                );
            }
            self.pref_change_registrar_local_state.add(
                prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
                self.keyboard_observer(),
            );
        }
        if let Some(pref_service) = pref_service {
            self.pref_change_registrar.init(pref_service);
            self.pref_change_registrar
                .add(prefs::PRIMARY_MOUSE_BUTTON_RIGHT, self.mouse_observer());
            for pref_name in [
                prefs::SEND_FUNCTION_KEYS,
                prefs::F11_KEY_MODIFIER,
                prefs::F12_KEY_MODIFIER,
                prefs::HOME_AND_END_KEYS_MODIFIER,
                prefs::PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER,
                prefs::DELETE_KEY_MODIFIER,
                prefs::INSERT_KEY_MODIFIER,
            ] {
                self.pref_change_registrar
                    .add(pref_name, self.keyboard_observer());
            }
        }
        self.refresh_keyboard_policies(false);
        self.refresh_mouse_policies(false);
    }

    /// `keyboard_policies()`.
    pub fn keyboard_policies(&self) -> Ref<'_, KeyboardPolicies> {
        self.keyboard_policies.borrow()
    }

    /// `mouse_policies()`.
    pub fn mouse_policies(&self) -> Ref<'_, MousePolicies> {
        self.mouse_policies.borrow()
    }

    /// The observer of the keyboard prefs: `OnKeyboardPoliciesChanged`.
    fn keyboard_observer(&self) -> NamedChangeCallback {
        let weak = self.self_weak.clone();
        Rc::new(move |_pref_name: &str| {
            if let Some(handler) = weak.upgrade() {
                handler.refresh_keyboard_policies(true);
            }
        })
    }

    /// The observer of the mouse prefs: `OnMousePoliciesChanged`.
    fn mouse_observer(&self) -> NamedChangeCallback {
        let weak = self.self_weak.clone();
        Rc::new(move |_pref_name: &str| {
            if let Some(handler) = weak.upgrade() {
                handler.refresh_mouse_policies(true);
            }
        })
    }

    /// `RefreshKeyboardPolicies`.
    fn refresh_keyboard_policies(&self, notify: bool) {
        if self.has_user_prefs.get() {
            if let Some(user_prefs) = self.pref_change_registrar.prefs() {
                let mut policies = self.keyboard_policies.borrow_mut();
                policies.top_row_are_fkeys_policy =
                    get_boolean_preference_policy(&user_prefs, prefs::SEND_FUNCTION_KEYS);
                policies.f11_key_policy =
                    get_fkey_preference_policy(&user_prefs, prefs::F11_KEY_MODIFIER);
                policies.f12_key_policy =
                    get_fkey_preference_policy(&user_prefs, prefs::F12_KEY_MODIFIER);
                policies.home_and_end_keys_policy = get_six_pack_key_preference_policy(
                    &user_prefs,
                    prefs::HOME_AND_END_KEYS_MODIFIER,
                );
                policies.page_up_and_page_down_keys_policy = get_six_pack_key_preference_policy(
                    &user_prefs,
                    prefs::PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER,
                );
                policies.delete_key_policy =
                    get_six_pack_key_preference_policy(&user_prefs, prefs::DELETE_KEY_MODIFIER);
                policies.insert_key_policy =
                    get_six_pack_key_preference_policy(&user_prefs, prefs::INSERT_KEY_MODIFIER);
            }
        }
        if let Some(local_state) = self.pref_change_registrar_local_state.prefs() {
            self.keyboard_policies
                .borrow_mut()
                .enable_meta_fkey_rewrites_policy = get_boolean_preference_policy(
                &local_state,
                prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
            );
        }
        if notify {
            (self.keyboard_policy_callback)();
        }
    }

    /// `RefreshMousePolicies`.
    fn refresh_mouse_policies(&self, notify: bool) {
        let swap_right_policy = if self.has_user_prefs.get() {
            let user_prefs = required_service(self.pref_change_registrar.prefs());
            get_boolean_preference_policy(&user_prefs, prefs::PRIMARY_MOUSE_BUTTON_RIGHT)
        } else {
            let local_state = required_service(self.pref_change_registrar_local_state.prefs());
            get_boolean_preference_policy(&local_state, prefs::OWNER_PRIMARY_MOUSE_BUTTON_RIGHT)
        };
        self.mouse_policies.borrow_mut().swap_right_policy = swap_right_policy;
        if notify {
            (self.mouse_policy_callback)();
        }
    }
}
