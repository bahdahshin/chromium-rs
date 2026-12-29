// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/environment_recorder.{h,cc}`.
//!
//! The system profile of a session is saved in preferences, so that a crash
//! report of the next session can use it. The saved profile is base64, and
//! its SHA-1 is saved beside it to detect damage.

use std::rc::Rc;

use chromium_base::strings::{base64_decode, base64_encode, hex_encode};
use chromium_proto::third_party::metrics_proto::system_profile::{
    SystemProfileProto, SystemProfileProto_Hardware_Graphics,
};
use chromium_proto::wire::Message;
use components_metrics_s1::metrics_pref_names::prefs;
use components_metrics_s5::persistent_system_profile::has_initialized_gpu_info;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

/// `Sha1AsHexForSystemProfile`: the SHA-1 of `data` as upper-case hex, as
/// `base::HexEncode` writes it. The C++ uses the SHA-1 of BoringSSL, which is
/// the trait `primitives` here.
pub fn sha1_as_hex_for_system_profile(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> String {
    hex_encode(&Sha1::hash(primitives, data))
}

/// `metrics::EnvironmentRecorder`.
pub struct EnvironmentRecorder {
    /// The preferences that hold the saved profile. The caller keeps the service
    /// alive for as long as the recorder exists.
    local_state: Rc<PrefService>,
    /// The SHA-1 of the saved profile is computed with these.
    primitives: Rc<dyn ObsoletePrimitives>,
}

impl EnvironmentRecorder {
    pub fn new(local_state: Rc<PrefService>, primitives: Rc<dyn ObsoletePrimitives>) -> Self {
        Self {
            local_state,
            primitives,
        }
    }

    /// Serializes the system profile, and records it in the preferences for the
    /// next session. Returns the uncompressed serialized proto, or an empty
    /// result if the proto cannot be serialized (it is not initialized).
    pub fn serialize_and_record_environment_to_prefs(
        &self,
        system_profile: &SystemProfileProto,
    ) -> Vec<u8> {
        if !system_profile.is_initialized() {
            return Vec::new();
        }
        let serialized_system_profile = system_profile.encode();
        // Persist the system profile. If the session ends uncleanly, it is used
        // in the first stability report of the next session.
        let base64_system_profile = base64_encode(&serialized_system_profile);
        self.local_state.set_string(
            prefs::STABILITY_SAVED_SYSTEM_PROFILE,
            &base64_system_profile,
        );
        self.local_state.set_string(
            prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH,
            &sha1_as_hex_for_system_profile(&*self.primitives, &serialized_system_profile),
        );
        serialized_system_profile
    }

    /// Updates the GPU part of the saved profile, when that part is not
    /// initialized yet and `gpu_info` is. Returns `true` if the saved profile
    /// was updated.
    pub fn record_gpu_info_to_prefs_if_needed(
        &self,
        gpu_info: &SystemProfileProto_Hardware_Graphics,
    ) -> bool {
        if !has_initialized_gpu_info(gpu_info) {
            return false;
        }
        let Some(mut system_profile) = self.load_environment_from_prefs() else {
            return false;
        };
        let saved_gpu_is_initialized = system_profile
            .hardware
            .as_ref()
            .and_then(|hardware| hardware.gpu.as_ref())
            .is_some_and(has_initialized_gpu_info);
        if saved_gpu_is_initialized {
            return false;
        }
        system_profile
            .hardware
            .get_or_insert_with(Default::default)
            .gpu = Some(gpu_info.clone());
        !self
            .serialize_and_record_environment_to_prefs(&system_profile)
            .is_empty()
    }

    /// Loads the system profile that the previous session saved in the
    /// preferences. Returns `None` if there is none, if it is damaged (its
    /// SHA-1 does not match), or if it cannot be parsed.
    pub fn load_environment_from_prefs(&self) -> Option<SystemProfileProto> {
        let base64_system_profile = self
            .local_state
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE);
        if base64_system_profile.is_empty() {
            return None;
        }
        let system_profile_hash = self
            .local_state
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH);
        let serialized_system_profile = base64_decode(&base64_system_profile)?;
        if sha1_as_hex_for_system_profile(&*self.primitives, &serialized_system_profile)
            != system_profile_hash
        {
            return None;
        }
        let mut system_profile = SystemProfileProto::decode(&serialized_system_profile).ok()?;
        // The initial stability logs describe a previous session, and were not
        // emitted during it. So they must not have the foreground and background
        // id of a period.
        system_profile.fg_bg_id = None;
        Some(system_profile)
    }

    /// Clears the saved system profile and its hash from the preferences.
    pub fn clear_environment_from_prefs(&self) {
        self.local_state
            .clear_pref(prefs::STABILITY_SAVED_SYSTEM_PROFILE);
        self.local_state
            .clear_pref(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH);
    }

    /// Stores the build time of the current binary, and its version.
    pub fn set_buildtime_and_version(&self, buildtime: i64, version: &str) {
        self.local_state
            .set_int64(prefs::STABILITY_STATS_BUILD_TIME, buildtime);
        self.local_state
            .set_string(prefs::STABILITY_STATS_VERSION, version);
    }

    /// The build time stored in the preferences.
    pub fn get_last_buildtime(&self) -> i64 {
        self.local_state
            .get_int64(prefs::STABILITY_STATS_BUILD_TIME)
    }

    /// The version stored in the preferences.
    pub fn get_last_version(&self) -> String {
        self.local_state.get_string(prefs::STABILITY_STATS_VERSION)
    }

    /// Registers the preferences of this class, with their defaults.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(
            prefs::STABILITY_SAVED_SYSTEM_PROFILE,
            "",
            NO_REGISTRATION_FLAGS,
        );
        registry.register_string_pref(
            prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH,
            "",
            NO_REGISTRATION_FLAGS,
        );
        registry.register_string_pref(prefs::STABILITY_STATS_VERSION, "", NO_REGISTRATION_FLAGS);
        registry.register_int64_pref(prefs::STABILITY_STATS_BUILD_TIME, 0, NO_REGISTRATION_FLAGS);
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::value::Value;
    use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto_Hardware;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::value_conv::int64_to_value;

    use super::*;
    use crate::test_support::{make_service, ReferenceObsoletePrimitives};

    /// The preferences of `register_prefs`, registered on a `PrefRegistry`. The
    /// service needs an `Rc<PrefRegistry>`, which a `PrefRegistrySimple` cannot
    /// give, so the same registrations are made here.
    fn register_recorder_prefs(registry: &PrefRegistry) {
        for path in [
            prefs::STABILITY_SAVED_SYSTEM_PROFILE,
            prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH,
            prefs::STABILITY_STATS_VERSION,
        ] {
            registry.register_preference(
                path,
                Value::String(String::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        }
        registry.register_preference(
            prefs::STABILITY_STATS_BUILD_TIME,
            int64_to_value(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Int64,
        );
    }

    fn primitives() -> Rc<dyn ObsoletePrimitives> {
        Rc::new(ReferenceObsoletePrimitives)
    }

    fn new_recorder() -> (EnvironmentRecorder, Rc<PrefService>) {
        let (prefs, _store) = make_service(register_recorder_prefs);
        (EnvironmentRecorder::new(prefs.clone(), primitives()), prefs)
    }

    #[test]
    fn load_environment_from_prefs() {
        let (recorder, prefs) = new_recorder();
        // The value is empty, so loading fails.
        let loaded = recorder.load_environment_from_prefs();
        assert!(loaded.is_none());

        // Recording the profile saves it in the preferences.
        let system_profile = SystemProfileProto {
            app_version: Some("bogus version".to_owned()),
            ..SystemProfileProto::default()
        };
        let serialized = recorder.serialize_and_record_environment_to_prefs(&system_profile);
        assert!(!serialized.is_empty());
        assert!(!prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE)
            .is_empty());
        assert!(!prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH)
            .is_empty());

        // Loading gives the profile back, and leaves the preferences alone.
        let loaded = recorder
            .load_environment_from_prefs()
            .expect("the profile should load");
        assert_eq!(Some("bogus version".to_owned()), loaded.app_version);
        assert!(!prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE)
            .is_empty());
        assert!(!prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH)
            .is_empty());

        // A hash that does not match makes the saved profile invalid.
        prefs.set_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH, "deadbeef");
        assert!(recorder.load_environment_from_prefs().is_none());
    }

    #[test]
    fn record_gpu_info_to_prefs_if_needed() {
        let (recorder, _prefs) = new_recorder();
        let discovered_gpu = SystemProfileProto_Hardware_Graphics {
            vendor_id: Some(0x8086),
            device_id: Some(0x46a6),
            driver_version: Some("31.0.101.5186".to_owned()),
            gl_vendor: Some("Google Inc. (Intel)".to_owned()),
            gl_renderer: Some("ANGLE (Intel)".to_owned()),
            ..SystemProfileProto_Hardware_Graphics::default()
        };

        // Does nothing when no base profile has been saved yet.
        assert!(!recorder.record_gpu_info_to_prefs_if_needed(&discovered_gpu));

        // A startup profile with no GPU part is saved, as the GPU provider
        // does before the GPU is initialized.
        let startup_profile = SystemProfileProto {
            app_version: Some("130.0.0.0".to_owned()),
            hardware: Some(SystemProfileProto_Hardware {
                cpu_architecture: Some("x86_64".to_owned()),
                ..SystemProfileProto_Hardware::default()
            }),
            ..SystemProfileProto::default()
        };
        assert!(!recorder
            .serialize_and_record_environment_to_prefs(&startup_profile)
            .is_empty());

        // GPU info that is not initialized does not update the profile.
        let empty_gpu = SystemProfileProto_Hardware_Graphics::default();
        assert!(!recorder.record_gpu_info_to_prefs_if_needed(&empty_gpu));

        // The discovered GPU info updates the saved profile, and keeps its other
        // fields.
        assert!(recorder.record_gpu_info_to_prefs_if_needed(&discovered_gpu));
        let loaded = recorder
            .load_environment_from_prefs()
            .expect("the profile should load");
        assert_eq!(Some("130.0.0.0".to_owned()), loaded.app_version);
        let hardware = loaded.hardware.expect("the hardware should be saved");
        assert_eq!(Some("x86_64".to_owned()), hardware.cpu_architecture);
        let gpu = hardware.gpu.expect("the GPU should be saved");
        assert_eq!(Some(0x8086), gpu.vendor_id);
        assert_eq!(Some(0x46a6), gpu.device_id);
        assert_eq!(Some("31.0.101.5186".to_owned()), gpu.driver_version);
        assert_eq!(Some("Google Inc. (Intel)".to_owned()), gpu.gl_vendor);
        assert_eq!(Some("ANGLE (Intel)".to_owned()), gpu.gl_renderer);

        // A saved profile that already has initialized GPU info is not
        // overwritten.
        let later_gpu = SystemProfileProto_Hardware_Graphics {
            gl_vendor: Some("Google Inc. (NVIDIA)".to_owned()),
            ..SystemProfileProto_Hardware_Graphics::default()
        };
        assert!(!recorder.record_gpu_info_to_prefs_if_needed(&later_gpu));
        let loaded = recorder
            .load_environment_from_prefs()
            .expect("the profile should load");
        let gpu = loaded.hardware.and_then(|hardware| hardware.gpu);
        assert_eq!(
            Some("Google Inc. (Intel)".to_owned()),
            gpu.and_then(|gpu| gpu.gl_vendor)
        );
    }

    #[test]
    fn clear_environment_from_prefs() {
        let (recorder, prefs) = new_recorder();
        let system_profile = SystemProfileProto {
            app_version: Some("130.0.0.0".to_owned()),
            ..SystemProfileProto::default()
        };
        assert!(!recorder
            .serialize_and_record_environment_to_prefs(&system_profile)
            .is_empty());
        assert!(!prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE)
            .is_empty());
        assert!(!prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH)
            .is_empty());

        recorder.clear_environment_from_prefs();
        assert!(prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE)
            .is_empty());
        assert!(prefs
            .get_string(prefs::STABILITY_SAVED_SYSTEM_PROFILE_HASH)
            .is_empty());
        assert!(recorder.load_environment_from_prefs().is_none());
    }

    #[test]
    fn build_time_and_version_are_stored() {
        let (recorder, _prefs) = new_recorder();
        assert_eq!(0, recorder.get_last_buildtime());
        assert_eq!("", recorder.get_last_version());
        recorder.set_buildtime_and_version(1_234_567, "130.0.1");
        assert_eq!(1_234_567, recorder.get_last_buildtime());
        assert_eq!("130.0.1", recorder.get_last_version());
    }

    #[test]
    fn register_prefs_registers_the_defaults() {
        let registry = PrefRegistrySimple::new();
        EnvironmentRecorder::register_prefs(&registry);
        assert_eq!(
            Some(RegisteredPrefType::Int64),
            registry
                .registry()
                .get_registered_pref_type(prefs::STABILITY_STATS_BUILD_TIME)
        );
        assert_eq!(
            Some(RegisteredPrefType::Other),
            registry
                .registry()
                .get_registered_pref_type(prefs::STABILITY_SAVED_SYSTEM_PROFILE)
        );
    }

    #[test]
    fn sha1_is_upper_case_hex() {
        // SHA-1 of the empty input, as upper-case hex.
        assert_eq!(
            "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709",
            sha1_as_hex_for_system_profile(&ReferenceObsoletePrimitives, b"")
        );
    }
}
