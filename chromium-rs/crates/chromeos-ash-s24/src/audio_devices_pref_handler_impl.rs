// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_devices_pref_handler_impl.{h,cc}`.
//!
//! The C++ class keeps its settings in `base::DictValue` members, copies them
//! from and to the local state preferences, and notifies observers. Here the
//! members are `RefCell`s, because the trait methods take `&self`. The class
//! is kept in an `Rc`, so that the pref observers can hold a `Weak` to it.
//!
//! The dictionary helpers at the top of this file follow `base::DictValue`:
//! a key with dots is found only by a dotted path, and a plain key is found
//! only by its whole text.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ash_constants_s2::ash_pref_names::{
    AUDIO_DEVICES_GAIN_PERCENT, AUDIO_DEVICES_LAST_SEEN, AUDIO_DEVICES_MUTE, AUDIO_DEVICES_STATE,
    AUDIO_DEVICES_VOLUME_PERCENT, AUDIO_INPUT_DEVICES_USER_PRIORITY,
    AUDIO_INPUT_DEVICE_PREFERENCE_SET, AUDIO_MOST_RECENT_ACTIVATED_INPUT_DEVICE_IDS,
    AUDIO_MOST_RECENT_ACTIVATED_OUTPUT_DEVICE_IDS, AUDIO_MUTE, AUDIO_OUTPUT_ALLOWED,
    AUDIO_OUTPUT_DEVICES_USER_PRIORITY, AUDIO_OUTPUT_DEVICE_PREFERENCE_SET,
    HANDS_FREE_PROFILE_INPUT_SUPER_RESOLUTION, INPUT_FORCE_RESPECT_UI_GAINS_ENABLED,
    INPUT_KRISP_NOISE_CANCELLATION_ENABLED, INPUT_NOISE_CANCELLATION_ENABLED,
    INPUT_STYLE_TRANSFER_ENABLED, INPUT_VOICE_ISOLATION_ENABLED,
    INPUT_VOICE_ISOLATION_PREFERRED_EFFECT, SPATIAL_AUDIO_ENABLED,
};
use chromeos_ash_s1::audio_device::{
    AudioDevice, AudioDeviceList, AudioDeviceType, USER_PRIORITY_NONE,
};
use chromeos_ash_s1::audio_device_id::{
    get_device_id_string, get_device_set_id_string, get_versioned_device_id_string, parse_device_id,
};
use chromeos_ash_s1::audio_devices_pref_handler::{
    AudioDevicesPrefHandler, DEFAULT_BLUETOOTH_OUTPUT_VOLUME_PERCENT,
    DEFAULT_HDMI_OUTPUT_VOLUME_PERCENT, DEFAULT_INPUT_GAIN_PERCENT, DEFAULT_OUTPUT_VOLUME_PERCENT,
    DEFAULT_USB_OUTPUT_VOLUME_PERCENT,
};
use chromeos_ash_s1::audio_pref_observer::AudioPrefObserver;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_registry_syncable::SYNCABLE_OS_PREF;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;

/// `kPrefMuteOff`.
const PREF_MUTE_OFF: i32 = 0;
/// `kPrefMuteOn`.
const PREF_MUTE_ON: i32 = 1;
/// `kActiveKey`.
const ACTIVE_KEY: &str = "active";
/// `kActivateByUserKey`.
const ACTIVATE_BY_USER_KEY: &str = "activate_by_user";

/// The components of a dotted path, as `base::DictValue`'s `PathSplitter` gives
/// them: a trailing dot does not add an empty component.
fn path_components(path: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = path.split('.').collect();
    if path.ends_with('.') {
        parts.pop();
    }
    parts
}

/// `DictValue::FindByDottedPath`, for a dictionary.
fn find_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    let parts = path_components(path);
    let (last, parents) = parts.split_last()?;
    let mut current = dict;
    for part in parents {
        current = current.get(*part)?.as_dict()?;
    }
    current.get(*last)
}

/// `DictValue::FindDictByDottedPath`.
fn find_dict_by_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Dict> {
    find_by_dotted_path(dict, path)?.as_dict()
}

/// `DictValue::SetByDottedPath`. Missing intermediate dictionaries are created.
/// An intermediate value that is not a dictionary stops the call, and nothing
/// is set.
fn set_by_dotted_path(dict: &mut Dict, path: &str, value: Value) {
    let parts = path_components(path);
    let Some((last, parents)) = parts.split_last() else {
        return;
    };
    let mut current = dict;
    for part in parents {
        if current.get(*part).is_none() {
            current.insert((*part).to_string(), Value::Dict(Dict::new()));
        }
        current = match current.get_mut(*part) {
            Some(Value::Dict(child)) => child,
            _ => return,
        };
    }
    current.insert((*last).to_string(), value);
}

/// `FindDouble`: a whole number is also a double.
fn find_double(dict: &Dict, key: &str) -> Option<f64> {
    dict.get(key).and_then(Value::as_double)
}

/// `FindInt`.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// `FindBool`.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `MigrateDeviceIdInSettings`: moves the settings of the device under its
/// version 1 stable id to `intended_key`. Returns whether it did.
fn migrate_device_id_in_settings(
    settings: &mut Dict,
    intended_key: &str,
    device: &AudioDevice,
) -> bool {
    if device.stable_device_id_version == 1 {
        return false;
    }
    let old_device_id = get_versioned_device_id_string(device, 1);
    let Some(value) = settings.remove(&old_device_id) else {
        return false;
    };
    set_by_dotted_path(settings, intended_key, value);
    true
}

/// The wall clock, as `base::Time::Now()`.
struct SystemClock {
    start: std::time::Instant,
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |elapsed| elapsed.as_secs_f64());
        Time::UNIX_EPOCH + TimeDelta::from_secs_f64(since_epoch)
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_secs_f64(self.start.elapsed().as_secs_f64())
    }
}

/// `AudioDevicesPrefHandlerImpl`.
pub struct AudioDevicesPrefHandlerImpl {
    device_mute_settings: RefCell<Dict>,
    device_volume_settings: RefCell<Dict>,
    device_gain_settings: RefCell<Dict>,
    device_state_settings: RefCell<Dict>,
    input_device_user_priority_settings: RefCell<Dict>,
    output_device_user_priority_settings: RefCell<Dict>,
    input_device_preference_set_settings: RefCell<Dict>,
    output_device_preference_set_settings: RefCell<Dict>,
    most_recent_activated_input_device_ids: RefCell<List>,
    most_recent_activated_output_device_ids: RefCell<List>,
    /// The device-wide preference service. Not owned in C++; shared here.
    local_state: Rc<PrefService>,
    /// The source of `Time::Now()` for the last-seen timestamps.
    clock: Rc<dyn Clock>,
    pref_change_registrar: RefCell<PrefChangeRegistrar>,
    observers: RefCell<Vec<Weak<dyn AudioPrefObserver>>>,
}

impl AudioDevicesPrefHandlerImpl {
    /// The constructor. `local_state` is the device-wide preference service.
    pub fn new(local_state: Rc<PrefService>) -> Rc<Self> {
        Self::new_with_clock(
            local_state,
            Rc::new(SystemClock {
                start: std::time::Instant::now(),
            }),
        )
    }

    /// The constructor with the clock for the last-seen timestamps. The C++
    /// tests replace `Time::Now()` in the same way.
    pub fn new_with_clock(local_state: Rc<PrefService>, clock: Rc<dyn Clock>) -> Rc<Self> {
        let this = Rc::new(Self {
            device_mute_settings: RefCell::new(Dict::new()),
            device_volume_settings: RefCell::new(Dict::new()),
            device_gain_settings: RefCell::new(Dict::new()),
            device_state_settings: RefCell::new(Dict::new()),
            input_device_user_priority_settings: RefCell::new(Dict::new()),
            output_device_user_priority_settings: RefCell::new(Dict::new()),
            input_device_preference_set_settings: RefCell::new(Dict::new()),
            output_device_preference_set_settings: RefCell::new(Dict::new()),
            most_recent_activated_input_device_ids: RefCell::new(List::new()),
            most_recent_activated_output_device_ids: RefCell::new(List::new()),
            local_state,
            clock,
            pref_change_registrar: RefCell::new(PrefChangeRegistrar::default()),
            observers: RefCell::new(Vec::new()),
        });
        this.initialize_pref_observers();
        this.load_devices_mute_pref();
        this.load_devices_volume_pref();
        this.load_devices_gain_pref();
        this.load_input_devices_user_priority_pref();
        this.load_output_devices_user_priority_pref();
        this.load_devices_state_pref();
        this.load_input_device_preference_set_pref();
        this.load_output_device_preference_set_pref();
        this.load_most_recent_activated_input_device_ids_pref();
        this.load_most_recent_activated_output_device_ids_pref();
        this
    }

    /// `InitializePrefObservers`: watches the policy prefs and the voice
    /// isolation prefs.
    fn initialize_pref_observers(self: &Rc<Self>) {
        let registrar = self.pref_change_registrar.borrow();
        registrar.init(&self.local_state);
        let weak = Rc::downgrade(self);
        let policy_weak = weak.clone();
        registrar.add_closure(
            AUDIO_OUTPUT_ALLOWED,
            Rc::new(move || {
                if let Some(this) = policy_weak.upgrade() {
                    this.notify_audio_policy_change();
                }
            }),
        );
        let voice_isolation: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.notify_voice_isolation_change();
            }
        });
        registrar.add_closure(INPUT_VOICE_ISOLATION_ENABLED, voice_isolation.clone());
        registrar.add_closure(
            INPUT_VOICE_ISOLATION_PREFERRED_EFFECT,
            voice_isolation.clone(),
        );
        registrar.add_closure(INPUT_KRISP_NOISE_CANCELLATION_ENABLED, voice_isolation);
    }

    // Load and save methods. Load copies a preference into a member. Save
    // writes a member to its preference.

    fn load_devices_mute_pref(&self) {
        *self.device_mute_settings.borrow_mut() = self.local_state.get_dict(AUDIO_DEVICES_MUTE);
    }

    fn save_devices_mute_pref(&self) {
        self.local_state.set_dict(
            AUDIO_DEVICES_MUTE,
            self.device_mute_settings.borrow().clone(),
        );
    }

    fn load_devices_volume_pref(&self) {
        *self.device_volume_settings.borrow_mut() =
            self.local_state.get_dict(AUDIO_DEVICES_VOLUME_PERCENT);
    }

    fn save_devices_volume_pref(&self) {
        self.local_state.set_dict(
            AUDIO_DEVICES_VOLUME_PERCENT,
            self.device_volume_settings.borrow().clone(),
        );
    }

    fn load_devices_gain_pref(&self) {
        *self.device_gain_settings.borrow_mut() =
            self.local_state.get_dict(AUDIO_DEVICES_GAIN_PERCENT);
    }

    fn save_devices_gain_pref(&self) {
        self.local_state.set_dict(
            AUDIO_DEVICES_GAIN_PERCENT,
            self.device_gain_settings.borrow().clone(),
        );
    }

    fn load_devices_state_pref(&self) {
        *self.device_state_settings.borrow_mut() = self.local_state.get_dict(AUDIO_DEVICES_STATE);
    }

    fn save_devices_state_pref(&self) {
        self.local_state.set_dict(
            AUDIO_DEVICES_STATE,
            self.device_state_settings.borrow().clone(),
        );
    }

    fn load_input_devices_user_priority_pref(&self) {
        *self.input_device_user_priority_settings.borrow_mut() =
            self.local_state.get_dict(AUDIO_INPUT_DEVICES_USER_PRIORITY);
    }

    fn save_input_devices_user_priority_pref(&self) {
        self.local_state.set_dict(
            AUDIO_INPUT_DEVICES_USER_PRIORITY,
            self.input_device_user_priority_settings.borrow().clone(),
        );
    }

    fn load_output_devices_user_priority_pref(&self) {
        *self.output_device_user_priority_settings.borrow_mut() = self
            .local_state
            .get_dict(AUDIO_OUTPUT_DEVICES_USER_PRIORITY);
    }

    fn save_output_devices_user_priority_pref(&self) {
        self.local_state.set_dict(
            AUDIO_OUTPUT_DEVICES_USER_PRIORITY,
            self.output_device_user_priority_settings.borrow().clone(),
        );
    }

    fn load_input_device_preference_set_pref(&self) {
        *self.input_device_preference_set_settings.borrow_mut() =
            self.local_state.get_dict(AUDIO_INPUT_DEVICE_PREFERENCE_SET);
    }

    fn save_input_device_preference_set_pref(&self) {
        self.local_state.set_dict(
            AUDIO_INPUT_DEVICE_PREFERENCE_SET,
            self.input_device_preference_set_settings.borrow().clone(),
        );
    }

    fn load_output_device_preference_set_pref(&self) {
        *self.output_device_preference_set_settings.borrow_mut() = self
            .local_state
            .get_dict(AUDIO_OUTPUT_DEVICE_PREFERENCE_SET);
    }

    fn save_output_device_preference_set_pref(&self) {
        self.local_state.set_dict(
            AUDIO_OUTPUT_DEVICE_PREFERENCE_SET,
            self.output_device_preference_set_settings.borrow().clone(),
        );
    }

    fn save_most_recent_activated_input_device_ids_pref(&self) {
        self.local_state.set_list(
            AUDIO_MOST_RECENT_ACTIVATED_INPUT_DEVICE_IDS,
            self.most_recent_activated_input_device_ids.borrow().clone(),
        );
    }

    fn load_most_recent_activated_input_device_ids_pref(&self) {
        *self.most_recent_activated_input_device_ids.borrow_mut() = self
            .local_state
            .get_list(AUDIO_MOST_RECENT_ACTIVATED_INPUT_DEVICE_IDS);
    }

    fn save_most_recent_activated_output_device_ids_pref(&self) {
        self.local_state.set_list(
            AUDIO_MOST_RECENT_ACTIVATED_OUTPUT_DEVICE_IDS,
            self.most_recent_activated_output_device_ids
                .borrow()
                .clone(),
        );
    }

    fn load_most_recent_activated_output_device_ids_pref(&self) {
        *self.most_recent_activated_output_device_ids.borrow_mut() = self
            .local_state
            .get_list(AUDIO_MOST_RECENT_ACTIVATED_OUTPUT_DEVICE_IDS);
    }

    /// `GetOutputVolumePrefValue`.
    fn get_output_volume_pref_value(&self, device: &AudioDevice) -> f64 {
        let device_id_str = get_device_id_string(device);
        if self
            .device_volume_settings
            .borrow()
            .get(&device_id_str)
            .is_none()
        {
            self.migrate_device_volume_gain_settings(&device_id_str, device);
        }
        find_double(&self.device_volume_settings.borrow(), &device_id_str).unwrap_or(0.0)
    }

    /// `GetInputGainPrefValue`.
    fn get_input_gain_pref_value(&self, device: &AudioDevice) -> f64 {
        let device_id_str = get_device_id_string(device);
        if self
            .device_gain_settings
            .borrow()
            .get(&device_id_str)
            .is_none()
        {
            self.set_input_gain_pref_value(device, DEFAULT_INPUT_GAIN_PERCENT);
        }
        find_double(&self.device_gain_settings.borrow(), &device_id_str).unwrap_or(0.0)
    }

    /// `GetDeviceDefaultOutputVolume`.
    fn get_device_default_output_volume(&self, device: &AudioDevice) -> f64 {
        match device.r#type {
            AudioDeviceType::Bluetooth => DEFAULT_BLUETOOTH_OUTPUT_VOLUME_PERCENT,
            AudioDeviceType::Usb => DEFAULT_USB_OUTPUT_VOLUME_PERCENT,
            AudioDeviceType::Hdmi => DEFAULT_HDMI_OUTPUT_VOLUME_PERCENT,
            _ => DEFAULT_OUTPUT_VOLUME_PERCENT,
        }
    }

    /// `SetOutputVolumePrefValue`.
    fn set_output_volume_pref_value(&self, device: &AudioDevice, value: f64) {
        // Use this opportunity to remove device record under deprecated device ID,
        // if one exists.
        if device.stable_device_id_version == 2 {
            let old_device_id = get_versioned_device_id_string(device, 1);
            self.device_volume_settings
                .borrow_mut()
                .remove(&old_device_id);
        }
        self.device_volume_settings
            .borrow_mut()
            .insert(get_device_id_string(device), Value::from(value));
        self.save_devices_volume_pref();
    }

    /// `SetInputGainPrefValue`.
    fn set_input_gain_pref_value(&self, device: &AudioDevice, value: f64) {
        let device_id = get_device_id_string(device);
        // Use this opportunity to remove input device record from the volume
        // settings.
        let found = self
            .device_volume_settings
            .borrow()
            .get(&device_id)
            .is_some();
        if found {
            self.device_volume_settings.borrow_mut().remove(&device_id);
            self.save_devices_volume_pref();
        }
        self.device_gain_settings
            .borrow_mut()
            .insert(device_id, Value::from(value));
        self.save_devices_gain_pref();
    }

    /// `MigrateDevicesStatePref`.
    fn migrate_devices_state_pref(&self, device_key: &str, device: &AudioDevice) -> bool {
        if !migrate_device_id_in_settings(
            &mut self.device_state_settings.borrow_mut(),
            device_key,
            device,
        ) {
            return false;
        }
        self.save_devices_state_pref();
        true
    }

    /// `MigrateDeviceMuteSettings`.
    fn migrate_device_mute_settings(&self, device_key: &str, device: &AudioDevice) {
        if !migrate_device_id_in_settings(
            &mut self.device_mute_settings.borrow_mut(),
            device_key,
            device,
        ) {
            // If there was no recorded value for the deprecated device ID, use the
            // value from the global mute pref.
            let old_mute = self.local_state.get_integer(AUDIO_MUTE);
            self.device_mute_settings
                .borrow_mut()
                .insert(device_key.to_string(), Value::from(old_mute));
        }
        self.save_devices_mute_pref();
    }

    /// `MigrateDeviceVolumeGainSettings`.
    fn migrate_device_volume_gain_settings(&self, device_key: &str, device: &AudioDevice) {
        // The C++ DCHECKs that the device is an output device.
        debug_assert!(!device.is_input);
        if !migrate_device_id_in_settings(
            &mut self.device_volume_settings.borrow_mut(),
            device_key,
            device,
        ) {
            // If there was no recorded value for the deprecated device ID, use the
            // default volume of the device type.
            let default_volume = self.get_device_default_output_volume(device);
            self.device_volume_settings
                .borrow_mut()
                .insert(device_key.to_string(), Value::from(default_volume));
        }
        self.save_devices_volume_pref();
    }

    /// `NotifyAudioPolicyChange`.
    fn notify_audio_policy_change(&self) {
        for observer in self.live_observers() {
            observer.on_audio_policy_pref_changed();
        }
    }

    /// `NotifyVoiceIsolationChange`.
    fn notify_voice_isolation_change(&self) {
        for observer in self.live_observers() {
            observer.on_voice_isolation_pref_changed();
        }
    }

    /// The observers that are still alive. The list is copied, so that an
    /// observer may add or remove observers while it is notified.
    fn live_observers(&self) -> Vec<Rc<dyn AudioPrefObserver>> {
        let mut observers = self.observers.borrow_mut();
        observers.retain(|observer| observer.strong_count() > 0);
        observers.iter().filter_map(Weak::upgrade).collect()
    }

    /// `RegisterPrefs`: registers the volume, mute, gain, state and policy prefs.
    /// Takes the `PrefRegistry` itself, so that the registry can be handed to a
    /// `PrefService` factory. The C++ takes a `PrefRegistrySimple`, which
    /// wraps this registry and is not owned by the service.
    pub fn register_prefs(registry: &PrefRegistry) {
        let other = RegisteredPrefType::Other;
        let register = |path: &str, default: Value| {
            registry.register_preference(path, default, 0, other);
        };
        register(AUDIO_DEVICES_VOLUME_PERCENT, Value::Dict(Dict::new()));
        register(AUDIO_DEVICES_GAIN_PERCENT, Value::Dict(Dict::new()));
        register(AUDIO_DEVICES_MUTE, Value::Dict(Dict::new()));
        register(AUDIO_DEVICES_STATE, Value::Dict(Dict::new()));
        register(INPUT_VOICE_ISOLATION_PREFERRED_EFFECT, Value::Int(0));
        register(INPUT_VOICE_ISOLATION_ENABLED, Value::Bool(false));
        register(INPUT_KRISP_NOISE_CANCELLATION_ENABLED, Value::Bool(false));
        register(INPUT_NOISE_CANCELLATION_ENABLED, Value::Bool(false));
        register(INPUT_STYLE_TRANSFER_ENABLED, Value::Bool(false));
        register(
            HANDS_FREE_PROFILE_INPUT_SUPER_RESOLUTION,
            Value::Bool(false),
        );
        // Register the prefs backing the audio muting policies. The policy for
        // audio input is handled by kAudioCaptureAllowed in the Chrome media system.
        register(AUDIO_OUTPUT_ALLOWED, Value::Bool(true));
        register(AUDIO_MUTE, Value::Int(PREF_MUTE_OFF));
        register(AUDIO_INPUT_DEVICES_USER_PRIORITY, Value::Dict(Dict::new()));
        register(AUDIO_OUTPUT_DEVICES_USER_PRIORITY, Value::Dict(Dict::new()));
        register(AUDIO_INPUT_DEVICE_PREFERENCE_SET, Value::Dict(Dict::new()));
        register(AUDIO_OUTPUT_DEVICE_PREFERENCE_SET, Value::Dict(Dict::new()));
        register(
            AUDIO_MOST_RECENT_ACTIVATED_INPUT_DEVICE_IDS,
            Value::List(List::new()),
        );
        register(
            AUDIO_MOST_RECENT_ACTIVATED_OUTPUT_DEVICE_IDS,
            Value::List(List::new()),
        );
        register(AUDIO_DEVICES_LAST_SEEN, Value::Dict(Dict::new()));
        register(INPUT_FORCE_RESPECT_UI_GAINS_ENABLED, Value::Bool(false));
        registry.register_preference(
            SPATIAL_AUDIO_ENABLED,
            Value::Bool(true),
            SYNCABLE_OS_PREF,
            other,
        );
    }
}

impl AudioDevicesPrefHandler for AudioDevicesPrefHandlerImpl {
    /// `GetOutputVolumeValue`: the default volume when there is no device.
    fn get_output_volume_value(&self, device: Option<&AudioDevice>) -> f64 {
        match device {
            None => DEFAULT_OUTPUT_VOLUME_PERCENT,
            Some(device) => self.get_output_volume_pref_value(device),
        }
    }

    /// `GetInputGainValue`. The C++ `DCHECK`s the device. Here a missing device
    /// gives the default gain.
    fn get_input_gain_value(&self, device: Option<&AudioDevice>) -> f64 {
        match device {
            None => DEFAULT_INPUT_GAIN_PERCENT,
            Some(device) => self.get_input_gain_pref_value(device),
        }
    }

    /// `SetVolumeGainValue`.
    fn set_volume_gain_value(&self, device: &AudioDevice, value: f64) {
        if device.is_input {
            self.set_input_gain_pref_value(device, value);
        } else {
            self.set_output_volume_pref_value(device, value);
        }
    }

    /// `GetMuteValue`.
    fn get_mute_value(&self, device: &AudioDevice) -> bool {
        let device_id_str = get_device_id_string(device);
        if self
            .device_mute_settings
            .borrow()
            .get(&device_id_str)
            .is_none()
        {
            self.migrate_device_mute_settings(&device_id_str, device);
        }
        let mute =
            find_int(&self.device_mute_settings.borrow(), &device_id_str).unwrap_or(PREF_MUTE_OFF);
        mute == PREF_MUTE_ON
    }

    /// `SetMuteValue`.
    fn set_mute_value(&self, device: &AudioDevice, mute_on: bool) {
        // Use this opportunity to remove the device record under the deprecated
        // device ID, if one exists.
        if device.stable_device_id_version == 2 {
            let old_device_id = get_versioned_device_id_string(device, 1);
            self.device_mute_settings
                .borrow_mut()
                .remove(&old_device_id);
        }
        let mute = if mute_on { PREF_MUTE_ON } else { PREF_MUTE_OFF };
        self.device_mute_settings
            .borrow_mut()
            .insert(get_device_id_string(device), Value::from(mute));
        self.save_devices_mute_pref();
    }

    /// `SetDeviceActive`.
    fn set_device_active(&self, device: &AudioDevice, active: bool, activate_by_user: bool) {
        let mut dict = Dict::new();
        dict.insert(ACTIVE_KEY.to_string(), Value::from(active));
        if active {
            dict.insert(
                ACTIVATE_BY_USER_KEY.to_string(),
                Value::from(activate_by_user),
            );
        }
        // Use this opportunity to remove the device record under the deprecated
        // device ID, if one exists.
        if device.stable_device_id_version == 2 {
            let old_device_id = get_versioned_device_id_string(device, 1);
            self.device_state_settings
                .borrow_mut()
                .remove(&old_device_id);
        }
        set_by_dotted_path(
            &mut self.device_state_settings.borrow_mut(),
            &get_device_id_string(device),
            Value::Dict(dict),
        );
        self.save_devices_state_pref();
    }

    /// `GetDeviceActive`. Returns `None` when the state cannot be read.
    fn get_device_active(&self, device: &AudioDevice) -> Option<(bool, bool)> {
        let device_id_str = get_device_id_string(device);
        let known = self
            .device_state_settings
            .borrow()
            .get(&device_id_str)
            .is_some();
        if !known && !self.migrate_devices_state_pref(&device_id_str, device) {
            return None;
        }
        let state = self.device_state_settings.borrow();
        let dict = find_dict_by_dotted_path(&state, &device_id_str)?;
        let active = find_bool(dict, ACTIVE_KEY)?;
        if !active {
            return Some((false, false));
        }
        let activate_by_user = find_bool(dict, ACTIVATE_BY_USER_KEY)?;
        Some((true, activate_by_user))
    }

    /// `SetUserPriorityHigherThan`.
    fn set_user_priority_higher_than(&self, target: &AudioDevice, base: Option<&AudioDevice>) {
        let t = self.get_user_priority(target);
        let b = base.map_or(0, |base| self.get_user_priority(base));
        // Nothing to do if the target already has a higher priority than the base.
        if t > b {
            return;
        }
        let target_id = get_device_id_string(target);
        let none = USER_PRIORITY_NONE as i32;
        {
            let mut priority_prefs = if target.is_input {
                self.input_device_user_priority_settings.borrow_mut()
            } else {
                self.output_device_user_priority_settings.borrow_mut()
            };
            if t != none {
                // before: [. . . t - - - b . . .]
                // after:  [. . . - - - b t . . .]
                for value in priority_prefs.values_mut() {
                    if let Some(priority) = value.as_int() {
                        if priority > t && priority <= b {
                            *value = Value::from(priority - 1);
                        }
                    }
                }
                priority_prefs.insert(target_id, Value::from(b));
            } else {
                // before: [. . . b + + +]
                // after : [. . . b t + + +]
                for value in priority_prefs.values_mut() {
                    if let Some(priority) = value.as_int() {
                        if priority > b {
                            *value = Value::from(priority + 1);
                        }
                    }
                }
                priority_prefs.insert(target_id, Value::from(b + 1));
            }
        }
        if target.is_input {
            self.save_input_devices_user_priority_pref();
        } else {
            self.save_output_devices_user_priority_pref();
        }
    }

    /// `GetUserPriority`.
    fn get_user_priority(&self, device: &AudioDevice) -> i32 {
        let device_id = get_device_id_string(device);
        let prefs = if device.is_input {
            self.input_device_user_priority_settings.borrow()
        } else {
            self.output_device_user_priority_settings.borrow()
        };
        find_int(&prefs, &device_id).unwrap_or(USER_PRIORITY_NONE as i32)
    }

    /// `GetPreferredDeviceFromPreferenceSet`.
    fn get_preferred_device_from_preference_set(
        &self,
        is_input: bool,
        devices: &AudioDeviceList,
    ) -> Option<u64> {
        let device_pref_set = if is_input {
            self.input_device_preference_set_settings.borrow()
        } else {
            self.output_device_preference_set_settings.borrow()
        };
        let ids = get_device_set_id_string(devices);
        device_pref_set
            .get(&ids)
            .and_then(Value::as_str)
            .and_then(parse_device_id)
    }

    /// `UpdateDevicePreferenceSet`. Does nothing when the preferred device is not
    /// in `devices`.
    fn update_device_preference_set(
        &self,
        devices: &AudioDeviceList,
        preferred_device: &AudioDevice,
    ) {
        // Double check that `preferred_device` exists in `devices`.
        let found = devices
            .iter()
            .any(|device| device.stable_device_id == preferred_device.stable_device_id);
        if !found {
            // LOG(ERROR): the preferred device is not in the given device list.
            return;
        }
        let is_input = preferred_device.is_input;
        {
            let mut device_pref_set = if is_input {
                self.input_device_preference_set_settings.borrow_mut()
            } else {
                self.output_device_preference_set_settings.borrow_mut()
            };
            device_pref_set.insert(
                get_device_set_id_string(devices),
                Value::from(get_device_id_string(preferred_device)),
            );
        }
        if is_input {
            self.save_input_device_preference_set_pref();
        } else {
            self.save_output_device_preference_set_pref();
        }
    }

    /// `GetMostRecentActivatedDeviceIdList`.
    fn get_most_recent_activated_device_id_list(&self, is_input: bool) -> List {
        if is_input {
            self.most_recent_activated_input_device_ids.borrow().clone()
        } else {
            self.most_recent_activated_output_device_ids
                .borrow()
                .clone()
        }
    }

    /// `UpdateMostRecentActivatedDeviceIdList`: moves the device to the end of
    /// the list.
    fn update_most_recent_activated_device_id_list(&self, device: &AudioDevice) {
        let target_device_id = get_device_id_string(device);
        {
            let mut ids = if device.is_input {
                self.most_recent_activated_input_device_ids.borrow_mut()
            } else {
                self.most_recent_activated_output_device_ids.borrow_mut()
            };
            // Find whether this device is already in the list, and remove it if so.
            let position = ids
                .iter()
                .position(|id| id.as_str() == Some(target_device_id.as_str()));
            if let Some(position) = position {
                ids.remove(position);
            }
            // Add this device to the end of the list.
            ids.push(Value::from(target_device_id));
        }
        if device.is_input {
            self.save_most_recent_activated_input_device_ids_pref();
        } else {
            self.save_most_recent_activated_output_device_ids_pref();
        }
    }

    /// `DropLeastRecentlySeenDevices`.
    fn drop_least_recently_seen_devices(
        &self,
        connected_devices: &[AudioDevice],
        keep_devices: usize,
    ) {
        let mut last_seen_update =
            ScopedDictPrefUpdate::new(&self.local_state, AUDIO_DEVICES_LAST_SEEN);
        last_seen_update.get(|last_seen| {
            // Set the timestamp of the connected devices.
            let time = (self.clock.now() - Time::UNIX_EPOCH).in_secs_f64();
            for device in connected_devices {
                last_seen.insert(get_device_id_string(device), Value::from(time));
            }

            // Order the devices by their last seen timestamp, the most recent first.
            let mut recently_seen_ids: Vec<String> = last_seen.keys().cloned().collect();
            recently_seen_ids.sort_by(|i, j| {
                let i_time = find_double(last_seen, i).unwrap_or(0.0);
                let j_time = find_double(last_seen, j).unwrap_or(0.0);
                j_time
                    .partial_cmp(&i_time)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            // Keep `keep_devices` recently seen devices.
            while recently_seen_ids.len() > keep_devices {
                let Some(last_id) = recently_seen_ids.last() else {
                    break;
                };
                if find_double(last_seen, last_id).unwrap_or(0.0) == time {
                    break;
                }
                last_seen.remove(last_id);
                recently_seen_ids.pop();
            }

            // Remove the preferences of devices that were not seen recently.
            // The C++ notes that the volume, mute and gain prefs are not removed here.
            for settings in [
                &self.input_device_user_priority_settings,
                &self.output_device_user_priority_settings,
            ] {
                let mut settings = settings.borrow_mut();
                let to_remove: Vec<String> = settings
                    .keys()
                    .filter(|id| last_seen.get(*id).is_none())
                    .cloned()
                    .collect();
                for id in to_remove {
                    settings.remove(&id);
                }
            }
        });
        self.save_input_devices_user_priority_pref();
        self.save_output_devices_user_priority_pref();
    }

    /// `GetAudioOutputAllowedValue`.
    fn get_audio_output_allowed_value(&self) -> bool {
        self.local_state.get_boolean(AUDIO_OUTPUT_ALLOWED)
    }

    /// `AddAudioPrefObserver`.
    fn add_audio_pref_observer(&self, observer: &Rc<dyn AudioPrefObserver>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// `RemoveAudioPrefObserver`.
    fn remove_audio_pref_observer(&self, observer: &Rc<dyn AudioPrefObserver>) {
        self.observers.borrow_mut().retain(|registered| {
            registered
                .upgrade()
                .is_some_and(|registered| !Rc::ptr_eq(&registered, observer))
        });
    }

    /// `GetVoiceIsolationState`.
    fn get_voice_isolation_state(&self) -> bool {
        self.local_state.get_boolean(INPUT_VOICE_ISOLATION_ENABLED)
    }

    /// `SetVoiceIsolationState`.
    fn set_voice_isolation_state(&self, voice_isolation_state: bool) {
        self.local_state
            .set_boolean(INPUT_VOICE_ISOLATION_ENABLED, voice_isolation_state);
    }

    /// `GetVoiceIsolationPreferredEffect`.
    fn get_voice_isolation_preferred_effect(&self) -> u32 {
        // static_cast<uint32_t>: the bits of the int are kept.
        self.local_state
            .get_integer(INPUT_VOICE_ISOLATION_PREFERRED_EFFECT) as u32
    }

    /// `SetVoiceIsolationPreferredEffect`.
    fn set_voice_isolation_preferred_effect(&self, effect: u32) {
        self.local_state
            .set_integer(INPUT_VOICE_ISOLATION_PREFERRED_EFFECT, effect as i32);
    }

    /// `GetKrispNoiseCancellationState`.
    fn get_krisp_noise_cancellation_state(&self) -> bool {
        self.local_state
            .get_boolean(INPUT_KRISP_NOISE_CANCELLATION_ENABLED)
    }

    /// `SetKrispNoiseCancellationState`.
    fn set_krisp_noise_cancellation_state(&self, krisp_noise_cancellation_state: bool) {
        self.local_state.set_boolean(
            INPUT_KRISP_NOISE_CANCELLATION_ENABLED,
            krisp_noise_cancellation_state,
        );
    }

    /// `GetNoiseCancellationState`. The C++ reads the voice isolation pref.
    fn get_noise_cancellation_state(&self) -> bool {
        self.local_state.get_boolean(INPUT_VOICE_ISOLATION_ENABLED)
    }

    /// `SetNoiseCancellationState`. The C++ writes the voice isolation pref.
    fn set_noise_cancellation_state(&self, noise_cancellation_state: bool) {
        self.local_state
            .set_boolean(INPUT_VOICE_ISOLATION_ENABLED, noise_cancellation_state);
    }

    /// `GetStyleTransferState`. The C++ reads the voice isolation pref.
    fn get_style_transfer_state(&self) -> bool {
        self.local_state.get_boolean(INPUT_VOICE_ISOLATION_ENABLED)
    }

    /// `SetStyleTransferState`. The C++ writes the voice isolation pref.
    fn set_style_transfer_state(&self, style_transfer_state: bool) {
        self.local_state
            .set_boolean(INPUT_VOICE_ISOLATION_ENABLED, style_transfer_state);
    }

    /// `GetForceRespectUiGainsState`.
    fn get_force_respect_ui_gains_state(&self) -> bool {
        self.local_state
            .get_boolean(INPUT_FORCE_RESPECT_UI_GAINS_ENABLED)
    }

    /// `SetForceRespectUiGainsState`.
    fn set_force_respect_ui_gains_state(&self, force_respect_ui_gains: bool) {
        self.local_state
            .set_boolean(INPUT_FORCE_RESPECT_UI_GAINS_ENABLED, force_respect_ui_gains);
    }

    /// `GetHfpMicSrState`.
    fn get_hfp_mic_sr_state(&self) -> bool {
        self.local_state
            .get_boolean(HANDS_FREE_PROFILE_INPUT_SUPER_RESOLUTION)
    }

    /// `SetHfpMicSrState`.
    fn set_hfp_mic_sr_state(&self, hfp_mic_sr_state: bool) {
        self.local_state
            .set_boolean(HANDS_FREE_PROFILE_INPUT_SUPER_RESOLUTION, hfp_mic_sr_state);
    }

    /// `GetSpatialAudioState`.
    fn get_spatial_audio_state(&self) -> bool {
        self.local_state.get_boolean(SPATIAL_AUDIO_ENABLED)
    }

    /// `SetSpatialAudioState`.
    fn set_spatial_audio_state(&self, spatial_audio: bool) {
        self.local_state
            .set_boolean(SPATIAL_AUDIO_ENABLED, spatial_audio);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s1::audio_device::USER_PRIORITY_MIN;
    use chromeos_ash_s1::audio_node::AudioNode;
    use chromeos_ash_s1::audio_node::{
        EFFECT_TYPE_BEAMFORMING, EFFECT_TYPE_HFP_MIC_SR, EFFECT_TYPE_NOISE_CANCELLATION,
        EFFECT_TYPE_NONE, EFFECT_TYPE_STYLE_TRANSFER,
    };
    use chromium_base::observers::ObserverList;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    const PRESET_INPUT_ID: u64 = 10001;
    const HEADPHONE_ID: u64 = 10002;
    const INTERNAL_MIC_ID: u64 = 10003;
    const PRESET_OUTPUT_ID: u64 = 10004;
    const USB_OUTPUT_ID: u64 = 10005;
    const USB_MIC_ID: u64 = 10006;
    const HDMI_OUTPUT_ID: u64 = 10007;
    const BLUETOOTH_OUTPUT_ID: u64 = 10008;
    const BLUETOOTH_MIC_ID: u64 = 10009;
    const OTHER_TYPE_OUTPUT_ID: u64 = 90001;
    const OTHER_TYPE_INPUT_ID: u64 = 90002;

    const PRESET_INPUT_DEPRECATED_PREF_KEY: &str = "10001 : 1";
    const PRESET_OUTPUT_DEPRECATED_PREF_KEY: &str = "10004 : 0";

    const PRESET_ACTIVE: bool = true;
    const PRESET_ACTIVATE_BY_USER: bool = true;
    const PRESET_SOUND_LEVEL: f64 = 25.2;
    const PRESET_MUTE: bool = true;

    /// `AudioNodeInfo` of the C++ test.
    struct NodeInfo {
        is_input: bool,
        id: u64,
        device_name: &'static str,
        ty: &'static str,
        name: &'static str,
    }

    const PRESET_INPUT: NodeInfo = NodeInfo {
        is_input: true,
        id: PRESET_INPUT_ID,
        device_name: "Fake input",
        ty: "INTERNAL_MIC",
        name: "Preset fake input",
    };
    const INTERNAL_MIC: NodeInfo = NodeInfo {
        is_input: true,
        id: INTERNAL_MIC_ID,
        device_name: "Fake Mic",
        ty: "INTERNAL_MIC",
        name: "Internal Mic",
    };
    const USB_OUTPUT: NodeInfo = NodeInfo {
        is_input: false,
        id: USB_OUTPUT_ID,
        device_name: "Fake USB Output",
        ty: "USB",
        name: "USB Output",
    };
    const USB_MIC: NodeInfo = NodeInfo {
        is_input: true,
        id: USB_MIC_ID,
        device_name: "Fake USB Mic",
        ty: "USB",
        name: "USB Microphone",
    };
    const PRESET_OUTPUT: NodeInfo = NodeInfo {
        is_input: false,
        id: PRESET_OUTPUT_ID,
        device_name: "Fake output",
        ty: "HEADPHONE",
        name: "Preset fake output",
    };
    const HEADPHONE: NodeInfo = NodeInfo {
        is_input: false,
        id: HEADPHONE_ID,
        device_name: "Fake Headphone",
        ty: "HEADPHONE",
        name: "Headphone",
    };
    const HDMI_OUTPUT: NodeInfo = NodeInfo {
        is_input: false,
        id: HDMI_OUTPUT_ID,
        device_name: "HDMI output",
        ty: "HDMI",
        name: "HDMI output",
    };
    const BLUETOOTH_OUTPUT: NodeInfo = NodeInfo {
        is_input: false,
        id: BLUETOOTH_OUTPUT_ID,
        device_name: "BT output",
        ty: "BLUETOOTH",
        name: "BT output",
    };
    const BLUETOOTH_MIC: NodeInfo = NodeInfo {
        is_input: true,
        id: BLUETOOTH_MIC_ID,
        device_name: "BT mic",
        ty: "BLUETOOTH",
        name: "BT mic",
    };
    const SPECIAL_INPUT: NodeInfo = NodeInfo {
        is_input: true,
        id: OTHER_TYPE_INPUT_ID,
        device_name: "Fake ~!@#$%^&*()_+`-=<>?,./{}|[]\\\\Mic",
        ty: "SOME_OTHER_TYPE",
        name: "Other Type Input Device",
    };
    const SPECIAL_OUTPUT: NodeInfo = NodeInfo {
        is_input: false,
        id: OTHER_TYPE_OUTPUT_ID,
        device_name: "Fake ~!@#$%^&*()_+`-=<>?,./{}|[]\\\\Headphone",
        ty: "SOME_OTHER_TYPE",
        name: "Other Type Output Device",
    };

    /// A pref service with the audio prefs registered and an in-memory user store.
    fn make_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        AudioDevicesPrefHandlerImpl::register_prefs(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// A user pref store that keeps its values in memory. It is always loaded.
    #[derive(Default)]
    pub struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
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

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            // Only a value that was there is a change, as in the C++ stores.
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

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// `CreateAudioDevice`.
    fn create_audio_device(info: &NodeInfo, version: i32) -> AudioDevice {
        let (max_channels, audio_effect, volume_steps) =
            if info.is_input { (1, 1, 0) } else { (2, 0, 25) };
        let node = AudioNode::new(
            info.is_input,
            info.id,
            version == 2,
            info.id,
            if version == 1 { 0 } else { info.id ^ 0xFF },
            info.device_name.to_string(),
            info.ty.to_string(),
            info.name.to_string(),
            false,
            0,
            max_channels,
            audio_effect,
            volume_steps,
        );
        AudioDevice::from_node(&node)
    }

    /// The `AudioDevicesPrefHandlerTest` fixture. The pref service outlives the
    /// handler, which `reload` recreates, as `ReloadPrefHandler` does.
    struct Fixture {
        service: Rc<PrefService>,
        handler: Rc<AudioDevicesPrefHandlerImpl>,
        is_input: bool,
    }

    impl Fixture {
        fn new(is_input: bool) -> Self {
            let service = make_service();
            // Set the preset values directly, so that the test does not depend on
            // the handler. This is done before the handler is created.
            let preset_key = if is_input {
                PRESET_INPUT_DEPRECATED_PREF_KEY
            } else {
                PRESET_OUTPUT_DEPRECATED_PREF_KEY
            };
            ScopedDictPrefUpdate::new(&service, AUDIO_DEVICES_STATE).get(|dict| {
                let mut state = Dict::new();
                state.insert("active".to_string(), Value::Bool(PRESET_ACTIVE));
                state.insert(
                    "activate_by_user".to_string(),
                    Value::Bool(PRESET_ACTIVATE_BY_USER),
                );
                dict.insert(preset_key.to_string(), Value::Dict(state));
            });
            ScopedDictPrefUpdate::new(&service, AUDIO_DEVICES_VOLUME_PERCENT).get(|dict| {
                dict.insert(preset_key.to_string(), Value::from(PRESET_SOUND_LEVEL));
            });
            ScopedDictPrefUpdate::new(&service, AUDIO_DEVICES_MUTE).get(|dict| {
                dict.insert(preset_key.to_string(), Value::Int(i32::from(PRESET_MUTE)));
            });
            let handler = AudioDevicesPrefHandlerImpl::new(service.clone());
            Self {
                service,
                handler,
                is_input,
            }
        }

        fn reload(&mut self) {
            self.handler = AudioDevicesPrefHandlerImpl::new(self.service.clone());
        }

        fn device(&self, version: i32) -> AudioDevice {
            create_audio_device(
                if self.is_input {
                    &INTERNAL_MIC
                } else {
                    &HEADPHONE
                },
                version,
            )
        }

        fn preset_device(&self, version: i32) -> AudioDevice {
            create_audio_device(
                if self.is_input {
                    &PRESET_INPUT
                } else {
                    &PRESET_OUTPUT
                },
                version,
            )
        }

        fn secondary_device(&self, version: i32) -> AudioDevice {
            create_audio_device(
                if self.is_input {
                    &USB_MIC
                } else {
                    &HDMI_OUTPUT
                },
                version,
            )
        }

        fn special_device(&self, version: i32) -> AudioDevice {
            create_audio_device(
                if self.is_input {
                    &SPECIAL_INPUT
                } else {
                    &SPECIAL_OUTPUT
                },
                version,
            )
        }

        fn bt_device(&self, version: i32) -> AudioDevice {
            create_audio_device(
                if self.is_input {
                    &BLUETOOTH_MIC
                } else {
                    &BLUETOOTH_OUTPUT
                },
                version,
            )
        }

        fn usb_device(&self, version: i32) -> AudioDevice {
            create_audio_device(if self.is_input { &USB_MIC } else { &USB_OUTPUT }, version)
        }

        fn sound_level(&self, device: &AudioDevice) -> f64 {
            if self.is_input {
                self.handler.get_input_gain_value(Some(device))
            } else {
                self.handler.get_output_volume_value(Some(device))
            }
        }

        fn set_sound_level(&self, device: &AudioDevice, value: f64) {
            self.handler.set_volume_gain_value(device, value);
        }

        fn default_sound_level(&self) -> f64 {
            if self.is_input {
                DEFAULT_INPUT_GAIN_PERCENT
            } else {
                DEFAULT_OUTPUT_VOLUME_PERCENT
            }
        }

        fn device_default_sound_level(&self, device: &AudioDevice) -> f64 {
            if self.is_input {
                return DEFAULT_INPUT_GAIN_PERCENT;
            }
            match device.r#type {
                AudioDeviceType::Bluetooth => DEFAULT_BLUETOOTH_OUTPUT_VOLUME_PERCENT,
                AudioDeviceType::Usb => DEFAULT_USB_OUTPUT_VOLUME_PERCENT,
                AudioDeviceType::Hdmi => DEFAULT_HDMI_OUTPUT_VOLUME_PERCENT,
                _ => DEFAULT_OUTPUT_VOLUME_PERCENT,
            }
        }

        fn device_state_exists(&self, device: &AudioDevice) -> bool {
            self.handler.get_device_active(device).is_some()
        }

        fn set_device_state(&self, device: &AudioDevice, active: bool, activated_by_user: bool) {
            self.handler
                .set_device_active(device, active, activated_by_user);
        }

        fn expect_device_state_equals(
            &self,
            device: &AudioDevice,
            expect_active: bool,
            expect_activated_by_user: bool,
        ) {
            assert_eq!(
                self.handler.get_device_active(device),
                Some((expect_active, expect_activated_by_user)),
                "is_input={} device {}",
                self.is_input,
                device.id
            );
        }

        fn get_mute(&self, device: &AudioDevice) -> bool {
            self.handler.get_mute_value(device)
        }

        fn set_mute(&self, device: &AudioDevice, value: bool) {
            self.handler.set_mute_value(device, value);
        }

        fn user_priority(&self, device: &AudioDevice) -> i32 {
            self.handler.get_user_priority(device)
        }
    }

    /// The C++ tests run each case for the input and the output device.
    fn for_each_direction(mut test: impl FnMut(bool)) {
        test(true);
        test(false);
    }

    #[test]
    fn test_default_values_v1() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(1);
            let secondary = f.secondary_device(1);
            let bt = f.bt_device(1);
            let usb = f.usb_device(1);
            assert_eq!(
                f.device_default_sound_level(&device),
                f.sound_level(&device)
            );
            assert_eq!(
                f.device_default_sound_level(&secondary),
                f.sound_level(&secondary)
            );
            assert_eq!(f.device_default_sound_level(&bt), f.sound_level(&bt));
            assert_eq!(f.device_default_sound_level(&usb), f.sound_level(&usb));
            assert!(!f.device_state_exists(&device));
            assert!(!f.device_state_exists(&secondary));
            assert!(!f.device_state_exists(&bt));
            assert!(!f.get_mute(&device));
            assert!(!f.get_mute(&secondary));
            assert!(!f.get_mute(&bt));
            assert_eq!(0, f.user_priority(&device));
            assert_eq!(0, f.user_priority(&secondary));
            assert_eq!(0, f.user_priority(&bt));
        });
    }

    #[test]
    fn test_default_values_v2() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            let secondary = f.secondary_device(2);
            let bt = f.bt_device(2);
            assert_eq!(
                f.device_default_sound_level(&device),
                f.sound_level(&device)
            );
            assert_eq!(
                f.device_default_sound_level(&secondary),
                f.sound_level(&secondary)
            );
            assert_eq!(f.device_default_sound_level(&bt), f.sound_level(&bt));
            assert!(!f.device_state_exists(&device));
            assert!(!f.device_state_exists(&secondary));
            assert!(!f.device_state_exists(&bt));
            assert!(!f.get_mute(&device));
            assert!(!f.get_mute(&secondary));
            assert!(!f.get_mute(&bt));
            assert_eq!(0, f.user_priority(&device));
            assert_eq!(0, f.user_priority(&secondary));
            assert_eq!(0, f.user_priority(&bt));
        });
    }

    #[test]
    fn prefs_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            // The standard audio prefs are registered.
            for path in [
                AUDIO_DEVICES_VOLUME_PERCENT,
                AUDIO_DEVICES_MUTE,
                AUDIO_OUTPUT_ALLOWED,
                AUDIO_MUTE,
                AUDIO_DEVICES_STATE,
                AUDIO_INPUT_DEVICES_USER_PRIORITY,
                AUDIO_OUTPUT_DEVICES_USER_PRIORITY,
                AUDIO_INPUT_DEVICE_PREFERENCE_SET,
                AUDIO_OUTPUT_DEVICE_PREFERENCE_SET,
                INPUT_FORCE_RESPECT_UI_GAINS_ENABLED,
                SPATIAL_AUDIO_ENABLED,
            ] {
                assert!(f.service.find_preference(path).is_some(), "{path}");
            }
            // The spatial audio pref is on by default, as in RegisterPrefs.
            assert!(f.service.get_boolean(SPATIAL_AUDIO_ENABLED));
            assert!(!f.service.get_boolean(INPUT_FORCE_RESPECT_UI_GAINS_ENABLED));
        });
    }

    #[test]
    fn sound_level() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            f.set_sound_level(&device, 13.37);
            assert_eq!(13.37, f.sound_level(&device));
        });
    }

    #[test]
    fn sound_level_migrated_from_v1_stable_id() {
        for_each_direction(|is_input| {
            if is_input {
                // Input gain does not need to be migrated since a new pref is used.
                return;
            }
            let mut f = Fixture::new(is_input);
            let device_v1 = f.preset_device(1);
            let device_v2 = f.preset_device(2);
            // Preset state should differ from the default for this test to make sense.
            assert_ne!(f.default_sound_level(), PRESET_SOUND_LEVEL);
            assert_eq!(PRESET_SOUND_LEVEL, f.sound_level(&device_v1));
            assert_eq!(PRESET_SOUND_LEVEL, f.sound_level(&device_v2));
            // The v1 entry does not exist after migration, so the default is returned.
            assert_eq!(f.default_sound_level(), f.sound_level(&device_v1));
            // Values are persisted when the handler is reset.
            f.reload();
            assert_eq!(f.default_sound_level(), f.sound_level(&device_v1));
            assert_eq!(PRESET_SOUND_LEVEL, f.sound_level(&device_v2));
        });
    }

    #[test]
    fn setting_v2_device_sound_level_removes_v1_entry() {
        for_each_direction(|is_input| {
            if is_input {
                // Input gain does not need to be migrated since a new pref is used.
                return;
            }
            let mut f = Fixture::new(is_input);
            let device_v1 = f.device(1);
            let device_v2 = f.device(2);
            f.set_sound_level(&device_v1, 13.37);
            assert_eq!(13.37, f.sound_level(&device_v1));
            f.set_sound_level(&device_v2, 13.38);
            assert_eq!(f.default_sound_level(), f.sound_level(&device_v1));
            assert_eq!(13.38, f.sound_level(&device_v2));
            // Values are persisted when the handler is reset.
            f.reload();
            assert_eq!(f.default_sound_level(), f.sound_level(&device_v1));
            assert_eq!(13.38, f.sound_level(&device_v2));
        });
    }

    #[test]
    fn mute() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            f.set_mute(&device, true);
            assert!(f.get_mute(&device));
            f.set_mute(&device, false);
            assert!(!f.get_mute(&device));
        });
    }

    #[test]
    fn mute_migrated_from_v1_stable_id() {
        for_each_direction(|is_input| {
            let mut f = Fixture::new(is_input);
            let device_v1 = f.preset_device(1);
            let device_v2 = f.preset_device(2);
            // Preset mute should differ from the default (false) for this test.
            const { assert!(PRESET_MUTE) };
            assert_eq!(PRESET_MUTE, f.get_mute(&device_v1));
            assert_eq!(PRESET_MUTE, f.get_mute(&device_v2));
            // The v1 entry does not exist after migration, so the default is returned.
            assert!(!f.get_mute(&device_v1));
            // Values are persisted when the handler is reset.
            f.reload();
            assert!(!f.get_mute(&device_v1));
            assert_eq!(PRESET_MUTE, f.get_mute(&device_v2));
        });
    }

    #[test]
    fn setting_v2_device_mute_removes_v1_entry() {
        for_each_direction(|is_input| {
            let mut f = Fixture::new(is_input);
            let device_v1 = f.device(1);
            let device_v2 = f.device(2);
            f.set_mute(&device_v1, true);
            assert!(f.get_mute(&device_v1));
            f.set_mute(&device_v2, true);
            assert!(!f.get_mute(&device_v1));
            assert!(f.get_mute(&device_v2));
            // Values are persisted when the handler is reset.
            f.reload();
            assert!(!f.get_mute(&device_v1));
            assert!(f.get_mute(&device_v2));
        });
    }

    #[test]
    fn migrate_from_global_mute_pref() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            f.service.set_integer(AUDIO_MUTE, 1);
            // For devices with v1 stable device id.
            assert!(f.get_mute(&f.device(1)));
            assert!(f.get_mute(&f.device(2)));
            // For devices with v2 stable id.
            assert!(f.get_mute(&f.secondary_device(2)));
        });
    }

    #[test]
    fn test_special_characters_in_device_names() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.special_device(2);
            f.set_sound_level(&device, 73.31);
            assert_eq!(73.31, f.sound_level(&device));
            f.set_mute(&device, true);
            assert!(f.get_mute(&device));
            f.set_device_state(&device, true, true);
            f.expect_device_state_equals(&device, true, true);
        });
    }

    #[test]
    fn test_device_states() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            f.set_device_state(&device, true, true);
            f.expect_device_state_equals(&device, true, true);
            f.set_device_state(&device, true, false);
            f.expect_device_state_equals(&device, true, false);
            f.set_device_state(&device, false, false);
            f.expect_device_state_equals(&device, false, false);
            let secondary = f.secondary_device(2);
            assert!(!f.device_state_exists(&secondary));
        });
    }

    #[test]
    fn test_device_states_migrate_from_v1_stable_id() {
        for_each_direction(|is_input| {
            let mut f = Fixture::new(is_input);
            let device_v1 = f.preset_device(1);
            let device_v2 = f.preset_device(2);
            f.expect_device_state_equals(&device_v1, PRESET_ACTIVE, PRESET_ACTIVATE_BY_USER);
            f.expect_device_state_equals(&device_v2, PRESET_ACTIVE, PRESET_ACTIVATE_BY_USER);
            assert!(!f.device_state_exists(&device_v1));
            // Values are persisted when the handler is reset.
            f.reload();
            assert!(!f.device_state_exists(&device_v1));
            f.expect_device_state_equals(&device_v2, PRESET_ACTIVE, PRESET_ACTIVATE_BY_USER);
        });
    }

    #[test]
    fn test_setting_v2_device_state_removes_v1_entry() {
        for_each_direction(|is_input| {
            let mut f = Fixture::new(is_input);
            let device_v1 = f.device(1);
            let device_v2 = f.device(2);
            f.set_device_state(&device_v1, true, true);
            f.expect_device_state_equals(&device_v1, true, true);
            f.set_device_state(&device_v2, false, false);
            assert!(!f.device_state_exists(&device_v1));
            f.expect_device_state_equals(&device_v2, false, false);
            // Values are persisted when the handler is reset.
            f.reload();
            assert!(!f.device_state_exists(&device_v1));
            f.expect_device_state_equals(&device_v2, false, false);
        });
    }

    #[test]
    fn input_voice_isolation_pref_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            assert!(!f.handler.get_voice_isolation_state());
            f.handler.set_voice_isolation_state(true);
            assert!(f.handler.get_voice_isolation_state());
            f.handler.set_voice_isolation_state(false);
            assert!(!f.handler.get_voice_isolation_state());
        });
    }

    #[test]
    fn input_voice_isolation_preferred_effect_pref_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            // Default 0.
            assert_eq!(f.handler.get_voice_isolation_preferred_effect(), 0);
            let expected_effects = [
                EFFECT_TYPE_NOISE_CANCELLATION,
                EFFECT_TYPE_HFP_MIC_SR,
                EFFECT_TYPE_STYLE_TRANSFER,
                EFFECT_TYPE_BEAMFORMING,
                EFFECT_TYPE_NONE,
            ];
            for effect in expected_effects {
                f.handler.set_voice_isolation_preferred_effect(effect);
                assert_eq!(f.handler.get_voice_isolation_preferred_effect(), effect);
            }
        });
    }

    #[test]
    fn input_noise_cancellation_pref_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            assert!(!f.handler.get_noise_cancellation_state());
            f.handler.set_noise_cancellation_state(true);
            assert!(f.handler.get_noise_cancellation_state());
        });
    }

    #[test]
    fn input_krisp_noise_cancellation_pref_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            assert!(!f.handler.get_krisp_noise_cancellation_state());
            f.handler.set_krisp_noise_cancellation_state(true);
            assert!(f.handler.get_krisp_noise_cancellation_state());
            f.handler.set_krisp_noise_cancellation_state(false);
            assert!(!f.handler.get_krisp_noise_cancellation_state());
        });
    }

    #[test]
    fn input_style_transfer_pref_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            assert!(!f.handler.get_style_transfer_state());
            f.handler.set_style_transfer_state(true);
            assert!(f.handler.get_style_transfer_state());
        });
    }

    #[test]
    fn hfp_mic_sr_pref_registered() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            assert!(!f.handler.get_hfp_mic_sr_state());
            f.handler.set_hfp_mic_sr_state(true);
            assert!(f.handler.get_hfp_mic_sr_state());
        });
    }

    #[test]
    fn user_priority() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            assert_eq!(USER_PRIORITY_NONE as i32, f.user_priority(&device));
            let device2 = f.secondary_device(2);
            f.handler
                .set_user_priority_higher_than(&device2, Some(&device));
            assert_eq!(USER_PRIORITY_NONE as i32, f.user_priority(&device));
            assert_eq!(USER_PRIORITY_MIN as i32, f.user_priority(&device2));
            f.handler
                .set_user_priority_higher_than(&device, Some(&device2));
            assert_eq!(2, f.user_priority(&device));
            assert_eq!(USER_PRIORITY_MIN as i32, f.user_priority(&device2));
            let device3 = f.special_device(2);
            f.handler
                .set_user_priority_higher_than(&device3, Some(&device2));
            assert_eq!(2, f.user_priority(&device3));
            assert_eq!(3, f.user_priority(&device));
            assert_eq!(USER_PRIORITY_MIN as i32, f.user_priority(&device2));
            f.handler
                .set_user_priority_higher_than(&device, Some(&device3));
            assert_eq!(2, f.user_priority(&device3));
            assert_eq!(3, f.user_priority(&device));
            assert_eq!(USER_PRIORITY_MIN as i32, f.user_priority(&device2));
            f.handler
                .set_user_priority_higher_than(&device3, Some(&device));
            assert_eq!(3, f.user_priority(&device3));
            assert_eq!(2, f.user_priority(&device));
            assert_eq!(USER_PRIORITY_MIN as i32, f.user_priority(&device2));
        });
    }

    #[test]
    fn user_priority_single() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            let device2 = f.secondary_device(2);
            f.handler.set_user_priority_higher_than(&device, None);
            assert_eq!(USER_PRIORITY_MIN as i32, f.user_priority(&device));
            f.handler.set_user_priority_higher_than(&device2, None);
            assert!(f.user_priority(&device2) < f.user_priority(&device));
            assert_ne!(USER_PRIORITY_NONE as i32, f.user_priority(&device2));
            assert_ne!(USER_PRIORITY_NONE as i32, f.user_priority(&device));
        });
    }

    #[test]
    fn drop_least_recently_seen_devices() {
        for_each_direction(|is_input| {
            // Each call to the drop reads the clock once, and the clock moves one
            // second forward for each call, as the C++ test's override does.
            let clock = chromium_base::time::TestClock::default();
            let service = make_service();
            let handler =
                AudioDevicesPrefHandlerImpl::new_with_clock(service, Rc::new(clock.clone()));
            let d = [
                create_audio_device(if is_input { &INTERNAL_MIC } else { &HEADPHONE }, 2),
                create_audio_device(if is_input { &USB_MIC } else { &HDMI_OUTPUT }, 2),
                create_audio_device(
                    if is_input {
                        &SPECIAL_INPUT
                    } else {
                        &SPECIAL_OUTPUT
                    },
                    2,
                ),
            ];
            let priority = |device: &AudioDevice| handler.get_user_priority(device);
            handler.set_user_priority_higher_than(&d[0], None);
            handler.set_user_priority_higher_than(&d[1], Some(&d[0]));
            handler.set_user_priority_higher_than(&d[2], Some(&d[1]));
            // All devices should have priorities assigned.
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[0]));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[1]));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[2]));

            handler
                .drop_least_recently_seen_devices(&[d[0].clone(), d[1].clone(), d[2].clone()], 3);
            clock.advance(TimeDelta::from_secs(1));
            // Keep 2 devices. Only the most recently seen d[0], d[2] should be left.
            handler.drop_least_recently_seen_devices(&[d[0].clone(), d[2].clone()], 2);
            clock.advance(TimeDelta::from_secs(1));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[0]));
            assert_eq!(USER_PRIORITY_NONE as i32, priority(&d[1]));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[2]));

            // Request to keep 1 device. But connected devices are always kept.
            handler.drop_least_recently_seen_devices(&[d[0].clone(), d[2].clone()], 1);
            clock.advance(TimeDelta::from_secs(1));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[0]));
            assert_eq!(USER_PRIORITY_NONE as i32, priority(&d[1]));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[2]));

            // Keep 1 device. Only the most recently seen d[2] should be left.
            handler.drop_least_recently_seen_devices(&[d[2].clone()], 1);
            assert_eq!(USER_PRIORITY_NONE as i32, priority(&d[0]));
            assert_eq!(USER_PRIORITY_NONE as i32, priority(&d[1]));
            assert_ne!(USER_PRIORITY_NONE as i32, priority(&d[2]));
        });
    }

    #[test]
    fn preference_set() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            let device2 = f.secondary_device(2);
            let devices = vec![device.clone(), device2.clone()];
            // No preferred device among this set of devices yet.
            assert_eq!(
                None,
                f.handler
                    .get_preferred_device_from_preference_set(device.is_input, &devices)
            );
            // Set the preferred device and verify.
            f.handler.update_device_preference_set(&devices, &device);
            assert_eq!(
                Some(device.stable_device_id),
                f.handler
                    .get_preferred_device_from_preference_set(device.is_input, &devices)
            );
            // Set a different preferred device and verify.
            f.handler.update_device_preference_set(&devices, &device2);
            assert_eq!(
                Some(device2.stable_device_id),
                f.handler
                    .get_preferred_device_from_preference_set(device.is_input, &devices)
            );
            // Set back to the first device and verify.
            f.handler.update_device_preference_set(&devices, &device);
            assert_eq!(
                Some(device.stable_device_id),
                f.handler
                    .get_preferred_device_from_preference_set(device.is_input, &devices)
            );
        });
    }

    #[test]
    fn preferred_device_not_exist() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            let device2 = f.secondary_device(2);
            let device3 = f.bt_device(2);
            let devices = vec![device.clone(), device2.clone()];
            // No preferred device among this set of devices yet.
            assert_eq!(
                None,
                f.handler
                    .get_preferred_device_from_preference_set(device.is_input, &devices)
            );
            // Set a preferred device which is not in the device set.
            f.handler.update_device_preference_set(&devices, &device3);
            // Expect that no preferred device is set.
            assert_eq!(
                None,
                f.handler
                    .get_preferred_device_from_preference_set(device.is_input, &devices)
            );
        });
    }

    #[test]
    fn most_recent_activated_device_id_list() {
        for_each_direction(|is_input| {
            let f = Fixture::new(is_input);
            let device = f.device(2);
            let device2 = f.secondary_device(2);
            // No activated device yet.
            assert!(f
                .handler
                .get_most_recent_activated_device_id_list(device.is_input)
                .is_empty());
            // Activate the first device.
            f.handler
                .update_most_recent_activated_device_id_list(&device);
            assert_eq!(
                1,
                f.handler
                    .get_most_recent_activated_device_id_list(device.is_input)
                    .len()
            );
            assert_eq!(
                Some(get_device_id_string(&device).as_str()),
                f.handler
                    .get_most_recent_activated_device_id_list(device.is_input)
                    .last()
                    .and_then(Value::as_str)
            );
            // Activate the second device.
            f.handler
                .update_most_recent_activated_device_id_list(&device2);
            assert_eq!(
                2,
                f.handler
                    .get_most_recent_activated_device_id_list(device2.is_input)
                    .len()
            );
            assert_eq!(
                Some(get_device_id_string(&device2).as_str()),
                f.handler
                    .get_most_recent_activated_device_id_list(device2.is_input)
                    .last()
                    .and_then(Value::as_str)
            );
            // Activate the first device again. There are still two devices in the
            // list, and this device is now at the end.
            f.handler
                .update_most_recent_activated_device_id_list(&device);
            assert_eq!(
                2,
                f.handler
                    .get_most_recent_activated_device_id_list(device.is_input)
                    .len()
            );
            assert_eq!(
                Some(get_device_id_string(&device).as_str()),
                f.handler
                    .get_most_recent_activated_device_id_list(device.is_input)
                    .last()
                    .and_then(Value::as_str)
            );
        });
    }
}
