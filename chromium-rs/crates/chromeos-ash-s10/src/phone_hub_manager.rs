// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/phone_hub_manager.h`: the singleton API of
//! the Phone Hub feature, which gives access to its parts.
//!
//! Most parts are in no crate of this port, or are other traits. So each getter
//! returns an associated type, and the implementation names the type it uses. The C++
//! getters return raw pointers that may be null, which here is `None`.

use std::rc::Rc;

use chromium_base::time::Time;

/// `phonehub::PhoneHubManager`.
pub trait PhoneHubManager {
    /// `phonehub::BrowserTabsModelProvider`.
    type BrowserTabsModelProvider: ?Sized;
    /// `phonehub::CameraRollManager`.
    type CameraRollManager: ?Sized;
    /// `phonehub::ConnectionScheduler`.
    type ConnectionScheduler: ?Sized;
    /// `phonehub::DoNotDisturbController`.
    type DoNotDisturbController: ?Sized;
    /// `phonehub::FeatureStatusProvider`.
    type FeatureStatusProvider: ?Sized;
    /// `phonehub::FindMyDeviceController`.
    type FindMyDeviceController: ?Sized;
    /// `phonehub::MultideviceFeatureAccessManager`.
    type MultideviceFeatureAccessManager: ?Sized;
    /// `phonehub::NotificationInteractionHandler`.
    type NotificationInteractionHandler: ?Sized;
    /// `phonehub::NotificationManager`.
    type NotificationManager: ?Sized;
    /// `phonehub::OnboardingUiTracker`.
    type OnboardingUiTracker: ?Sized;
    /// `phonehub::AppStreamLauncherDataModel`.
    type AppStreamLauncherDataModel: ?Sized;
    /// `phonehub::PhoneModel`.
    type PhoneModel: ?Sized;
    /// `phonehub::PingManager`.
    type PingManager: ?Sized;
    /// `phonehub::RecentAppsInteractionHandler`.
    type RecentAppsInteractionHandler: ?Sized;
    /// `phonehub::ScreenLockManager`.
    type ScreenLockManager: ?Sized;
    /// `phonehub::TetherController`.
    type TetherController: ?Sized;
    /// `phonehub::UserActionRecorder`.
    type UserActionRecorder: ?Sized;
    /// `phonehub::IconDecoder`.
    type IconDecoder: ?Sized;
    /// `phonehub::AppStreamManager`.
    type AppStreamManager: ?Sized;
    /// `eche_app::EcheConnectionStatusHandler`.
    type EcheConnectionStatusHandler: ?Sized;
    /// `phonehub::PhoneHubUiReadinessRecorder`.
    type PhoneHubUiReadinessRecorder: ?Sized;
    /// `eche_app::SystemInfoProvider`.
    type SystemInfoProvider: ?Sized;
    /// `phonehub::PhoneHubStructuredMetricsLogger`.
    type PhoneHubStructuredMetricsLogger: ?Sized;

    fn get_browser_tabs_model_provider(&self) -> Option<&Self::BrowserTabsModelProvider>;
    fn get_camera_roll_manager(&self) -> Option<&Self::CameraRollManager>;
    fn get_connection_scheduler(&self) -> Option<&Self::ConnectionScheduler>;
    fn get_do_not_disturb_controller(&self) -> Option<&Self::DoNotDisturbController>;
    fn get_feature_status_provider(&self) -> Option<&Self::FeatureStatusProvider>;
    fn get_find_my_device_controller(&self) -> Option<&Self::FindMyDeviceController>;
    fn get_multidevice_feature_access_manager(
        &self,
    ) -> Option<&Self::MultideviceFeatureAccessManager>;
    fn get_notification_interaction_handler(&self)
        -> Option<&Self::NotificationInteractionHandler>;
    fn get_notification_manager(&self) -> Option<&Self::NotificationManager>;
    fn get_onboarding_ui_tracker(&self) -> Option<&Self::OnboardingUiTracker>;
    fn get_app_stream_launcher_data_model(&self) -> Option<&Self::AppStreamLauncherDataModel>;
    fn get_phone_model(&self) -> Option<&Self::PhoneModel>;
    fn get_ping_manager(&self) -> Option<&Self::PingManager>;
    fn get_recent_apps_interaction_handler(&self) -> Option<&Self::RecentAppsInteractionHandler>;
    fn get_screen_lock_manager(&self) -> Option<&Self::ScreenLockManager>;
    fn get_tether_controller(&self) -> Option<&Self::TetherController>;
    fn get_user_action_recorder(&self) -> Option<&Self::UserActionRecorder>;
    fn get_icon_decoder(&self) -> Option<&Self::IconDecoder>;
    fn get_app_stream_manager(&self) -> Option<&Self::AppStreamManager>;
    fn get_eche_connection_status_handler(&self) -> Option<&Self::EcheConnectionStatusHandler>;
    fn get_phone_hub_ui_readiness_recorder(&self) -> Option<&Self::PhoneHubUiReadinessRecorder>;
    fn get_phone_hub_structured_metrics_logger(
        &self,
    ) -> Option<&Self::PhoneHubStructuredMetricsLogger>;

    /// `SetEcheConnectionStatusHandler`. The C++ setter stores a raw pointer that the
    /// caller owns. Here the manager shares ownership through `Rc`, so it keeps the
    /// handler alive while it holds it. This is a difference from the C++.
    fn set_eche_connection_status_handler(
        &self,
        handler: Option<Rc<Self::EcheConnectionStatusHandler>>,
    );

    /// `SetSystemInfoProvider`. The C++ setter stores a raw pointer that the caller
    /// owns. Here the manager shares ownership through `Rc`, as in
    /// [`Self::set_eche_connection_status_handler`].
    fn set_system_info_provider(&self, provider: Option<Rc<Self::SystemInfoProvider>>);

    /// `GetSystemInfoProvider`.
    fn get_system_info_provider(&self) -> Option<&Self::SystemInfoProvider>;

    /// `GetHostLastSeenTimestamp`: the time of the last successful discovery of the
    /// active host, or `None` if it has not been seen in this Chrome session.
    fn get_host_last_seen_timestamp(&self, callback: Box<dyn FnOnce(Option<Time>)>);
}
