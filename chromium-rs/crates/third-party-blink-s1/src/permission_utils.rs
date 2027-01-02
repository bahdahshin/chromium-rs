// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/permissions/permission_utils.h`
//! and `third_party/blink/common/permissions/permission_utils.cc`.

use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature;
use chromium_mojom::third_party::blink::public::mojom::permissions::permission::{
    PermissionDescriptor, PermissionDescriptorExtension, PermissionName,
};
use chromium_mojom::third_party::blink::public::mojom::permissions::permission_status::PermissionStatus;

/// `blink::PermissionType`. The values are the ones of the C++ enum. The C++
/// `NUM` sentinel is not a variant here, and the removed entries (2, 11, 13,
/// 14, 15, 32, 33) have no variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum PermissionType {
    MidiSysEx = 1,
    Notifications = 3,
    Geolocation = 4,
    ProtectedMediaIdentifier = 5,
    Midi = 6,
    PersistentStorage = 7,
    AudioCapture = 8,
    VideoCapture = 9,
    BackgroundSync = 10,
    Sensors = 12,
    PaymentHandler = 16,
    BackgroundFetch = 17,
    IdleDetection = 18,
    PeriodicBackgroundSync = 19,
    WakeLockScreen = 20,
    WakeLockSystem = 21,
    Nfc = 22,
    ClipboardReadWrite = 23,
    ClipboardSanitizedWrite = 24,
    Vr = 25,
    Ar = 26,
    StorageAccessGrant = 27,
    CameraPanTiltZoom = 28,
    WindowManagement = 29,
    LocalFonts = 30,
    DisplayCapture = 31,
    CapturedSurfaceControl = 34,
    SmartCard = 35,
    WebPrinting = 36,
    SpeakerSelection = 37,
    KeyboardLock = 38,
    PointerLock = 39,
    AutomaticFullscreen = 40,
    HandTracking = 41,
    WebAppInstallation = 42,
    LocalNetworkAccess = 43,
    LocalNetwork = 44,
    LoopbackNetwork = 45,
    GeolocationApproximate = 46,
    PublicKeyCredentialsRemoteClientDataJson = 47,
    Gpu = 48,
}

/// `PermissionType::MIN_VALUE`, which is `MIDI_SYSEX`.
pub const MIN_VALUE: PermissionType = PermissionType::MidiSysEx;

/// The entries of `GetAllPermissionTypes()`, in the order of their values.
const ALL_PERMISSION_TYPES: &[PermissionType] = &[
    PermissionType::MidiSysEx,
    PermissionType::Notifications,
    PermissionType::Geolocation,
    PermissionType::ProtectedMediaIdentifier,
    PermissionType::Midi,
    PermissionType::PersistentStorage,
    PermissionType::AudioCapture,
    PermissionType::VideoCapture,
    PermissionType::BackgroundSync,
    PermissionType::Sensors,
    PermissionType::PaymentHandler,
    PermissionType::BackgroundFetch,
    PermissionType::IdleDetection,
    PermissionType::PeriodicBackgroundSync,
    PermissionType::WakeLockScreen,
    PermissionType::WakeLockSystem,
    PermissionType::Nfc,
    PermissionType::ClipboardReadWrite,
    PermissionType::ClipboardSanitizedWrite,
    PermissionType::Vr,
    PermissionType::Ar,
    PermissionType::StorageAccessGrant,
    PermissionType::CameraPanTiltZoom,
    PermissionType::WindowManagement,
    PermissionType::LocalFonts,
    PermissionType::DisplayCapture,
    PermissionType::CapturedSurfaceControl,
    PermissionType::SmartCard,
    PermissionType::WebPrinting,
    PermissionType::SpeakerSelection,
    PermissionType::KeyboardLock,
    PermissionType::PointerLock,
    PermissionType::AutomaticFullscreen,
    PermissionType::HandTracking,
    PermissionType::WebAppInstallation,
    PermissionType::LocalNetworkAccess,
    PermissionType::LocalNetwork,
    PermissionType::LoopbackNetwork,
    PermissionType::GeolocationApproximate,
    PermissionType::PublicKeyCredentialsRemoteClientDataJson,
    PermissionType::Gpu,
];

/// `ToPermissionStatus`: maps "granted", "prompt" and "denied".
///
/// # Panics
///
/// Panics on any other string, as the C++ `NOTREACHED()` ends the process.
pub fn to_permission_status(status: &str) -> PermissionStatus {
    match status {
        "granted" => PermissionStatus::GRANTED,
        "prompt" => PermissionStatus::ASK,
        "denied" => PermissionStatus::DENIED,
        _ => panic!("ToPermissionStatus: unknown permission status {status:?}"),
    }
}

/// `GetPermissionString`: the name of a permission type, as used in the
/// Permissions API and in logs.
pub fn get_permission_string(permission: PermissionType) -> &'static str {
    match permission {
        PermissionType::Geolocation => "Geolocation",
        PermissionType::GeolocationApproximate => "GeolocationApproximate",
        PermissionType::Notifications => "Notifications",
        PermissionType::MidiSysEx => "MidiSysEx",
        PermissionType::PersistentStorage => "DurableStorage",
        PermissionType::ProtectedMediaIdentifier => "ProtectedMediaIdentifier",
        PermissionType::AudioCapture => "AudioCapture",
        PermissionType::VideoCapture => "VideoCapture",
        PermissionType::Midi => "Midi",
        PermissionType::BackgroundSync => "BackgroundSync",
        PermissionType::Sensors => "Sensors",
        PermissionType::ClipboardReadWrite => "ClipboardReadWrite",
        PermissionType::ClipboardSanitizedWrite => "ClipboardSanitizedWrite",
        PermissionType::PaymentHandler => "PaymentHandler",
        PermissionType::BackgroundFetch => "BackgroundFetch",
        PermissionType::IdleDetection => "IdleDetection",
        PermissionType::PeriodicBackgroundSync => "PeriodicBackgroundSync",
        PermissionType::WakeLockScreen => "WakeLockScreen",
        PermissionType::WakeLockSystem => "WakeLockSystem",
        PermissionType::Nfc => "NFC",
        PermissionType::Vr => "VR",
        PermissionType::Ar => "AR",
        PermissionType::HandTracking => "HandTracking",
        PermissionType::SmartCard => "SmartCard",
        PermissionType::StorageAccessGrant => "StorageAccess",
        PermissionType::CameraPanTiltZoom => "CameraPanTiltZoom",
        PermissionType::WindowManagement => "WindowManagement",
        PermissionType::LocalFonts => "LocalFonts",
        PermissionType::DisplayCapture => "DisplayCapture",
        PermissionType::CapturedSurfaceControl => "CapturedSurfaceControl",
        PermissionType::WebPrinting => "WebPrinting",
        PermissionType::SpeakerSelection => "SpeakerSelection",
        PermissionType::KeyboardLock => "KeyboardLock",
        PermissionType::PointerLock => "PointerLock",
        PermissionType::AutomaticFullscreen => "AutomaticFullscreen",
        PermissionType::WebAppInstallation => "WebAppInstallation",
        PermissionType::LocalNetworkAccess => "LocalNetworkAccess",
        PermissionType::LocalNetwork => "LocalNetwork",
        PermissionType::LoopbackNetwork => "LoopbackNetwork",
        PermissionType::PublicKeyCredentialsRemoteClientDataJson => {
            "PublicKeyCredentialsRemoteClientDataJson"
        }
        PermissionType::Gpu => "GPU",
    }
}

/// `PermissionTypeToPermissionsPolicyFeature`: the policy feature that
/// controls a permission type, if there is one.
pub fn permission_type_to_permissions_policy_feature(
    permission: PermissionType,
) -> Option<PermissionsPolicyFeature> {
    match permission {
        PermissionType::Geolocation | PermissionType::GeolocationApproximate => {
            Some(PermissionsPolicyFeature::kGeolocation)
        }
        PermissionType::MidiSysEx | PermissionType::Midi => {
            Some(PermissionsPolicyFeature::kMidiFeature)
        }
        PermissionType::ProtectedMediaIdentifier => Some(PermissionsPolicyFeature::kEncryptedMedia),
        PermissionType::AudioCapture => Some(PermissionsPolicyFeature::kMicrophone),
        PermissionType::VideoCapture | PermissionType::CameraPanTiltZoom => {
            Some(PermissionsPolicyFeature::kCamera)
        }
        PermissionType::ClipboardReadWrite => Some(PermissionsPolicyFeature::kClipboardRead),
        PermissionType::ClipboardSanitizedWrite => Some(PermissionsPolicyFeature::kClipboardWrite),
        PermissionType::IdleDetection => Some(PermissionsPolicyFeature::kIdleDetection),
        PermissionType::WakeLockScreen => Some(PermissionsPolicyFeature::kScreenWakeLock),
        PermissionType::HandTracking | PermissionType::Vr | PermissionType::Ar => {
            Some(PermissionsPolicyFeature::kWebXr)
        }
        PermissionType::SmartCard => Some(PermissionsPolicyFeature::kSmartCard),
        PermissionType::WebPrinting => Some(PermissionsPolicyFeature::kWebPrinting),
        PermissionType::StorageAccessGrant => Some(PermissionsPolicyFeature::kStorageAccessAPI),
        PermissionType::WindowManagement => Some(PermissionsPolicyFeature::kWindowManagement),
        PermissionType::LocalFonts => Some(PermissionsPolicyFeature::kLocalFonts),
        PermissionType::DisplayCapture => Some(PermissionsPolicyFeature::kDisplayCapture),
        PermissionType::CapturedSurfaceControl => {
            Some(PermissionsPolicyFeature::kCapturedSurfaceControl)
        }
        PermissionType::SpeakerSelection => Some(PermissionsPolicyFeature::kSpeakerSelection),
        PermissionType::AutomaticFullscreen => Some(PermissionsPolicyFeature::kFullscreen),
        PermissionType::WebAppInstallation => Some(PermissionsPolicyFeature::kWebAppInstallation),
        PermissionType::LocalNetworkAccess => Some(PermissionsPolicyFeature::kLocalNetworkAccess),
        PermissionType::LocalNetwork => Some(PermissionsPolicyFeature::kLocalNetwork),
        PermissionType::LoopbackNetwork => Some(PermissionsPolicyFeature::kLoopbackNetwork),
        PermissionType::PublicKeyCredentialsRemoteClientDataJson => {
            Some(PermissionsPolicyFeature::kPublicKeyCredentialsRemoteClientDataJson)
        }
        PermissionType::PeriodicBackgroundSync
        | PermissionType::PersistentStorage
        | PermissionType::BackgroundSync
        | PermissionType::Sensors
        | PermissionType::PaymentHandler
        | PermissionType::BackgroundFetch
        | PermissionType::WakeLockSystem
        | PermissionType::Nfc
        | PermissionType::Notifications
        | PermissionType::KeyboardLock
        | PermissionType::PointerLock
        | PermissionType::Gpu => None,
    }
}

/// `GetAllPermissionTypes`: every permission type, in the order of its value.
pub fn get_all_permission_types() -> &'static [PermissionType] {
    ALL_PERMISSION_TYPES
}

/// `MaybePermissionDescriptorToPermissionType`.
pub fn maybe_permission_descriptor_to_permission_type(
    descriptor: &PermissionDescriptor,
) -> Option<PermissionType> {
    let extension = descriptor.extension.as_ref();
    let midi_sysex = matches!(
        extension,
        Some(PermissionDescriptorExtension::Midi(midi)) if midi.sysex
    );
    let camera_ptz = matches!(
        extension,
        Some(PermissionDescriptorExtension::CameraDevice(camera)) if camera.panTiltZoom
    );
    let (clipboard_will_be_sanitized, clipboard_has_user_gesture) = match extension {
        Some(PermissionDescriptorExtension::Clipboard(clipboard)) => {
            (clipboard.will_be_sanitized, clipboard.has_user_gesture)
        }
        _ => (false, false),
    };
    let fullscreen_allow_without_user_gesture = matches!(
        extension,
        Some(PermissionDescriptorExtension::Fullscreen(fullscreen))
            if fullscreen.allow_without_user_gesture
    );
    permission_descriptor_info_to_permission_type(
        descriptor.name,
        midi_sysex,
        camera_ptz,
        clipboard_will_be_sanitized,
        clipboard_has_user_gesture,
        fullscreen_allow_without_user_gesture,
    )
}

/// `PermissionDescriptorToPermissionType`.
///
/// # Panics
///
/// Panics when the descriptor has no permission type, as the C++ `CHECK` does.
pub fn permission_descriptor_to_permission_type(
    descriptor: &PermissionDescriptor,
) -> PermissionType {
    match maybe_permission_descriptor_to_permission_type(descriptor) {
        Some(permission_type) => permission_type,
        None => panic!("PermissionDescriptorToPermissionType: no permission type"),
    }
}

/// `PermissionDescriptorToPermissionTypes`.
///
/// # Panics
///
/// Panics on the first descriptor that has no permission type, as
/// [`permission_descriptor_to_permission_type`] does.
pub fn permission_descriptors_to_permission_types(
    descriptors: &[PermissionDescriptor],
) -> Vec<PermissionType> {
    let mut permission_types = Vec::with_capacity(descriptors.len());
    for descriptor in descriptors {
        permission_types.push(permission_descriptor_to_permission_type(descriptor));
    }
    permission_types
}

/// `PermissionDescriptorInfoToPermissionType`.
pub fn permission_descriptor_info_to_permission_type(
    name: PermissionName,
    midi_sysex: bool,
    camera_ptz: bool,
    clipboard_will_be_sanitized: bool,
    clipboard_has_user_gesture: bool,
    fullscreen_allow_without_user_gesture: bool,
) -> Option<PermissionType> {
    match name {
        PermissionName::GEOLOCATION => Some(PermissionType::Geolocation),
        PermissionName::GEOLOCATION_APPROXIMATE => Some(PermissionType::GeolocationApproximate),
        PermissionName::NOTIFICATIONS => Some(PermissionType::Notifications),
        PermissionName::MIDI => {
            if midi_sysex {
                Some(PermissionType::MidiSysEx)
            } else {
                Some(PermissionType::Midi)
            }
        }
        // ENABLE_PROTECTED_MEDIA_IDENTIFIER_PERMISSION is not set on Linux and
        // ChromeOS, so the C++ logs NOTIMPLEMENTED() and returns nullopt.
        PermissionName::PROTECTED_MEDIA_IDENTIFIER => None,
        PermissionName::PERSISTENT_STORAGE => Some(PermissionType::PersistentStorage),
        PermissionName::AUDIO_CAPTURE => Some(PermissionType::AudioCapture),
        PermissionName::VIDEO_CAPTURE => {
            if camera_ptz {
                Some(PermissionType::CameraPanTiltZoom)
            } else {
                Some(PermissionType::VideoCapture)
            }
        }
        PermissionName::BACKGROUND_SYNC => Some(PermissionType::BackgroundSync),
        PermissionName::SENSORS => Some(PermissionType::Sensors),
        PermissionName::CLIPBOARD_READ => Some(PermissionType::ClipboardReadWrite),
        PermissionName::CLIPBOARD_WRITE => {
            // A write that is both sanitized and made with a user gesture is
            // granted by default.
            if clipboard_will_be_sanitized && clipboard_has_user_gesture {
                Some(PermissionType::ClipboardSanitizedWrite)
            } else {
                Some(PermissionType::ClipboardReadWrite)
            }
        }
        PermissionName::PAYMENT_HANDLER => Some(PermissionType::PaymentHandler),
        PermissionName::BACKGROUND_FETCH => Some(PermissionType::BackgroundFetch),
        PermissionName::IDLE_DETECTION => Some(PermissionType::IdleDetection),
        PermissionName::PERIODIC_BACKGROUND_SYNC => Some(PermissionType::PeriodicBackgroundSync),
        PermissionName::SCREEN_WAKE_LOCK => Some(PermissionType::WakeLockScreen),
        PermissionName::SYSTEM_WAKE_LOCK => Some(PermissionType::WakeLockSystem),
        PermissionName::NFC => Some(PermissionType::Nfc),
        PermissionName::STORAGE_ACCESS => Some(PermissionType::StorageAccessGrant),
        PermissionName::WINDOW_MANAGEMENT => Some(PermissionType::WindowManagement),
        PermissionName::LOCAL_FONTS => Some(PermissionType::LocalFonts),
        PermissionName::DISPLAY_CAPTURE => Some(PermissionType::DisplayCapture),
        PermissionName::CAPTURED_SURFACE_CONTROL => Some(PermissionType::CapturedSurfaceControl),
        PermissionName::SPEAKER_SELECTION => Some(PermissionType::SpeakerSelection),
        PermissionName::KEYBOARD_LOCK => Some(PermissionType::KeyboardLock),
        PermissionName::POINTER_LOCK => Some(PermissionType::PointerLock),
        PermissionName::FULLSCREEN => {
            if fullscreen_allow_without_user_gesture {
                Some(PermissionType::AutomaticFullscreen)
            } else {
                // There is no PermissionType for fullscreen with a user gesture.
                None
            }
        }
        PermissionName::WEB_APP_INSTALLATION => Some(PermissionType::WebAppInstallation),
        PermissionName::LOCAL_NETWORK_ACCESS => Some(PermissionType::LocalNetworkAccess),
        PermissionName::LOCAL_NETWORK => Some(PermissionType::LocalNetwork),
        PermissionName::LOOPBACK_NETWORK => Some(PermissionType::LoopbackNetwork),
        PermissionName::VR => Some(PermissionType::Vr),
        PermissionName::AR => Some(PermissionType::Ar),
        PermissionName::HAND_TRACKING => Some(PermissionType::HandTracking),
        PermissionName::WEB_PRINTING => Some(PermissionType::WebPrinting),
        PermissionName::SMART_CARD => Some(PermissionType::SmartCard),
        PermissionName::PUBLIC_KEY_CREDENTIALS_REMOTE_CLIENT_DATA_JSON => {
            Some(PermissionType::PublicKeyCredentialsRemoteClientDataJson)
        }
        PermissionName::GPU => Some(PermissionType::Gpu),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::third_party::blink::public::mojom::permissions::permission::{
        CameraDevicePermissionDescriptor, ClipboardPermissionDescriptor,
        FullscreenPermissionDescriptor, MidiPermissionDescriptor,
    };

    fn descriptor(
        name: PermissionName,
        extension: Option<PermissionDescriptorExtension>,
    ) -> PermissionDescriptor {
        PermissionDescriptor { name, extension }
    }

    #[test]
    fn to_permission_status_maps_the_three_names() {
        assert_eq!(to_permission_status("granted"), PermissionStatus::GRANTED);
        assert_eq!(to_permission_status("prompt"), PermissionStatus::ASK);
        assert_eq!(to_permission_status("denied"), PermissionStatus::DENIED);
    }

    #[test]
    #[should_panic]
    fn to_permission_status_panics_on_unknown_name() {
        let _ = to_permission_status("Granted");
    }

    #[test]
    fn all_types_are_sorted_and_skip_removed_entries() {
        let all = get_all_permission_types();
        assert_eq!(all.len(), 48 - 7);
        assert_eq!(all.first(), Some(&PermissionType::MidiSysEx));
        assert_eq!(all.last(), Some(&PermissionType::Gpu));
        assert!(all
            .windows(2)
            .all(|pair| (pair[0] as i32) < (pair[1] as i32)));
        for removed in [2, 11, 13, 14, 15, 32, 33] {
            assert!(all.iter().all(|t| *t as i32 != removed));
        }
        assert_eq!(MIN_VALUE, PermissionType::MidiSysEx);
    }

    #[test]
    fn permission_strings_match_the_cpp_names() {
        assert_eq!(
            get_permission_string(PermissionType::PersistentStorage),
            "DurableStorage"
        );
        assert_eq!(get_permission_string(PermissionType::Nfc), "NFC");
        assert_eq!(
            get_permission_string(PermissionType::StorageAccessGrant),
            "StorageAccess"
        );
        assert_eq!(get_permission_string(PermissionType::Gpu), "GPU");
    }

    #[test]
    fn policy_features_follow_the_cpp_table() {
        assert_eq!(
            permission_type_to_permissions_policy_feature(PermissionType::GeolocationApproximate),
            Some(PermissionsPolicyFeature::kGeolocation)
        );
        assert_eq!(
            permission_type_to_permissions_policy_feature(PermissionType::AutomaticFullscreen),
            Some(PermissionsPolicyFeature::kFullscreen)
        );
        assert_eq!(
            permission_type_to_permissions_policy_feature(PermissionType::Notifications),
            None
        );
        assert_eq!(
            permission_type_to_permissions_policy_feature(PermissionType::Gpu),
            None
        );
    }

    #[test]
    fn midi_and_camera_extensions_pick_the_sysex_and_ptz_types() {
        let sysex = descriptor(
            PermissionName::MIDI,
            Some(PermissionDescriptorExtension::Midi(
                MidiPermissionDescriptor { sysex: true },
            )),
        );
        assert_eq!(
            maybe_permission_descriptor_to_permission_type(&sysex),
            Some(PermissionType::MidiSysEx)
        );
        let plain = descriptor(PermissionName::MIDI, None);
        assert_eq!(
            maybe_permission_descriptor_to_permission_type(&plain),
            Some(PermissionType::Midi)
        );
        let ptz = descriptor(
            PermissionName::VIDEO_CAPTURE,
            Some(PermissionDescriptorExtension::CameraDevice(
                CameraDevicePermissionDescriptor { panTiltZoom: true },
            )),
        );
        assert_eq!(
            permission_descriptor_to_permission_type(&ptz),
            PermissionType::CameraPanTiltZoom
        );
    }

    #[test]
    fn clipboard_write_needs_sanitizing_and_a_gesture() {
        let write = |sanitized: bool, gesture: bool| {
            descriptor(
                PermissionName::CLIPBOARD_WRITE,
                Some(PermissionDescriptorExtension::Clipboard(
                    ClipboardPermissionDescriptor {
                        has_user_gesture: gesture,
                        will_be_sanitized: sanitized,
                    },
                )),
            )
        };
        assert_eq!(
            permission_descriptor_to_permission_type(&write(true, true)),
            PermissionType::ClipboardSanitizedWrite
        );
        assert_eq!(
            permission_descriptor_to_permission_type(&write(true, false)),
            PermissionType::ClipboardReadWrite
        );
        assert_eq!(
            permission_descriptor_to_permission_type(&write(false, true)),
            PermissionType::ClipboardReadWrite
        );
    }

    #[test]
    fn fullscreen_without_gesture_has_no_type_and_with_allow_is_automatic() {
        let fullscreen = |allow: bool| {
            descriptor(
                PermissionName::FULLSCREEN,
                Some(PermissionDescriptorExtension::Fullscreen(
                    FullscreenPermissionDescriptor {
                        allow_without_user_gesture: allow,
                    },
                )),
            )
        };
        assert_eq!(
            maybe_permission_descriptor_to_permission_type(&fullscreen(true)),
            Some(PermissionType::AutomaticFullscreen)
        );
        assert_eq!(
            maybe_permission_descriptor_to_permission_type(&fullscreen(false)),
            None
        );
    }

    #[test]
    fn protected_media_is_not_enabled_on_linux() {
        let pmi = descriptor(PermissionName::PROTECTED_MEDIA_IDENTIFIER, None);
        assert_eq!(maybe_permission_descriptor_to_permission_type(&pmi), None);
    }

    #[test]
    fn descriptors_map_in_order() {
        let list = [
            descriptor(PermissionName::GEOLOCATION, None),
            descriptor(PermissionName::GPU, None),
        ];
        assert_eq!(
            permission_descriptors_to_permission_types(&list),
            vec![PermissionType::Geolocation, PermissionType::Gpu]
        );
    }

    #[test]
    #[should_panic]
    fn descriptor_without_type_panics() {
        let fullscreen = descriptor(PermissionName::FULLSCREEN, None);
        let _ = permission_descriptor_to_permission_type(&fullscreen);
    }
}
