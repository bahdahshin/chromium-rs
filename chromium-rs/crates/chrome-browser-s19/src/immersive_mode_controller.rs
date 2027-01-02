// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/immersive/immersive_mode_controller.h` and `.cc`.
//!
//! The C++ class has state (the observers and the registration in the window's
//! host), so it is split into the trait [`ImmersiveModeController`], with the
//! virtual methods, and [`ImmersiveModeControllerBase`], with the state that
//! the C++ base class holds. A concrete controller holds a base and implements
//! the trait. `BrowserView` (`chrome/browser/ui/views/frame`) is not in any
//! crate, so it is a stand-in trait that is passed on.
//!
//! `CreateImmersiveModeController` is declared in the C++ header and defined in
//! `immersive_mode_controller_factory.cc`, which is not in this slice.

use std::rc::Rc;

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::BrowserWindowInterface;
use chromium_base::observers::ObserverList;
use ui_base_s3::scoped_unowned_user_data::{ScopedUnownedUserData, UserData};
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// Stands in for `BrowserView`, which no crate has. The controller only passes it on.
pub trait BrowserView {}

/// `ImmersiveRevealedLock`: keeps the top-of-window views revealed for its
/// lifetime.
pub trait ImmersiveRevealedLock {}

/// `ImmersiveModeController::AnimateReveal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimateReveal {
    Yes,
    No,
}

/// `ImmersiveModeController::Observer`. Every method has an empty default.
pub trait ImmersiveModeObserver {
    /// Called when a reveal of the top-of-window views has been initiated.
    fn on_immersive_reveal_started(&self) {}

    /// Called when a reveal of the top-of-window views has finished.
    fn on_immersive_reveal_ended(&self) {}

    /// Called when the immersive mode controller has been destroyed.
    fn on_immersive_mode_controller_destroyed(&self) {}

    /// Called when immersive mode is entered.
    fn on_immersive_fullscreen_entered(&self) {}

    /// Called when immersive mode is exited.
    fn on_immersive_fullscreen_exited(&self) {}
}

/// The state of the C++ base class `ImmersiveModeController`: its observers.
#[derive(Default)]
pub struct ImmersiveModeControllerBase {
    observers: ObserverList<dyn ImmersiveModeObserver>,
}

impl ImmersiveModeControllerBase {
    /// `AddObserver`. Observers are held weakly, as the C++ observers are not owned.
    pub fn add_observer(&self, observer: &Rc<dyn ImmersiveModeObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn ImmersiveModeObserver>) {
        self.observers.remove(observer);
    }

    /// Calls `call` for each observer, in the order they were added.
    pub fn notify(&self, call: impl FnMut(&(dyn ImmersiveModeObserver + 'static))) {
        self.observers.notify(call);
    }
}

impl Drop for ImmersiveModeControllerBase {
    /// `~ImmersiveModeController`: tells the observers that the controller is destroyed.
    fn drop(&mut self) {
        self.observers
            .notify(|observer| observer.on_immersive_mode_controller_destroyed());
    }
}

/// `ImmersiveModeController(UnownedUserDataHost& host)`: registers the
/// controller in the host while the returned guard lives. Concrete controllers
/// keep the guard as a field, as their C++ class keeps `scoped_unowned_user_data_`.
pub fn register_controller<C: UserData>(
    host: Rc<UnownedUserDataHost>,
    controller: &Rc<C>,
) -> ScopedUnownedUserData<C> {
    ScopedUnownedUserData::new(host, Rc::downgrade(controller))
}

/// `ImmersiveModeController::From`: the controller of the concrete type `C`
/// that is registered in the host of the browser window, or `None`.
pub fn from_browser<C: UserData, B: BrowserWindowInterface>(browser: &B) -> Option<Rc<C>> {
    C::get(browser.get_unowned_user_data_host())
}

/// `ImmersiveModeController`: the controller of the immersive mode, where the
/// top-of-window views are hidden until the mouse reaches the top of the screen.
pub trait ImmersiveModeController {
    /// The state of the base class.
    fn base(&self) -> &ImmersiveModeControllerBase;

    /// Must be called after the browser view has a widget and native window.
    fn init(&mut self, browser_view: &dyn BrowserView);

    /// Enables or disables immersive mode.
    fn set_enabled(&mut self, enabled: bool);

    fn is_enabled(&self) -> bool;

    /// True when the top views are fully or partially visible.
    fn is_revealed(&self) -> bool;

    /// Returns the top container's vertical offset relative to its parent.
    fn get_top_container_vertical_offset(&self, top_container_size: Size) -> i32;

    /// Returns a lock which keeps the top-of-window views revealed for its
    /// lifetime. If acquiring the lock causes a reveal, the views animate
    /// according to `animate_reveal`.
    fn get_revealed_lock(
        &mut self,
        animate_reveal: AnimateReveal,
    ) -> Box<dyn ImmersiveRevealedLock>;

    /// Called by the find bar when its visible bounds have changed. The bounds
    /// are empty if the find bar is not visible.
    fn on_find_bar_visible_bounds_changed(&mut self, new_visible_bounds_in_screen: Rect);

    /// Returns true if the controller stays in immersive mode after exiting
    /// fullscreen.
    fn should_stay_immersive_after_exiting_fullscreen(&mut self) -> bool;

    /// Returns the minimum y-offset for the web contents.
    fn get_minimum_content_offset(&self) -> i32;

    /// Returns an offset to add to the vertical origin of the infobar while
    /// laying out the browser view.
    fn get_extra_infobar_offset(&self) -> i32;

    /// Returns true if the top container moves into the overlay view while
    /// immersive fullscreen is enabled. Defaults to true.
    fn should_move_top_container_to_overlay_view(&self) -> bool {
        true
    }

    /// Called when entering or exiting content fullscreen.
    fn on_content_fullscreen_changed(&mut self, is_content_fullscreen: bool);

    /// Called when switching between horizontal and vertical tab strips while
    /// immersive fullscreen is active. Does nothing by default.
    fn on_tab_strip_state_changed(&mut self) {}

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn ImmersiveModeObserver>) {
        self.base().add_observer(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn ImmersiveModeObserver>) {
        self.base().remove_observer(observer);
    }
}

/// The concrete controllers that `chrome::CreateImmersiveModeController` makes.
/// They are classes of `chrome/browser/ui/views/frame` that no crate has yet.
pub trait ImmersiveModeControllerFactory {
    /// `std::make_unique<ImmersiveModeControllerChromeos>(host)`.
    fn chromeos_controller(
        &self,
        host: Rc<UnownedUserDataHost>,
    ) -> Box<dyn ImmersiveModeController>;
    /// `std::make_unique<ImmersiveModeControllerStub>(host)`.
    fn stub_controller(&self, host: Rc<UnownedUserDataHost>) -> Box<dyn ImmersiveModeController>;
}

/// `chrome::CreateImmersiveModeController`, for Linux and ChromeOS. The ChromeOS
/// controller is made on ChromeOS, and the stub on Linux. The window feature
/// controller is used only on Mac, so it is not a parameter here. The Mac branch
/// is not ported.
pub fn create_immersive_mode_controller(
    factory: &dyn ImmersiveModeControllerFactory,
    host: Rc<UnownedUserDataHost>,
    is_chromeos: bool,
) -> Box<dyn ImmersiveModeController> {
    if is_chromeos {
        factory.chromeos_controller(host)
    } else {
        factory.stub_controller(host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Recorder {
        destroyed: RefCell<u32>,
        started: RefCell<u32>,
    }

    impl ImmersiveModeObserver for Recorder {
        fn on_immersive_reveal_started(&self) {
            *self.started.borrow_mut() += 1;
        }
        fn on_immersive_mode_controller_destroyed(&self) {
            *self.destroyed.borrow_mut() += 1;
        }
    }

    #[test]
    fn observers_are_notified_and_removed() {
        let base = ImmersiveModeControllerBase::default();
        let observer = Rc::new(Recorder::default());
        let as_dyn: Rc<dyn ImmersiveModeObserver> = observer.clone();
        base.add_observer(&as_dyn);
        base.notify(|o| o.on_immersive_reveal_started());
        assert_eq!(*observer.started.borrow(), 1);
        base.remove_observer(&as_dyn);
        base.notify(|o| o.on_immersive_reveal_started());
        assert_eq!(*observer.started.borrow(), 1);
    }

    struct FakeFactory {
        calls: Rc<RefCell<Vec<&'static str>>>,
    }

    struct FakeController;

    impl ImmersiveModeController for FakeController {
        fn base(&self) -> &ImmersiveModeControllerBase {
            unreachable!("not used by the test")
        }
        fn init(&mut self, _browser_view: &dyn BrowserView) {}
        fn set_enabled(&mut self, _enabled: bool) {}
        fn is_enabled(&self) -> bool {
            false
        }
        fn is_revealed(&self) -> bool {
            false
        }
        fn get_top_container_vertical_offset(&self, _top_container_size: Size) -> i32 {
            0
        }
        fn get_revealed_lock(
            &mut self,
            _animate_reveal: AnimateReveal,
        ) -> Box<dyn ImmersiveRevealedLock> {
            unreachable!("not used by the test")
        }
        fn on_find_bar_visible_bounds_changed(&mut self, _bounds: Rect) {}
        fn should_stay_immersive_after_exiting_fullscreen(&mut self) -> bool {
            true
        }
        fn get_minimum_content_offset(&self) -> i32 {
            0
        }
        fn get_extra_infobar_offset(&self) -> i32 {
            0
        }
        fn on_content_fullscreen_changed(&mut self, _is_content_fullscreen: bool) {}
    }

    impl ImmersiveModeControllerFactory for FakeFactory {
        fn chromeos_controller(
            &self,
            _host: Rc<UnownedUserDataHost>,
        ) -> Box<dyn ImmersiveModeController> {
            self.calls.borrow_mut().push("chromeos");
            Box::new(FakeController)
        }
        fn stub_controller(
            &self,
            _host: Rc<UnownedUserDataHost>,
        ) -> Box<dyn ImmersiveModeController> {
            self.calls.borrow_mut().push("stub");
            Box::new(FakeController)
        }
    }

    #[test]
    fn the_platform_picks_the_controller() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let factory = FakeFactory {
            calls: calls.clone(),
        };
        let host = Rc::new(UnownedUserDataHost::default());
        let _chromeos = create_immersive_mode_controller(&factory, host.clone(), true);
        let _linux = create_immersive_mode_controller(&factory, host, false);
        assert_eq!(*calls.borrow(), vec!["chromeos", "stub"]);
    }

    #[test]
    fn destruction_notifies_observers() {
        let observer = Rc::new(Recorder::default());
        let as_dyn: Rc<dyn ImmersiveModeObserver> = observer.clone();
        {
            let base = ImmersiveModeControllerBase::default();
            base.add_observer(&as_dyn);
        }
        assert_eq!(*observer.destroyed.borrow(), 1);
    }
}
