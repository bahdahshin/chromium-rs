// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/camera_sw_privacy_switch_state_observer.{h,cc}`.
//!
//! The C++ class observes the cros-camera service: it waits for the service to
//! be registered with the Mojo service manager, connects to it, and registers
//! itself as an observer. The service calls the `CrosCameraServiceObserver`
//! methods, and this class forwards the software privacy switch state to its callback. The other
//! observer methods do nothing, as in the C++.
//!
//! The service name is not in the source tree (`chromeos::mojo_services`), so
//! the caller passes it to [`CrosCameraSWPrivacySwitchStateObserver::new`].

use std::sync::{Arc, Mutex, PoisonError, Weak};

use media_capture_s1::camera_mojo::{
    CameraAutoFramingState, CameraPrivacySwitchState, CrosCameraService, CrosCameraServiceObserver,
    ServiceManagerProxy,
};
use media_capture_s1::effects_pipeline::EffectsConfig;
use media_capture_s1::mojo_service_manager_observer::MojoServiceManagerObserver;
use media_capture_s1::token_manager::CameraClientType;

/// `CrosCameraSWPrivacySwitchStateObserver::OnSWPrivacySwitchStateChangedCallback`:
/// called with the software privacy switch state.
pub type OnSWPrivacySwitchStateChangedCallback =
    Box<dyn Fn(CameraPrivacySwitchState) + Send + Sync>;

/// `CrosCameraSWPrivacySwitchStateObserver`: observes the software privacy switch state of the cros-camera service.
pub struct CrosCameraSWPrivacySwitchStateObserver {
    _inner: Arc<Inner>,
}

struct Inner {
    service_manager: Arc<dyn ServiceManagerProxy>,
    cros_camera_service_name: String,
    on_sw_privacy_switch_state_changed_callback: OnSWPrivacySwitchStateChangedCallback,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    mojo_service_manager_observer: Option<Box<MojoServiceManagerObserver>>,
    camera_service: Option<Box<dyn CrosCameraService>>,
}

impl CrosCameraSWPrivacySwitchStateObserver {
    /// `CrosCameraSWPrivacySwitchStateObserver::CrosCameraSWPrivacySwitchStateObserver`. `on_sw_privacy_switch_state_changed_callback` runs with the software privacy switch state that the service
    /// reports. `service_manager` is the Mojo service manager, which the C++
    /// reaches through a global.
    pub fn new(
        service_manager: Arc<dyn ServiceManagerProxy>,
        cros_camera_service_name: &str,
        on_sw_privacy_switch_state_changed_callback: OnSWPrivacySwitchStateChangedCallback,
    ) -> Self {
        let inner = Arc::new(Inner {
            service_manager,
            cros_camera_service_name: cros_camera_service_name.to_owned(),
            on_sw_privacy_switch_state_changed_callback,
            state: Mutex::new(State::default()),
        });
        // The observer is created after `inner`, so that its callback can hold
        // a weak handle to it.
        let weak = Arc::downgrade(&inner);
        let mojo_service_manager_observer = MojoServiceManagerObserver::create(
            inner.service_manager.as_ref(),
            &inner.cros_camera_service_name,
            Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    inner.connect_to_camera_service();
                }
            }),
            Box::new(|| {}),
        );
        inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mojo_service_manager_observer = mojo_service_manager_observer;
        Self { _inner: inner }
    }
}

impl Inner {
    /// `ConnectToCameraService`: requests the service, and adds this object as
    /// its observer.
    fn connect_to_camera_service(self: &Arc<Self>) {
        let mut camera_service = self.service_manager.request_cros_camera_service();
        let weak = Arc::downgrade(self);
        camera_service.set_disconnect_handler(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.on_camera_service_connection_error();
            }
        }));
        let observer: Weak<dyn CrosCameraServiceObserver> = Arc::downgrade(self) as _;
        camera_service.add_cros_camera_service_observer(observer);

        // The previous service, if any, is released outside the lock.
        let previous = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .camera_service
            .replace(camera_service);
        drop(previous);
    }

    /// `OnCameraServiceConnectionError`: releases the service.
    fn on_camera_service_connection_error(&self) {
        let previous = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .camera_service
            .take();
        drop(previous);
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Release the members in the order of the C++ destructor: the service,
        // then the service manager observer.
        let state = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        let camera_service = state.camera_service.take();
        let observer = state.mojo_service_manager_observer.take();
        drop(camera_service);
        drop(observer);
    }
}

impl CrosCameraServiceObserver for Inner {
    fn camera_device_activity_change(
        &self,
        _camera_id: i32,
        _opened: bool,
        _client_type: CameraClientType,
    ) {
    }

    fn camera_privacy_switch_state_change(
        &self,
        _state: CameraPrivacySwitchState,
        _camera_id: i32,
    ) {
    }

    fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState) {
        (self.on_sw_privacy_switch_state_changed_callback)(state);
    }

    fn camera_effect_change(&self, _config: Option<EffectsConfig>) {}

    fn auto_framing_state_change(&self, _state: CameraAutoFramingState) {}
}
