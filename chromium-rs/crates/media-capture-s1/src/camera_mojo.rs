// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Mojo interfaces of the camera HAL that the camera HAL dispatcher calls
//! or is called through. The interfaces of `cros_camera_service.mojom`,
//! `cros_camera_client.mojom` and `video_capture_device_info_monitor.mojom` are
//! not generated into `chromium-mojom`, so they are written here with the
//! calls that the dispatcher makes.
//!
//! A pending remote is a boxed trait object. Dropping the box resets the
//! remote, as `mojo::Remote::reset()` does. The Mojo bindings themselves are
//! not part of this crate: the callers of the dispatcher supply them.

use std::sync::Weak;

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::Handle;
use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ErrorOrServiceState, ServiceObserver, ServiceProvider,
};

use crate::effects_pipeline::{EffectsConfig, SetEffectResult};
use crate::token_manager::CameraClientType;

/// `cros::mojom::CameraPrivacySwitchState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CameraPrivacySwitchState {
    #[default]
    Unknown = 0,
    On = 1,
    Off = 2,
}

/// `cros::mojom::CameraAutoFramingState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CameraAutoFramingState {
    #[default]
    Off = 0,
    OnSingle = 1,
    OnMulti = 2,
}

/// `cros::mojom::CameraModule`, which the HAL server returns to a client. The
/// dispatcher only passes it on.
pub trait CameraModule: Send {}

/// A pending `CameraModule` remote.
pub type PendingCameraModule = Box<dyn CameraModule>;

/// `cros::mojom::CameraHalClient`, the remote to a camera HAL client.
pub trait CameraHalClient: Send {
    /// `SetUpChannel`: gives the client the camera module of the HAL server.
    fn set_up_channel(&mut self, camera_module: PendingCameraModule);

    /// `set_disconnect_handler`: `handler` runs when the client disconnects.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce() + Send>);
}

/// `cros::mojom::CrosCameraServiceObserver`. The dispatcher implements the
/// calls; the service calls them through a [`Weak`] handle, which stops working
/// when the dispatcher releases its observer.
pub trait CrosCameraServiceObserver: Send + Sync {
    /// `CameraDeviceActivityChange`.
    fn camera_device_activity_change(
        &self,
        camera_id: i32,
        opened: bool,
        client_type: CameraClientType,
    );

    /// `CameraPrivacySwitchStateChange`.
    fn camera_privacy_switch_state_change(&self, state: CameraPrivacySwitchState, camera_id: i32);

    /// `CameraSWPrivacySwitchStateChange`.
    fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState);

    /// `CameraEffectChange`. A null config is `None`.
    fn camera_effect_change(&self, config: Option<EffectsConfig>);

    /// `AutoFramingStateChange`.
    fn auto_framing_state_change(&self, state: CameraAutoFramingState);
}

/// `cros::mojom::CameraHalDispatcher`, the interface that camera HAL clients
/// call. The dispatcher serves it on the pipes that `ServiceProvider::Request`
/// gives it. The calls are the ones that the dispatcher implements.
pub trait CameraHalDispatcher {
    /// `RegisterClientWithToken`. `callback` gets the result: 0, or `-EPERM`
    /// when the token is not accepted.
    fn register_client_with_token(
        &self,
        client: Box<dyn CameraHalClient>,
        client_type: CameraClientType,
        auth_token: Option<UnguessableToken>,
        callback: Box<dyn FnOnce(i32) + Send>,
    );

    /// `CameraDeviceActivityChange`.
    fn camera_device_activity_change(
        &self,
        camera_id: i32,
        opened: bool,
        client_type: CameraClientType,
    );

    /// `CameraPrivacySwitchStateChange`.
    fn camera_privacy_switch_state_change(&self, state: CameraPrivacySwitchState, camera_id: i32);

    /// `CameraSWPrivacySwitchStateChange`.
    fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState);

    /// `CameraEffectChange`. A null config is `None`.
    fn camera_effect_change(&self, config: Option<EffectsConfig>);

    /// `AutoFramingStateChange`.
    fn auto_framing_state_change(&self, state: CameraAutoFramingState);
}

/// `cros::mojom::CrosCameraService`, the remote to the cros-camera service.
pub trait CrosCameraService: Send {
    /// `GetCameraModule`: replies with the camera module for `client_type`.
    fn get_camera_module(
        &mut self,
        client_type: CameraClientType,
        callback: Box<dyn FnOnce(PendingCameraModule) + Send>,
    );

    /// `SetAutoFramingState`.
    fn set_auto_framing_state(&mut self, state: CameraAutoFramingState);

    /// `GetCameraSWPrivacySwitchState`.
    fn get_camera_sw_privacy_switch_state(
        &mut self,
        callback: Box<dyn FnOnce(CameraPrivacySwitchState) + Send>,
    );

    /// `SetCameraSWPrivacySwitchState`.
    fn set_camera_sw_privacy_switch_state(&mut self, state: CameraPrivacySwitchState);

    /// `GetAutoFramingSupported`.
    fn get_auto_framing_supported(&mut self, callback: Box<dyn FnOnce(bool) + Send>);

    /// `SetCameraEffect`. A null config is `None`.
    fn set_camera_effect(
        &mut self,
        config: Option<EffectsConfig>,
        callback: Box<dyn FnOnce(SetEffectResult) + Send>,
    );

    /// `AddCrosCameraServiceObserver`. The service keeps the handle; its calls
    /// reach the observer while the observer is alive.
    fn add_cros_camera_service_observer(&mut self, observer: Weak<dyn CrosCameraServiceObserver>);

    /// `set_disconnect_handler`: `handler` runs when the service disconnects.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce() + Send>);
}

/// `media::mojom::VideoCaptureDeviceInfoObserver`, which receives the map from
/// camera id to device id.
pub trait VideoCaptureDeviceInfoObserver: Send + Sync {
    /// `OnGetCameraIdToDeviceIdMapping`.
    fn on_get_camera_id_to_device_id_mapping(&self, camera_id: i32, device_id: &str);
}

/// `media::mojom::VideoCaptureDeviceInfoMonitor`, the remote to the service
/// that reports the devices.
pub trait VideoCaptureDeviceInfoMonitor: Send {
    /// `AddVideoCaptureDeviceInfoObserver`.
    fn add_video_capture_device_info_observer(
        &mut self,
        observer: Weak<dyn VideoCaptureDeviceInfoObserver>,
    );

    /// `set_disconnect_handler`: `handler` runs when the service disconnects.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce() + Send>);
}

/// The service manager of the device, as `ash::mojo_service_manager` gives it:
/// the calls that the camera code makes. `is_bound` is false where the
/// endpoint of the service manager is not connected.
pub trait ServiceManagerProxy: Send + Sync {
    /// `IsServiceManagerBound`.
    fn is_bound(&self) -> bool;

    /// `Register`: makes `provider` the provider of `service_name`.
    fn register(&self, service_name: &str, provider: Box<dyn ServiceProvider + Send + Sync>);

    /// `AddServiceObserver`.
    fn add_service_observer(&self, observer: Box<dyn ServiceObserver + Send + Sync>);

    /// `Query`: replies with the state of `service_name`.
    fn query(&self, service_name: &str, callback: Box<dyn FnOnce(ErrorOrServiceState) + Send>);

    /// `Request` of `chromeos.mojo_services.kCrosCameraService`.
    fn request_cros_camera_service(&self) -> Box<dyn CrosCameraService>;

    /// `Request` of `chromeos.mojo_services.kVideoCaptureDeviceInfoMonitor`.
    fn request_video_capture_device_info_monitor(&self) -> Box<dyn VideoCaptureDeviceInfoMonitor>;
}

/// A message pipe that a client sent to `ServiceProvider::Request`.
pub type ReceiverPipe = Handle;

/// `ServiceProvider`, implemented by the dispatcher for the service manager.
pub type ServiceProviderHandle = Box<dyn ServiceProvider + Send + Sync>;
