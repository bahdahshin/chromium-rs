// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ui/frame/caption_buttons/snap_controller.h` and `.cc`.
//!
//! `aura::Window` is not in the source tree, so a window is passed as
//! `&dyn Any`. The C++ singleton is per thread here, and holds a `Weak`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `kOneThirdSnapRatio`.
pub const ONE_THIRD_SNAP_RATIO: f32 = 1.0 / 3.0;
/// `kDefaultSnapRatio`.
pub const DEFAULT_SNAP_RATIO: f32 = 0.5;
/// `kTwoThirdSnapRatio`.
pub const TWO_THIRD_SNAP_RATIO: f32 = 2.0 / 3.0;

/// `chromeos::SnapDirection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapDirection {
    /// No snap preview.
    None,
    /// A snap to the primary position: left for landscape display, or right
    /// for secondary display layout; top, or bottom, for portrait display.
    Primary,
    /// A snap to the opposite position of the primary.
    Secondary,
}

/// `SnapController::SnapRequestSource`: where the snap request came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapRequestSource {
    /// Long press on the size button, then a snap button.
    SnapButton,
    /// Hover on the size button, then a snap option in the window layout menu.
    WindowLayoutMenu,
}

/// `chromeos::SnapController`: the pure virtual methods.
pub trait SnapController {
    /// Whether the snapping action on the size button should be enabled.
    fn can_snap(&self, window: &dyn Any) -> bool;
    /// Shows a preview (phantom window) for the given snap direction.
    /// `allow_haptic_feedback` indicates if it should send haptic feedback.
    fn show_snap_preview(&self, window: &dyn Any, snap: SnapDirection, allow_haptic_feedback: bool);
    /// Snaps the window in the given direction, if not `None`. Destroys the
    /// preview window, if any.
    fn commit_snap(
        &self,
        window: &dyn Any,
        snap: SnapDirection,
        snap_ratio: f32,
        snap_request_source: SnapRequestSource,
    );
}

thread_local! {
    /// `g_instance` of the C++ file.
    static INSTANCE: RefCell<Option<Weak<dyn SnapController>>> = const { RefCell::new(None) };
}

/// `SnapController::Get()`.
pub fn get() -> Option<Rc<dyn SnapController>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// Makes a controller the instance that [`get`] returns, as the C++
/// constructor does. Dropping the guard ends it, as the C++ destructor does.
pub struct SnapControllerRegistration {
    controller: Weak<dyn SnapController>,
}

impl SnapControllerRegistration {
    pub fn new(controller: &Rc<dyn SnapController>) -> Self {
        INSTANCE.with(|instance| {
            debug_assert!(
                instance.borrow().is_none(),
                "a controller is already registered"
            );
            *instance.borrow_mut() = Some(Rc::downgrade(controller));
        });
        Self {
            controller: Rc::downgrade(controller),
        }
    }
}

impl Drop for SnapControllerRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| std::rc::Weak::ptr_eq(current, &self.controller));
            debug_assert!(is_this, "the registered controller is not this one");
            *instance.borrow_mut() = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeController {
        commits: RefCell<Vec<(SnapDirection, f32, SnapRequestSource)>>,
    }

    impl SnapController for FakeController {
        fn can_snap(&self, _window: &dyn Any) -> bool {
            true
        }
        fn show_snap_preview(&self, _window: &dyn Any, _snap: SnapDirection, _haptic: bool) {}
        fn commit_snap(
            &self,
            _window: &dyn Any,
            snap: SnapDirection,
            snap_ratio: f32,
            snap_request_source: SnapRequestSource,
        ) {
            self.commits
                .borrow_mut()
                .push((snap, snap_ratio, snap_request_source));
        }
    }

    #[test]
    fn snap_ratios_match_the_cpp_float_values() {
        assert_eq!(ONE_THIRD_SNAP_RATIO, 1.0_f32 / 3.0_f32);
        assert_eq!(DEFAULT_SNAP_RATIO, 0.5);
        assert_eq!(TWO_THIRD_SNAP_RATIO, 2.0_f32 / 3.0_f32);
    }

    #[test]
    fn registration_makes_the_controller_current() {
        assert!(get().is_none());
        let controller: Rc<dyn SnapController> = Rc::new(FakeController::default());
        {
            let _registration = SnapControllerRegistration::new(&controller);
            let window: Rc<dyn Any> = Rc::new(0_u8);
            let current = get();
            assert!(current
                .as_ref()
                .is_some_and(|c| c.can_snap(window.as_ref())));
            if let Some(current) = current {
                current.commit_snap(
                    window.as_ref(),
                    SnapDirection::Primary,
                    TWO_THIRD_SNAP_RATIO,
                    SnapRequestSource::WindowLayoutMenu,
                );
            }
        }
        assert!(get().is_none());
    }
}
