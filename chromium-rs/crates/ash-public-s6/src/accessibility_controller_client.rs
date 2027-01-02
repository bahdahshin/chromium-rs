// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/accessibility_controller_client.h`: the interface that the
//! browser implements so that ash can ask it for accessibility work.

use ash_public_s1::accessibility_controller_enums::{
    AccessibilityAlert, HoverTextPointerType, SelectToSpeakPanelAction,
};
use chromium_base::time::TimeDelta;
use chromium_mojom::ui::accessibility::ax_enums::Gesture;
use ui_gfx_s1::geometry::{Point, PointF};
use ui_gfx_s2::geometry::Rect;

/// `ash::AccessibilityControllerClient`. The `Window`, `Sound` and
/// `LanguageTag` types are the C++ `aura::Window`, `ash::Sound` and
/// `base::i18n::LanguageTag`, which no crate of this tree provides: the caller
/// chooses them.
pub trait AccessibilityControllerClient {
    /// `aura::Window`.
    type Window: ?Sized;
    /// `ash::Sound`: the earcon keys.
    type Sound;
    /// `base::i18n::LanguageTag`.
    type LanguageTag;

    /// Triggers an accessibility alert to give the user feedback.
    fn trigger_accessibility_alert(&self, alert: AccessibilityAlert);

    /// Triggers an accessibility alert with the given `message`.
    fn trigger_accessibility_alert_with_message(&self, message: &str);

    /// Plays an earcon. This method exists because the browser owns all media
    /// playback.
    fn play_earcon(&self, sound_key: Self::Sound);

    /// Initiates play of shutdown sound and returns sound duration.
    fn play_shutdown_sound(&self) -> TimeDelta;

    /// Forwards an accessibility gesture from the touch exploration controller
    /// to ChromeVox.
    fn handle_accessibility_gesture(&self, gesture: Gesture, location: PointF);

    /// Starts or stops dictation. Returns the new dictation state after the
    /// toggle.
    fn toggle_dictation(&self) -> bool;

    /// Cancels all current and queued speech immediately.
    fn silence_spoken_feedback(&self);

    /// Called when we first detect two fingers are held down.
    fn on_two_finger_touch_start(&self);

    /// Called when the user is no longer holding down two fingers.
    fn on_two_finger_touch_stop(&self);

    /// Whether or not to enable toggling spoken feedback via holding down two
    /// fingers on the screen.
    fn should_toggle_spoken_feedback_via_touch(&self) -> bool;

    /// Plays tick sound indicating spoken feedback will be toggled after
    /// countdown.
    fn play_spoken_feedback_toggle_countdown(&self, tick_count: i32);

    /// Requests the Select-to-Speak extension to change its state.
    fn request_select_to_speak_state_change(&self);

    /// Requests that the Accessibility Common extension get the nearest
    /// scrollable bounds to the given point in screen coordinates.
    fn request_autoclick_scrollable_bounds_for_point(&self, point_in_screen: Point);

    /// Dispatches update to Accessibility Common extension when magnifier
    /// bounds have changed.
    fn magnifier_bounds_changed(&self, bounds_in_screen: Rect);

    /// Called when Switch Access is fully disabled by the user accepting the
    /// disable dialog.
    fn on_switch_access_disabled(&self);

    /// Called when an action occurs on the Select-to-speak floating control
    /// panel, with an optional value.
    fn on_select_to_speak_panel_action(&self, action: SelectToSpeakPanelAction, value: f64);

    /// Sets the window that overrides the accessibility window, if any.
    fn set_a11y_override_window(&self, a11y_override_window: Option<&Self::Window>);

    /// Returns the default dictation locale for a user.
    fn get_dictation_default_locale(&self, new_user: bool) -> Self::LanguageTag;

    /// Called when the FaceGaze disable dialog is accepted or rejected.
    fn send_face_gaze_disable_dialog_result_to_settings(&self, accepted: bool);

    /// Dispatches pointer or touch coordinates to the Accessibility Common
    /// extension for Hover Text hit-testing.
    fn on_hover_text_point_updated(
        &self,
        point_in_screen: Point,
        pointer_type: HoverTextPointerType,
    );

    /// Dispatches activation modifier or Escape key state changes to the
    /// Accessibility Common extension for Hover Text.
    fn on_hover_text_key_event(&self, is_active: bool, stop_speech: bool);
}
