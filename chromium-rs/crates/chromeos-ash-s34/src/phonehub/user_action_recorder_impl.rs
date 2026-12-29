// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/user_action_recorder_impl.{h,cc}`.

use std::rc::Rc;

use chromeos_ash_s21::feature_status_provider::FeatureStatusProvider;
use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;
use chromium_base::metrics::Histograms;

use crate::uma::uma_histograms;

/// The name of the UMA enumeration histogram of the user actions.
pub const COMPLETED_USER_ACTION_HISTOGRAM: &str = "PhoneHub.CompletedUserAction";

/// `UserActionRecorderImpl::UserAction`: the types of user actions. The values
/// are used in metrics. They must not be reused or reordered, and must match
/// `PhoneHubUserAction` in `tools/metrics/histograms/metadata/phonehub/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum UserAction {
    UiOpened = 0,
    Tether = 1,
    Dnd = 2,
    FindMyDevice = 3,
    BrowserTab = 4,
    NotificationDismissal = 5,
    NotificationReply = 6,
    CameraRollDownload = 7,
    AppStreamLauncherOpened = 8,
}

/// `ash::phonehub::UserActionRecorderImpl`.
pub struct UserActionRecorderImpl {
    /// `feature_status_provider_`: not used by the recorder itself.
    feature_status_provider: Rc<dyn FeatureStatusProvider>,
    /// The histograms that the C++ writes through `base::UmaHistogram*`.
    histograms: Histograms,
}

impl UserActionRecorderImpl {
    /// `UserActionRecorderImpl(feature_status_provider)`.
    pub fn new(feature_status_provider: Rc<dyn FeatureStatusProvider>) -> Self {
        UserActionRecorderImpl {
            feature_status_provider,
            histograms: uma_histograms(),
        }
    }

    /// The feature status provider that the recorder was given.
    pub fn feature_status_provider(&self) -> &Rc<dyn FeatureStatusProvider> {
        &self.feature_status_provider
    }

    /// `HandleUserAction`: records the action in the enumeration histogram.
    fn handle_user_action(&self, action: UserAction) {
        self.histograms
            .record(COMPLETED_USER_ACTION_HISTOGRAM, action as i64);
    }
}

impl UserActionRecorder for UserActionRecorderImpl {
    fn record_ui_opened(&self) {
        self.handle_user_action(UserAction::UiOpened);
    }

    fn record_tether_connection_attempt(&self) {
        self.handle_user_action(UserAction::Tether);
    }

    fn record_dnd_attempt(&self) {
        self.handle_user_action(UserAction::Dnd);
    }

    fn record_find_my_device_attempt(&self) {
        self.handle_user_action(UserAction::FindMyDevice);
    }

    fn record_browser_tab_opened(&self) {
        self.handle_user_action(UserAction::BrowserTab);
    }

    fn record_notification_dismiss_attempt(&self) {
        self.handle_user_action(UserAction::NotificationDismissal);
    }

    fn record_notification_reply_attempt(&self) {
        self.handle_user_action(UserAction::NotificationReply);
    }

    fn record_camera_roll_download_attempt(&self) {
        self.handle_user_action(UserAction::CameraRollDownload);
    }

    fn record_app_stream_launcher_opened(&self) {
        self.handle_user_action(UserAction::AppStreamLauncherOpened);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromeos_ash_s21::feature_status_provider::{
        FeatureStatusProvider, FeatureStatusProviderBase,
    };
    use chromeos_ash_s8::phonehub::feature_status::FeatureStatus;
    use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;

    use super::{UserAction, UserActionRecorderImpl, COMPLETED_USER_ACTION_HISTOGRAM};
    use crate::uma::uma_histograms;

    /// `FakeFeatureStatusProvider`, which always reports the status it was given.
    struct FakeFeatureStatusProvider {
        base: FeatureStatusProviderBase,
        status: FeatureStatus,
    }

    impl FeatureStatusProvider for FakeFeatureStatusProvider {
        fn base(&self) -> &FeatureStatusProviderBase {
            &self.base
        }

        fn get_status(&self) -> FeatureStatus {
            self.status
        }
    }

    #[test]
    fn record_actions() {
        let provider: Rc<dyn FeatureStatusProvider> = Rc::new(FakeFeatureStatusProvider {
            base: FeatureStatusProviderBase::default(),
            status: FeatureStatus::EnabledAndConnected,
        });
        let recorder = UserActionRecorderImpl::new(provider);
        // The histogram tester of the C++ test reads the histograms of this thread.
        let histograms = uma_histograms();

        recorder.record_ui_opened();
        recorder.record_tether_connection_attempt();
        recorder.record_dnd_attempt();
        recorder.record_find_my_device_attempt();
        recorder.record_browser_tab_opened();
        recorder.record_notification_dismiss_attempt();
        recorder.record_notification_reply_attempt();
        recorder.record_camera_roll_download_attempt();

        // Each of the actions should have been completed.
        for action in [
            UserAction::UiOpened,
            UserAction::Tether,
            UserAction::Dnd,
            UserAction::FindMyDevice,
            UserAction::BrowserTab,
            UserAction::NotificationDismissal,
            UserAction::NotificationReply,
            UserAction::CameraRollDownload,
        ] {
            assert_eq!(
                histograms.count(COMPLETED_USER_ACTION_HISTOGRAM, action as i64),
                1,
                "{action:?}"
            );
        }
    }
}
