// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The model of the ambient mode UI, `ash/public/cpp/ambient/ambient_ui_model.h`.
//!
//! The C++ class is a process-wide singleton. Here there is one model per thread:
//! `AmbientUiModel::new` makes the model that `AmbientUiModel::get` returns on that
//! thread, until the last `Rc` of it is dropped.

use std::cell::RefCell;
use std::fmt;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeDelta;

/// The visibility of the screen saver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmbientUiVisibility {
    /// Screen saver should be shown. May not be visible yet due to delay while
    /// preparing media (images/video).
    ShouldShow,
    /// Same as `ShouldShow`, but do not lock screen or acquire wake lock.
    /// `Preview` state is used to show a preview of the screen saver. Users should
    /// be able to exit from the preview mode directly. Hence, no need to lock the
    /// screen or acquire wake lock.
    Preview,
    /// Screen saver is closed; start inactivity timer to restart it.
    Hidden,
    /// Screen saver is closed; all observers and timers are cancelled.
    Closed,
}

impl fmt::Display for AmbientUiVisibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::ShouldShow => "kShown",
            Self::Preview => "kPreview",
            Self::Hidden => "kHidden",
            Self::Closed => "kClosed",
        };
        f.write_str(s)
    }
}

/// The UI that ambient mode shows.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmbientUiMode {
    LockScreenUi = 0,
    InSessionUi = 1,
}

impl AmbientUiMode {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::InSessionUi;
}

impl fmt::Display for AmbientUiMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::LockScreenUi => "kLockScreenUi",
            Self::InSessionUi => "kInSessionUi",
        };
        f.write_str(s)
    }
}

/// How far the UI may be displaced from its position to avoid burn-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmbientJitterConfig {
    pub step_size: i32,
    /// The largest the UI can be globally displaced from its original position in
    /// both x and y directions. Bounds are inclusive. Requirements:
    /// * Range (max_translation - min_translation) must be >= the `step_size`.
    /// * Range must include 0 (the original unshifted position),
    pub x_min_translation: i32,
    pub x_max_translation: i32,
    pub y_min_translation: i32,
    pub y_max_translation: i32,
}

impl AmbientJitterConfig {
    pub const DEFAULT_STEP_SIZE: i32 = 2;
    pub const DEFAULT_MAX_ABS_TRANSLATION: i32 = 10;
}

impl Default for AmbientJitterConfig {
    fn default() -> Self {
        Self {
            step_size: Self::DEFAULT_STEP_SIZE,
            x_min_translation: -Self::DEFAULT_MAX_ABS_TRANSLATION,
            x_max_translation: Self::DEFAULT_MAX_ABS_TRANSLATION,
            y_min_translation: -Self::DEFAULT_MAX_ABS_TRANSLATION,
            y_max_translation: Self::DEFAULT_MAX_ABS_TRANSLATION,
        }
    }
}

/// The delay to show ambient mode after lock screen is activated.
pub const LOCK_SCREEN_INACTIVITY_TIMEOUT: TimeDelta = TimeDelta::from_secs(7);
/// The delay between ambient mode starts and enabling lock screen.
pub const LOCK_SCREEN_BACKGROUND_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);
/// The interval to refresh photos.
pub const PHOTO_REFRESH_INTERVAL: TimeDelta = TimeDelta::from_secs(60);
/// The default animation playback speed.
pub const ANIMATION_PLAYBACK_SPEED: f32 = 1.0;
pub const MANAGED_SCREENSAVER_INACTIVITY_TIMEOUT: TimeDelta = TimeDelta::from_secs(7);
pub const MANAGED_SCREENSAVER_IMAGE_REFRESH_INTERVAL: TimeDelta = TimeDelta::from_secs(60);

const SLIDESHOW_PERIPHERAL_UI_JITTER_CONFIG: AmbientJitterConfig = AmbientJitterConfig {
    step_size: 5,
    x_min_translation: 0,
    x_max_translation: 20,
    y_min_translation: -20,
    y_max_translation: 0,
};

const ANIMATION_JITTER_CONFIG: AmbientJitterConfig = AmbientJitterConfig {
    step_size: 2,
    x_min_translation: -10,
    x_max_translation: 10,
    y_min_translation: -10,
    y_max_translation: 10,
};

/// Observer of the ambient mode model. The notifications have default bodies that
/// do nothing.
pub trait AmbientUiModelObserver {
    /// Invoked when the Ambient Mode UI visibility changed.
    fn on_ambient_ui_visibility_changed(&self, _visibility: AmbientUiVisibility) {}
    fn on_lock_screen_inactivity_timeout_changed(&self, _timeout: TimeDelta) {}
    fn on_background_lock_screen_timeout_changed(&self, _timeout: TimeDelta) {}
}

thread_local! {
    static CURRENT_MODEL: RefCell<Option<Weak<AmbientUiModel>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug)]
struct ModelState {
    ui_visibility: AmbientUiVisibility,
    lock_screen_inactivity_timeout: TimeDelta,
    background_lock_screen_timeout: TimeDelta,
    photo_refresh_interval: TimeDelta,
    animation_playback_speed: f32,
    jitter_config_for_testing: Option<AmbientJitterConfig>,
}

/// The ambient mode UI model.
pub struct AmbientUiModel {
    state: RefCell<ModelState>,
    observers: ObserverList<dyn AmbientUiModelObserver>,
}

impl AmbientUiModel {
    /// Returns the model of this thread, if one is alive.
    pub fn get() -> Option<Rc<AmbientUiModel>> {
        CURRENT_MODEL.with(|c| c.borrow().as_ref().and_then(Weak::upgrade))
    }

    /// Makes a model and makes it the one that `get` returns.
    ///
    /// Panics in debug builds if another model of this thread is alive.
    pub fn new() -> Rc<Self> {
        let model = Rc::new(Self {
            state: RefCell::new(ModelState {
                ui_visibility: AmbientUiVisibility::Closed,
                lock_screen_inactivity_timeout: LOCK_SCREEN_INACTIVITY_TIMEOUT,
                background_lock_screen_timeout: LOCK_SCREEN_BACKGROUND_TIMEOUT,
                photo_refresh_interval: PHOTO_REFRESH_INTERVAL,
                animation_playback_speed: ANIMATION_PLAYBACK_SPEED,
                jitter_config_for_testing: None,
            }),
            observers: ObserverList::default(),
        });
        CURRENT_MODEL.with(|c| {
            let mut current = c.borrow_mut();
            debug_assert!(current.as_ref().and_then(Weak::upgrade).is_none());
            *current = Some(Rc::downgrade(&model));
        });
        model
    }

    pub fn add_observer(&self, observer: &Rc<dyn AmbientUiModelObserver>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn AmbientUiModelObserver>) {
        self.observers.remove(observer);
    }

    /// Updates current UI visibility and notifies all subscribers.
    pub fn set_ui_visibility(&self, visibility: AmbientUiVisibility) {
        {
            let mut state = self.state.borrow_mut();
            if state.ui_visibility == visibility {
                return;
            }
            state.ui_visibility = visibility;
        }
        self.notify_ambient_ui_visibility_changed(visibility);
    }

    pub fn ui_visibility(&self) -> AmbientUiVisibility {
        self.state.borrow().ui_visibility
    }

    pub fn set_lock_screen_inactivity_timeout(&self, timeout: TimeDelta) {
        let changed = {
            let mut state = self.state.borrow_mut();
            if timeout == state.lock_screen_inactivity_timeout {
                false
            } else {
                state.lock_screen_inactivity_timeout = timeout;
                true
            }
        };
        if changed {
            self.notify_lock_screen_inactivity_timeout_changed(timeout);
        }
    }

    pub fn lock_screen_inactivity_timeout(&self) -> TimeDelta {
        self.state.borrow().lock_screen_inactivity_timeout
    }

    pub fn set_background_lock_screen_timeout(&self, timeout: TimeDelta) {
        let changed = {
            let mut state = self.state.borrow_mut();
            if timeout == state.background_lock_screen_timeout {
                false
            } else {
                state.background_lock_screen_timeout = timeout;
                true
            }
        };
        if changed {
            self.notify_background_lock_screen_timeout_changed(timeout);
        }
    }

    pub fn background_lock_screen_timeout(&self) -> TimeDelta {
        self.state.borrow().background_lock_screen_timeout
    }

    pub fn set_photo_refresh_interval(&self, interval: TimeDelta) {
        self.state.borrow_mut().photo_refresh_interval = interval;
    }

    pub fn photo_refresh_interval(&self) -> TimeDelta {
        self.state.borrow().photo_refresh_interval
    }

    pub fn set_animation_playback_speed(&self, animation_playback_speed: f32) {
        self.state.borrow_mut().animation_playback_speed = animation_playback_speed;
    }

    pub fn animation_playback_speed(&self) -> f32 {
        self.state.borrow().animation_playback_speed
    }

    pub fn get_slideshow_peripheral_ui_jitter_config(&self) -> AmbientJitterConfig {
        self.state
            .borrow()
            .jitter_config_for_testing
            .unwrap_or(SLIDESHOW_PERIPHERAL_UI_JITTER_CONFIG)
    }

    pub fn get_animation_jitter_config(&self) -> AmbientJitterConfig {
        self.state
            .borrow()
            .jitter_config_for_testing
            .unwrap_or(ANIMATION_JITTER_CONFIG)
    }

    fn notify_ambient_ui_visibility_changed(&self, visibility: AmbientUiVisibility) {
        self.observers
            .notify(|o| o.on_ambient_ui_visibility_changed(visibility));
    }

    fn notify_lock_screen_inactivity_timeout_changed(&self, timeout: TimeDelta) {
        self.observers
            .notify(|o| o.on_lock_screen_inactivity_timeout_changed(timeout));
    }

    fn notify_background_lock_screen_timeout_changed(&self, timeout: TimeDelta) {
        self.observers
            .notify(|o| o.on_background_lock_screen_timeout_changed(timeout));
    }

    /// Does not modify jitter calculators that have already been created. All
    /// jitter calculators created after this, such as if ambient is stopped and
    /// restarted, will have the new config.
    pub fn set_jitter_config_for_testing(&self, jitter_config: AmbientJitterConfig) {
        self.state.borrow_mut().jitter_config_for_testing = Some(jitter_config);
    }
}

impl Drop for AmbientUiModel {
    fn drop(&mut self) {
        let this: *const AmbientUiModel = self;
        CURRENT_MODEL.with(|c| {
            let mut current = c.borrow_mut();
            let is_this = current
                .as_ref()
                .is_some_and(|w| std::ptr::eq(w.as_ptr(), this));
            debug_assert!(is_this);
            if is_this {
                *current = None;
            }
        });
    }
}
