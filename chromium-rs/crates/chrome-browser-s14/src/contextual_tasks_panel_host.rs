// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the interface `chrome/browser/contextual_tasks/contextual_tasks_panel_host.h`.
//!
//! The panel that shows the contextual tasks. The platform implementations are
//! in other files, so this module has the types and the trait only.
//!
//! Differences from the C++:
//! - `ContextualTasksPanelHost::Observer` is [`ContextualTasksPanelHostObserver`].
//!   `base::CheckedObserver` is not ported: an observer is held as an `Rc` that
//!   the list keeps as a `Weak`.
//! - `WebContents` is the `WebContentsRef` stand-in, as the traits of the other
//!   crates have associated types that `dyn` cannot name.
//! - `Create(BrowserWindowInterface*)` is [`create`]. Its desktop branch makes
//!   `ContextualTasksPanelHostDesktop`, which is in another slice, so the
//!   class is supplied by a [`ContextualTasksPanelHostFactory`]. The Android
//!   branch is not ported.
//! - The C++ methods without a body in the header are required trait methods,
//!   except the three that the C++ defines on the base class: the defaults
//!   of `SetErrorPageVisible`, `IsErrorPageVisible` and
//!   `GetContentViewportSize` are the trait defaults here, and so is
//!   `AnnounceAlert`.
//! - Text is a `u16` slice, as `std::u16string` may hold any code units.
//! - Methods that are `const` or not `const` in C++ take `&self` here.

use std::rc::Rc;

use content_public_s7::stand_ins::WebContentsRef;
use ui_gfx_s1::geometry::size::Size;

/// `ContextualTasksPanelHost::SurfaceState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceState {
    /// The panel is open.
    Visible,
    /// The panel is dismissed.
    Closed,
}

/// `ContextualTasksPanelHost::StateChangeReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateChangeReason {
    /// For example a swipe down, or the close button.
    UserAction,
    /// For example a priority interruption.
    SystemAction,
}

/// `ContextualTasksPanelHost::AnimationStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationStyle {
    /// Animates the panel open or closed from the edge.
    Standard,
    /// Animates the panel from the bounds of the active tab content.
    TransitionFromTab,
    /// No animation, for example when the user closes the tab.
    NoAnimation,
}

/// `ContextualTasksPanelHost::Observer`: notified of the state changes of the
/// panel UI, such as the ones the user starts.
pub trait ContextualTasksPanelHostObserver {
    /// `OnSurfaceStateChanged()`: the physical UI state changed.
    fn on_surface_state_changed(&self, state: SurfaceState, reason: StateChangeReason);
}

/// `contextual_tasks::ContextualTasksPanelHost`.
pub trait ContextualTasksPanelHost {
    /// Registers `observer`.
    fn add_observer(&self, observer: &Rc<dyn ContextualTasksPanelHostObserver>);

    /// Unregisters `observer`.
    fn remove_observer(&self, observer: &Rc<dyn ContextualTasksPanelHostObserver>);

    /// Shows the panel.
    fn show(&self, animation: AnimationStyle);

    /// Closes the panel. `TransitionFromTab` is not supported for closing.
    fn close(&self, animation: AnimationStyle);

    /// Whether the panel is ready to display WebContents.
    fn is_panel_initialized(&self) -> bool;

    /// Whether the panel is opening for a contextual task, as another feature
    /// might also show the panel.
    fn is_panel_open_for_contextual_task(&self) -> bool;

    /// Whether the panel should not be opened for a contextual task in the
    /// current UI state, for example on desktop when the glic side panel is open.
    fn is_panel_suppressed(&self) -> bool;

    /// For testing only: sets whether the panel should be suppressed.
    fn set_panel_suppressed_for_testing(&self, suppressed: bool);

    /// The WebContents attached to the panel, or `None`.
    fn get_web_contents(&self) -> Option<&dyn WebContentsRef>;

    /// The WebContents that host the WebUI, such as the top toolbar, or `None`.
    fn get_toolbar_web_contents(&self) -> Option<&dyn WebContentsRef>;

    /// Configures the panel to display `web_contents`.
    fn set_web_contents(&self, web_contents: &dyn WebContentsRef);

    /// Toggles the visibility of the protected page error scrim over the panel.
    /// The base class does nothing (`ContextualTasksPanelHost::SetErrorPageVisible`).
    fn set_error_page_visible(&self, _visible: bool) {}

    /// Whether the protected page error scrim is visible. The base class says
    /// no (`ContextualTasksPanelHost::IsErrorPageVisible`).
    fn is_error_page_visible(&self) -> bool {
        false
    }

    /// Announces `text` as an accessibility alert on the panel's toolbar view.
    fn announce_alert(&self, _text: &[u16]) {}

    /// The content viewport size in DIPs, without the side panel border and the
    /// top toolbar, or an empty size if it is not available. The base class gives
    /// `Size()` (`ContextualTasksPanelHost::GetContentViewportSize`).
    fn get_content_viewport_size(&self) -> Size {
        Size::default()
    }
}

/// The platform class that `ContextualTasksPanelHost::Create` makes on the
/// desktop: `ContextualTasksPanelHostDesktop`, which is in another slice. The
/// browser window is the `BrowserWindowInterface` of the C++ signature. Its
/// associated type is named by the implementor, so that no `dyn` type needs it.
pub trait ContextualTasksPanelHostFactory {
    /// `BrowserWindowInterface`.
    type BrowserWindow: ?Sized;

    /// `std::make_unique<ContextualTasksPanelHostDesktop>(browser_window)`.
    fn create_desktop(
        &self,
        browser_window: &Self::BrowserWindow,
    ) -> Box<dyn ContextualTasksPanelHost>;
}

/// `ContextualTasksPanelHost::Create(BrowserWindowInterface* browser_window)` on
/// the desktop platforms, ChromeOS and Linux. The Android branch is not ported.
pub fn create<F: ContextualTasksPanelHostFactory + ?Sized>(
    factory: &F,
    browser_window: &F::BrowserWindow,
) -> Box<dyn ContextualTasksPanelHost> {
    factory.create_desktop(browser_window)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn enums_have_the_three_and_two_cpp_values() {
        assert_ne!(SurfaceState::Visible, SurfaceState::Closed);
        assert_ne!(
            StateChangeReason::UserAction,
            StateChangeReason::SystemAction
        );
        assert_ne!(AnimationStyle::Standard, AnimationStyle::TransitionFromTab);
        assert_ne!(
            AnimationStyle::TransitionFromTab,
            AnimationStyle::NoAnimation
        );
    }

    /// A host that does nothing, and that uses the defaults of the base class.
    struct FakeHost;

    impl ContextualTasksPanelHost for FakeHost {
        fn add_observer(&self, _observer: &Rc<dyn ContextualTasksPanelHostObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn ContextualTasksPanelHostObserver>) {}
        fn show(&self, _animation: AnimationStyle) {}
        fn close(&self, _animation: AnimationStyle) {}
        fn is_panel_initialized(&self) -> bool {
            false
        }
        fn is_panel_open_for_contextual_task(&self) -> bool {
            false
        }
        fn is_panel_suppressed(&self) -> bool {
            false
        }
        fn set_panel_suppressed_for_testing(&self, _suppressed: bool) {}
        fn get_web_contents(&self) -> Option<&dyn WebContentsRef> {
            None
        }
        fn get_toolbar_web_contents(&self) -> Option<&dyn WebContentsRef> {
            None
        }
        fn set_web_contents(&self, _web_contents: &dyn WebContentsRef) {}
    }

    /// Counts the desktop hosts that it makes.
    #[derive(Default)]
    struct FakeFactory {
        created: Cell<usize>,
    }

    impl ContextualTasksPanelHostFactory for FakeFactory {
        type BrowserWindow = str;

        fn create_desktop(&self, _browser_window: &str) -> Box<dyn ContextualTasksPanelHost> {
            self.created.set(self.created.get() + 1);
            Box::new(FakeHost)
        }
    }

    #[test]
    fn create_makes_one_desktop_host_from_the_factory() {
        let factory = FakeFactory::default();
        let host = create(&factory, "browser window");

        assert_eq!(factory.created.get(), 1);
        assert!(host.get_web_contents().is_none());
    }

    #[test]
    fn base_class_defaults_are_no_error_page_and_an_empty_size() {
        let host = FakeHost;
        assert!(!host.is_error_page_visible());
        host.set_error_page_visible(true);
        assert!(!host.is_error_page_visible());
        assert_eq!(host.get_content_viewport_size(), Size::default());
    }
}
