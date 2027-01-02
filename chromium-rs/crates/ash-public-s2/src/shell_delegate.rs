// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/shell_delegate.h` and `ash/shell_delegate.cc`.
//!
//! [`ShellDelegate`] is the interface that the browser implements for Ash. Each
//! `Create...` function of the C++ returns an object that the shell owns, which is
//! a `Box` here. The types of those objects, and of the windows, window states,
//! controllers and URL loader factories that the interface names, belong to other
//! parts of the browser. They are associated types of the trait.
//!
//! The functions with a body in C++ (`ShellDelegate::AllowDefaultTouchActions`
//! and the others in `shell_delegate.cc`) are default methods here. The
//! `BindFingerprint` of the header has an empty body, and is a default method too.
//! The C++ `virtual` destructor is the `Drop` of the implementing type.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::MultiDeviceSetup;
use chromium_mojom::services::device::public::mojom::fingerprint::Fingerprint;
use components_prefs_s2::pref_service::PrefService;
use components_user_manager_s1::account_id::AccountId;
use components_variations_s2::channel::Channel;
use ui_gfx_s1::native_ui_types::NativeWindow;
use url_s2::gurl::GURL;

/// `ShellDelegate::FeedbackSource`: where feedback was sent from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeedbackSource {
    GameDashboard,
    Overview,
    WindowLayoutMenu,
    Sunfish,
}

/// `ash::ShellDelegate`. Implemented by the browser.
pub trait ShellDelegate {
    /// `aura::Window`.
    type Window: ?Sized;
    /// `CaptureModeDelegate`.
    type CaptureModeDelegate: ?Sized;
    /// `ClipboardHistoryControllerDelegate`.
    type ClipboardHistoryControllerDelegate: ?Sized;
    /// `ClipboardImageModelFactory`.
    type ClipboardImageModelFactory: ?Sized;
    /// `CoralDelegate`.
    type CoralDelegate: ?Sized;
    /// `GameDashboardDelegate`.
    type GameDashboardDelegate: ?Sized;
    /// `AcceleratorPrefsDelegate`.
    type AcceleratorPrefsDelegate: ?Sized;
    /// `AccessibilityDelegate`.
    type AccessibilityDelegate: ?Sized;
    /// `BackGestureContextualNudgeController`.
    type BackGestureContextualNudgeController: ?Sized;
    /// `BackGestureContextualNudgeDelegate`.
    type BackGestureContextualNudgeDelegate: ?Sized;
    /// `MediaNotificationProvider`.
    type MediaNotificationProvider: ?Sized;
    /// `NearbyShareController`.
    type NearbyShareController: ?Sized;
    /// `NearbyShareDelegate`.
    type NearbyShareDelegate: ?Sized;
    /// `SavedDeskDelegate`.
    type SavedDeskDelegate: ?Sized;
    /// `api::TasksDelegate`.
    type TasksDelegate: ?Sized;
    /// `TabStripDelegate`.
    type TabStripDelegate: ?Sized;
    /// `FocusModeDelegate`.
    type FocusModeDelegate: ?Sized;
    /// `SystemSoundsDelegate`.
    type SystemSoundsDelegate: ?Sized;
    /// `UserEducationDelegate`.
    type UserEducationDelegate: ?Sized;
    /// `ScannerDelegate`.
    type ScannerDelegate: ?Sized;
    /// `network::SharedURLLoaderFactory`.
    type SharedUrlLoaderFactory: ?Sized;
    /// `WindowState`.
    type WindowState: ?Sized;
    /// `media_session::MediaSessionService`.
    type MediaSessionService: ?Sized;

    /// Creates and returns the delegate of the Capture Mode feature.
    fn create_capture_mode_delegate(
        &self,
        local_state: &mut PrefService,
    ) -> Box<Self::CaptureModeDelegate>;

    /// Creates and returns the delegate of the clipboard history feature.
    fn create_clipboard_history_controller_delegate(
        &self,
    ) -> Box<Self::ClipboardHistoryControllerDelegate>;

    /// Creates and returns the browser-implemented image model factory which
    /// renders html of a clipboard history item.
    fn create_clipboard_image_model_factory(&self) -> Box<Self::ClipboardImageModelFactory>;

    /// Creates and returns the delegate of the Coral feature.
    fn create_coral_delegate(&self) -> Box<Self::CoralDelegate>;

    /// Creates and returns the delegate of the Game Dashboard feature.
    fn create_game_dashboard_delegate(&self) -> Box<Self::GameDashboardDelegate>;

    /// Creates a accelerator_prefs_delegate.
    fn create_accelerator_prefs_delegate(&self) -> Box<Self::AcceleratorPrefsDelegate>;

    /// Creates a accessibility delegate. Shell takes ownership of the delegate.
    fn create_accessibility_delegate(&mut self) -> Box<Self::AccessibilityDelegate>;

    /// Creates a back gesture contextual nudge delegate for `controller`.
    fn create_back_gesture_contextual_nudge_delegate(
        &mut self,
        controller: &mut Self::BackGestureContextualNudgeController,
    ) -> Box<Self::BackGestureContextualNudgeDelegate>;

    fn create_media_notification_provider(&mut self) -> Box<Self::MediaNotificationProvider>;

    fn create_nearby_share_delegate(
        &self,
        controller: &mut Self::NearbyShareController,
    ) -> Box<Self::NearbyShareDelegate>;

    fn create_saved_desk_delegate(&self) -> Box<Self::SavedDeskDelegate>;

    fn create_tasks_delegate(&self) -> Box<Self::TasksDelegate>;

    fn create_tab_strip_delegate(&self) -> Box<Self::TabStripDelegate>;

    /// Creates and returns the delegate for Focus Mode.
    fn create_focus_mode_delegate(&self) -> Box<Self::FocusModeDelegate>;

    /// Creates and returns the delegate of the System Sounds feature.
    fn create_system_sounds_delegate(&self) -> Box<Self::SystemSoundsDelegate>;

    /// Creates and returns the delegate for user education features.
    fn create_user_education_delegate(&self) -> Box<Self::UserEducationDelegate>;

    /// Creates and returns the delegate for the scanner feature.
    fn create_scanner_delegate(&self) -> Box<Self::ScannerDelegate>;

    /// Returns the `SharedURLLoaderFactory` associated with the browser process.
    /// Do not use for requests related to the user profile.
    fn get_browser_process_url_loader_factory(&mut self) -> Rc<Self::SharedUrlLoaderFactory>;

    /// Check whether the current tab of the browser window can go back.
    fn can_go_back(&self, window: NativeWindow<Self::Window>) -> bool;

    /// Sets the tab scrubber `enabled_` field to `enabled`.
    fn set_tab_scrubber_enabled(&mut self, enabled: bool);

    /// Returns true if `window` allows default touch behaviors. If false, it means
    /// no default touch behavior is allowed (i.e., the touch action of window is
    /// cc::TouchAction::kNone). This function is used by BackGestureEventHandler
    /// to decide if we can perform the system default back gesture.
    fn allow_default_touch_actions(&self, _window: NativeWindow<Self::Window>) -> bool {
        true
    }

    /// Returns true if we should wait for touch press ack when deciding if back
    /// gesture can be performed.
    fn should_wait_for_touch_press_ack(&self, _window: NativeWindow<Self::Window>) -> bool {
        false
    }

    /// Binds a fingerprint receiver in the Device Service if possible.
    fn bind_fingerprint(&mut self, _receiver: PendingReceiver<dyn Fingerprint>) {}

    /// Binds a MultiDeviceSetup receiver for the primary profile.
    fn bind_multi_device_setup(&mut self, receiver: PendingReceiver<dyn MultiDeviceSetup>);

    /// Returns an interface to the Media Session service, or null if not
    /// available.
    fn get_media_session_service(&mut self) -> Option<&mut Self::MediaSessionService> {
        None
    }

    fn open_keyboard_shortcut_help_page(&self) {}

    /// Returns if window browser sessions are restoring.
    fn is_session_restore_in_progress(&self) -> bool;

    /// Adjust system configuration for a trusted-pinned (locked fullscreen)
    /// window.
    fn set_up_environment_for_locked_fullscreen(&mut self, window_state: &Self::WindowState);

    /// Ui Dev Tools control.
    fn is_ui_dev_tools_started(&self) -> bool {
        false
    }

    fn start_ui_dev_tools(&mut self) {}

    fn stop_ui_dev_tools(&mut self) {}

    fn get_ui_dev_tools_port(&self) -> i32 {
        -1
    }

    /// Returns true if Chrome was started with --disable-logging-redirect option.
    fn is_logging_redirect_disabled(&self) -> bool;

    /// Returns empty path if user session has not started yet, or path to the
    /// primary user Downloads folder if user has already logged in.
    fn get_primary_user_downloads_folder(&self) -> PathBuf;

    /// Returns the file path from cracking the specified `file_system_url`.
    fn crack_file_system_url(&self, file_system_url: &GURL) -> PathBuf;

    /// Opens the feedback page with pre-populated `source` and
    /// `description_template` fields. Note, this will only be used by features
    /// before they are fully launched or removed.
    fn open_feedback_dialog(
        &mut self,
        source: FeedbackSource,
        description_template: &[u8],
        category_tag: &[u8],
    );

    /// Uploads feedback about a specialized feature after redacting the given
    /// description using the given account ID.
    /// Returns false if there is no feedback uploader for the given account ID.
    /// See //chromeos/ash/components/specialized_features/feedback.h for more
    /// details.
    fn send_specialized_feature_feedback(
        &mut self,
        account_id: &AccountId,
        product_id: i32,
        description: Vec<u8>,
        image: Option<Vec<u8>>,
        image_mime_type: Option<Vec<u8>>,
    ) -> bool;

    /// Calls browser service to open the profile manager.
    fn open_profile_manager(&mut self);

    /// Returns the last committed URL from the web contents if the given `window`
    /// contains a browser frame, otherwise returns GURL::EmptyURL().
    fn get_last_committed_url_for_window_if_any(
        &self,
        _window: NativeWindow<Self::Window>,
    ) -> &GURL {
        GURL::empty_gurl()
    }

    /// Retrieves the release track on which the device resides.
    fn get_channel(&self) -> Channel;

    /// Tells browsers not to ask the user to confirm that they want to close a
    /// window when that window is closed.
    fn force_skip_warning_user_on_close(&mut self, windows: &[NativeWindow<Self::Window>]);

    /// Retrieves the official Chrome version string e.g. 105.0.5178.0.
    fn get_version_string(&self) -> String;

    /// Opens the Multitasking OS Settings page.
    fn open_multitasking_settings(&mut self);

    /// Checks if the command line contains "no-first-run". Some UI's can interfere
    /// with browser tests, which have "no-first-run" on by default.
    fn is_no_first_run_switch_on(&self) -> bool {
        false
    }
}
