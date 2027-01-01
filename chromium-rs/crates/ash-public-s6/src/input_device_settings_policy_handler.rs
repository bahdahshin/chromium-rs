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

#[cfg(test)]
mod tests {
    use super::*;
    use ash_constants_s2::ash_pref_names as prefs;
    use chromium_base::observers::ObserverList;
    use chromium_base::value::Dict;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::{Cell, RefCell};

    // `ui::mojom::ExtendedFkeysModifier`, from
    // `ui/events/ash/mojom/extended_fkeys_modifier.mojom`.
    const FKEY_DISABLED: i32 = 0;
    const FKEY_ALT: i32 = 1;
    const FKEY_CTRL_SHIFT: i32 = 3;

    // `ui::mojom::SixPackShortcutModifier`, from
    // `ui/events/ash/mojom/six_pack_shortcut_modifier.mojom`.
    const SIX_PACK_NONE: i32 = 0;
    const SIX_PACK_ALT: i32 = 1;
    const SIX_PACK_SEARCH: i32 = 2;

    /// An in-memory pref store. It serves as the managed, recommended and user
    /// store of a test service. `set` notifies the observers, as the C++
    /// `TestingPrefServiceSimple::SetManagedPref` does.
    #[derive(Default)]
    struct FakePrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl FakePrefStore {
        fn set(&self, key: &str, value: Value) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }
    }

    impl PrefStore for FakePrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for FakePrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for FakePrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A pref service with its managed and recommended stores.
    struct TestService {
        service: Rc<PrefService>,
        managed: Rc<FakePrefStore>,
        recommended: Rc<FakePrefStore>,
    }

    /// `TestingPrefServiceSimple`: registers `defaults` with their default
    /// values, and builds the service from in-memory stores.
    fn make_service(defaults: &[(&str, Value)]) -> TestService {
        let registry = PrefRegistry::new();
        for (name, default_value) in defaults {
            registry.register_preference(
                name,
                default_value.clone(),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        }
        let managed = Rc::new(FakePrefStore::default());
        let recommended = Rc::new(FakePrefStore::default());
        let user: Rc<dyn PersistentPrefStore> = Rc::new(FakePrefStore::default());
        let managed_store: Rc<dyn PrefStore> = managed.clone();
        let recommended_store: Rc<dyn PrefStore> = recommended.clone();
        let mut factory = PrefServiceFactory::default();
        factory.set_managed_prefs(Some(managed_store));
        factory.set_recommended_prefs(Some(recommended_store));
        factory.set_user_prefs(Some(user));
        TestService {
            service: factory.create(Rc::new(registry)),
            managed,
            recommended,
        }
    }

    /// The test fixture of `InputDeviceSettingsPolicyHandlerTest`.
    struct Fixture {
        local_state: TestService,
        pref_service: TestService,
        handler: Rc<InputDeviceSettingsPolicyHandler>,
        keyboard_changes: Rc<Cell<u32>>,
        mouse_changes: Rc<Cell<u32>>,
    }

    impl Fixture {
        /// `SetUp()`.
        fn new() -> Self {
            let local_state = make_service(&[
                (prefs::OWNER_PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(false)),
                (
                    prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
                    Value::Bool(false),
                ),
            ]);
            let pref_service = make_service(&[
                (prefs::SEND_FUNCTION_KEYS, Value::Bool(false)),
                (prefs::PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(false)),
                (prefs::F11_KEY_MODIFIER, Value::Int(FKEY_DISABLED)),
                (prefs::F12_KEY_MODIFIER, Value::Int(FKEY_DISABLED)),
                (prefs::HOME_AND_END_KEYS_MODIFIER, Value::Int(SIX_PACK_NONE)),
                (
                    prefs::PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER,
                    Value::Int(SIX_PACK_NONE),
                ),
                (prefs::DELETE_KEY_MODIFIER, Value::Int(SIX_PACK_NONE)),
                (prefs::INSERT_KEY_MODIFIER, Value::Int(SIX_PACK_NONE)),
            ]);
            let keyboard_changes = Rc::new(Cell::new(0));
            let mouse_changes = Rc::new(Cell::new(0));
            let keyboard_counter = keyboard_changes.clone();
            let mouse_counter = mouse_changes.clone();
            let keyboard_callback: EnterprisePolicyCallback =
                Rc::new(move || keyboard_counter.set(keyboard_counter.get() + 1));
            let mouse_callback: EnterprisePolicyCallback =
                Rc::new(move || mouse_counter.set(mouse_counter.get() + 1));
            let handler = InputDeviceSettingsPolicyHandler::new(keyboard_callback, mouse_callback);
            Self {
                local_state,
                pref_service,
                handler,
                keyboard_changes,
                mouse_changes,
            }
        }

        /// `Initialize(local_state, pref_service)`.
        fn initialize(&self) {
            self.handler.initialize(
                Some(&self.local_state.service),
                Some(&self.pref_service.service),
            );
        }

        fn keyboard_changes(&self) -> u32 {
            self.keyboard_changes.get()
        }

        fn mouse_changes(&self) -> u32 {
            self.mouse_changes.get()
        }
    }

    /// The policy of a test that expects one. A null policy fails the test.
    fn present<T>(policy: &Option<T>) -> &T {
        match policy {
            Some(policy) => policy,
            None => panic!("the policy is null"),
        }
    }

    #[test]
    fn keyboard_no_policy() {
        let fx = Fixture::new();
        fx.initialize();
        let policies = fx.handler.keyboard_policies();
        assert!(policies.top_row_are_fkeys_policy.is_none());
        assert!(policies.enable_meta_fkey_rewrites_policy.is_none());
        assert!(policies.f11_key_policy.is_none());
        assert!(policies.f12_key_policy.is_none());
        assert!(policies.home_and_end_keys_policy.is_none());
        assert!(policies.page_up_and_page_down_keys_policy.is_none());
        assert!(policies.delete_key_policy.is_none());
        assert!(policies.insert_key_policy.is_none());
    }

    #[test]
    fn keyboard_managed_policy() {
        let fx = Fixture::new();
        fx.pref_service
            .managed
            .set(prefs::SEND_FUNCTION_KEYS, Value::Bool(false));
        fx.local_state.managed.set(
            prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
            Value::Bool(false),
        );
        fx.pref_service
            .managed
            .set(prefs::F11_KEY_MODIFIER, Value::Int(FKEY_CTRL_SHIFT));
        fx.pref_service
            .managed
            .set(prefs::F12_KEY_MODIFIER, Value::Int(FKEY_ALT));
        fx.pref_service
            .managed
            .set(prefs::HOME_AND_END_KEYS_MODIFIER, Value::Int(SIX_PACK_ALT));
        fx.pref_service.managed.set(
            prefs::PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER,
            Value::Int(SIX_PACK_ALT),
        );
        fx.pref_service
            .managed
            .set(prefs::DELETE_KEY_MODIFIER, Value::Int(SIX_PACK_ALT));
        fx.pref_service
            .managed
            .set(prefs::INSERT_KEY_MODIFIER, Value::Int(SIX_PACK_SEARCH));
        fx.initialize();

        {
            let policies = fx.handler.keyboard_policies();
            let top_row = present(&policies.top_row_are_fkeys_policy);
            assert_eq!(top_row.policy_status, PolicyStatus::Managed);
            assert!(!top_row.value);
        }
        assert_eq!(fx.keyboard_changes(), 0);

        fx.pref_service
            .managed
            .set(prefs::SEND_FUNCTION_KEYS, Value::Bool(true));
        {
            let policies = fx.handler.keyboard_policies();
            let top_row = present(&policies.top_row_are_fkeys_policy);
            assert_eq!(top_row.policy_status, PolicyStatus::Managed);
            assert!(top_row.value);
            assert_eq!(fx.keyboard_changes(), 1);
            let meta = present(&policies.enable_meta_fkey_rewrites_policy);
            assert_eq!(meta.policy_status, PolicyStatus::Managed);
            assert!(!meta.value);
        }
        assert_eq!(fx.keyboard_changes(), 1);

        fx.local_state.managed.set(
            prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
            Value::Bool(true),
        );
        {
            let policies = fx.handler.keyboard_policies();
            let meta = present(&policies.enable_meta_fkey_rewrites_policy);
            assert_eq!(meta.policy_status, PolicyStatus::Managed);
            assert!(meta.value);
        }
        assert_eq!(fx.keyboard_changes(), 2);

        {
            let policies = fx.handler.keyboard_policies();
            let f11 = present(&policies.f11_key_policy);
            assert_eq!(f11.policy_status, PolicyStatus::Managed);
            assert_eq!(f11.value, FKEY_CTRL_SHIFT);
        }
        fx.pref_service
            .managed
            .set(prefs::F11_KEY_MODIFIER, Value::Int(FKEY_ALT));
        assert_eq!(
            present(&fx.handler.keyboard_policies().f11_key_policy).value,
            FKEY_ALT
        );
        assert_eq!(fx.keyboard_changes(), 3);

        {
            let policies = fx.handler.keyboard_policies();
            let f12 = present(&policies.f12_key_policy);
            assert_eq!(f12.policy_status, PolicyStatus::Managed);
            assert_eq!(f12.value, FKEY_ALT);
        }
        fx.pref_service
            .managed
            .set(prefs::F12_KEY_MODIFIER, Value::Int(FKEY_CTRL_SHIFT));
        assert_eq!(
            present(&fx.handler.keyboard_policies().f12_key_policy).value,
            FKEY_CTRL_SHIFT
        );
        assert_eq!(fx.keyboard_changes(), 4);

        {
            let policies = fx.handler.keyboard_policies();
            let home = present(&policies.home_and_end_keys_policy);
            assert_eq!(home.policy_status, PolicyStatus::Managed);
            assert_eq!(home.value, SIX_PACK_ALT);
        }
        fx.pref_service.managed.set(
            prefs::HOME_AND_END_KEYS_MODIFIER,
            Value::Int(SIX_PACK_SEARCH),
        );
        assert_eq!(
            present(&fx.handler.keyboard_policies().home_and_end_keys_policy).value,
            SIX_PACK_SEARCH
        );
        assert_eq!(fx.keyboard_changes(), 5);

        {
            let policies = fx.handler.keyboard_policies();
            let page = present(&policies.page_up_and_page_down_keys_policy);
            assert_eq!(page.policy_status, PolicyStatus::Managed);
            assert_eq!(page.value, SIX_PACK_ALT);
        }
        fx.pref_service.managed.set(
            prefs::PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER,
            Value::Int(SIX_PACK_SEARCH),
        );
        assert_eq!(
            present(
                &fx.handler
                    .keyboard_policies()
                    .page_up_and_page_down_keys_policy
            )
            .value,
            SIX_PACK_SEARCH
        );
        assert_eq!(fx.keyboard_changes(), 6);

        {
            let policies = fx.handler.keyboard_policies();
            let delete = present(&policies.delete_key_policy);
            assert_eq!(delete.policy_status, PolicyStatus::Managed);
            assert_eq!(delete.value, SIX_PACK_ALT);
        }
        fx.pref_service
            .managed
            .set(prefs::DELETE_KEY_MODIFIER, Value::Int(SIX_PACK_SEARCH));
        assert_eq!(
            present(&fx.handler.keyboard_policies().delete_key_policy).value,
            SIX_PACK_SEARCH
        );
        assert_eq!(fx.keyboard_changes(), 7);

        {
            let policies = fx.handler.keyboard_policies();
            let insert = present(&policies.insert_key_policy);
            assert_eq!(insert.policy_status, PolicyStatus::Managed);
            assert_eq!(insert.value, SIX_PACK_SEARCH);
        }
        fx.pref_service
            .managed
            .set(prefs::INSERT_KEY_MODIFIER, Value::Int(SIX_PACK_NONE));
        assert_eq!(
            present(&fx.handler.keyboard_policies().insert_key_policy).value,
            SIX_PACK_NONE
        );
        assert_eq!(fx.keyboard_changes(), 8);
    }

    #[test]
    fn keyboard_recommended_policy() {
        let fx = Fixture::new();
        fx.pref_service
            .recommended
            .set(prefs::SEND_FUNCTION_KEYS, Value::Bool(false));
        fx.pref_service
            .recommended
            .set(prefs::HOME_AND_END_KEYS_MODIFIER, Value::Int(SIX_PACK_ALT));
        fx.pref_service.recommended.set(
            prefs::PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER,
            Value::Int(SIX_PACK_ALT),
        );
        fx.pref_service
            .recommended
            .set(prefs::DELETE_KEY_MODIFIER, Value::Int(SIX_PACK_ALT));
        fx.pref_service
            .recommended
            .set(prefs::INSERT_KEY_MODIFIER, Value::Int(SIX_PACK_NONE));
        fx.local_state.recommended.set(
            prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
            Value::Bool(false),
        );
        fx.pref_service
            .recommended
            .set(prefs::F11_KEY_MODIFIER, Value::Int(FKEY_ALT));
        fx.pref_service
            .recommended
            .set(prefs::F12_KEY_MODIFIER, Value::Int(FKEY_ALT));
        fx.initialize();

        {
            let policies = fx.handler.keyboard_policies();
            let top_row = present(&policies.top_row_are_fkeys_policy);
            assert_eq!(top_row.policy_status, PolicyStatus::Recommended);
            assert!(!top_row.value);
        }
        assert_eq!(fx.keyboard_changes(), 0);

        fx.pref_service
            .recommended
            .set(prefs::SEND_FUNCTION_KEYS, Value::Bool(true));
        {
            let policies = fx.handler.keyboard_policies();
            let top_row = present(&policies.top_row_are_fkeys_policy);
            assert_eq!(top_row.policy_status, PolicyStatus::Recommended);
            assert!(top_row.value);
            assert_eq!(
                present(&policies.f11_key_policy).policy_status,
                PolicyStatus::Recommended
            );
            assert_eq!(
                present(&policies.f12_key_policy).policy_status,
                PolicyStatus::Recommended
            );
            assert_eq!(
                present(&policies.home_and_end_keys_policy).policy_status,
                PolicyStatus::Recommended
            );
            assert_eq!(
                present(&policies.delete_key_policy).policy_status,
                PolicyStatus::Recommended
            );
            assert_eq!(
                present(&policies.insert_key_policy).policy_status,
                PolicyStatus::Recommended
            );
            assert_eq!(
                present(&policies.page_up_and_page_down_keys_policy).policy_status,
                PolicyStatus::Recommended
            );
            let meta = present(&policies.enable_meta_fkey_rewrites_policy);
            assert_eq!(meta.policy_status, PolicyStatus::Recommended);
            assert!(!meta.value);
        }
        assert_eq!(fx.keyboard_changes(), 1);

        fx.local_state.recommended.set(
            prefs::DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED,
            Value::Bool(true),
        );
        {
            let policies = fx.handler.keyboard_policies();
            let meta = present(&policies.enable_meta_fkey_rewrites_policy);
            assert_eq!(meta.policy_status, PolicyStatus::Recommended);
            assert!(meta.value);
        }
        assert_eq!(fx.keyboard_changes(), 2);
    }

    #[test]
    fn mouse_no_policy() {
        let fx = Fixture::new();
        fx.initialize();
        assert!(fx.handler.mouse_policies().swap_right_policy.is_none());
    }

    #[test]
    fn mouse_managed_policy() {
        let fx = Fixture::new();
        fx.pref_service
            .managed
            .set(prefs::PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(false));
        fx.initialize();

        {
            let policies = fx.handler.mouse_policies();
            let swap = present(&policies.swap_right_policy);
            assert_eq!(swap.policy_status, PolicyStatus::Managed);
            assert!(!swap.value);
        }
        assert_eq!(fx.mouse_changes(), 0);

        fx.pref_service
            .managed
            .set(prefs::PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(true));
        {
            let policies = fx.handler.mouse_policies();
            let swap = present(&policies.swap_right_policy);
            assert_eq!(swap.policy_status, PolicyStatus::Managed);
            assert!(swap.value);
        }
        assert_eq!(fx.mouse_changes(), 1);
    }

    #[test]
    fn mouse_recommended_policy() {
        let fx = Fixture::new();
        fx.pref_service
            .recommended
            .set(prefs::PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(false));
        fx.initialize();

        {
            let policies = fx.handler.mouse_policies();
            let swap = present(&policies.swap_right_policy);
            assert_eq!(swap.policy_status, PolicyStatus::Recommended);
            assert!(!swap.value);
        }
        assert_eq!(fx.mouse_changes(), 0);

        fx.pref_service
            .recommended
            .set(prefs::PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(true));
        {
            let policies = fx.handler.mouse_policies();
            let swap = present(&policies.swap_right_policy);
            assert_eq!(swap.policy_status, PolicyStatus::Recommended);
            assert!(swap.value);
        }
        assert_eq!(fx.mouse_changes(), 1);
    }

    #[test]
    fn mouse_login_screen_policy() {
        let fx = Fixture::new();
        fx.local_state
            .managed
            .set(prefs::OWNER_PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(false));
        fx.handler.initialize(Some(&fx.local_state.service), None);

        {
            let policies = fx.handler.mouse_policies();
            let swap = present(&policies.swap_right_policy);
            assert_eq!(swap.policy_status, PolicyStatus::Managed);
            assert!(!swap.value);
        }
        assert_eq!(fx.mouse_changes(), 0);

        fx.local_state
            .managed
            .set(prefs::OWNER_PRIMARY_MOUSE_BUTTON_RIGHT, Value::Bool(true));
        {
            let policies = fx.handler.mouse_policies();
            let swap = present(&policies.swap_right_policy);
            assert_eq!(swap.policy_status, PolicyStatus::Managed);
            assert!(swap.value);
        }
        assert_eq!(fx.mouse_changes(), 1);
    }
}
