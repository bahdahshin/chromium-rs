// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/shelf/shelf_tooltip_delegate.h`: the delegate of the shelf tooltips.
//!
//! The C++ `aura::Window`, `views::View` and `ui::Event` are associated types,
//! since the views and the events are not in this slice.

use ui_gfx_s1::geometry::point::Point;

/// `ash::ShelfTooltipDelegate::NoPreviewReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPreviewReason {
    /// The shelf item has multiple windows and uses an application menu instead
    /// of a tooltip.
    UseAppMenu,
    /// The view is not a shelf item, or its shelf item has no open window.
    NoSingleWindow,
}

/// `ash::ShelfTooltipDelegate`.
pub trait ShelfTooltipDelegate {
    /// `aura::Window`.
    type Window;
    /// `views::View`.
    type View;
    /// `ui::Event`.
    type Event;

    /// Returns true if a tooltip should be shown for `view`.
    fn should_show_tooltip_for_view(&self, view: &Self::View) -> bool;

    /// Returns true if the mouse cursor exits the area for shelf tooltip, in the
    /// coordinates of `delegate_view`.
    fn should_hide_tooltip(&self, cursor_point: &Point, delegate_view: &mut Self::View) -> bool;

    /// Returns the title of `view`.
    fn get_title_for_view(&self, view: &Self::View) -> Vec<u16>;

    /// Returns the single open window of `view`'s shelf item to preview. If the
    /// shelf item has multiple windows, shows the application menu if
    /// `show_app_menu` is true and returns [`NoPreviewReason::UseAppMenu`].
    /// The window is owned by the delegate's environment, so it is borrowed.
    fn get_preview_window_or_show_app_menu<'a>(
        &'a mut self,
        view: &mut Self::View,
        show_app_menu: bool,
    ) -> Result<&'a Self::Window, NoPreviewReason>;

    /// Returns the view that should handle `event`, or `None` as the C++ null
    /// pointer. The view is owned by its widget tree, so it is borrowed.
    fn get_view_for_event<'a>(&'a mut self, event: &Self::Event) -> Option<&'a mut Self::View>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq)]
    struct FakeView {
        id: u32,
    }

    struct FakeDelegate {
        view: FakeView,
        window: u32,
    }

    impl ShelfTooltipDelegate for FakeDelegate {
        type Window = u32;
        type View = FakeView;
        type Event = ();

        fn should_show_tooltip_for_view(&self, view: &FakeView) -> bool {
            view.id != 0
        }

        fn should_hide_tooltip(
            &self,
            _cursor_point: &Point,
            _delegate_view: &mut FakeView,
        ) -> bool {
            false
        }

        fn get_title_for_view(&self, _view: &FakeView) -> Vec<u16> {
            Vec::new()
        }

        fn get_preview_window_or_show_app_menu<'a>(
            &'a mut self,
            _view: &mut FakeView,
            show_app_menu: bool,
        ) -> Result<&'a u32, NoPreviewReason> {
            if show_app_menu {
                Err(NoPreviewReason::UseAppMenu)
            } else {
                Ok(&self.window)
            }
        }

        fn get_view_for_event<'a>(&'a mut self, _event: &()) -> Option<&'a mut FakeView> {
            Some(&mut self.view)
        }
    }

    #[test]
    fn view_for_event_is_the_delegates_own_view() {
        let mut delegate = FakeDelegate {
            view: FakeView { id: 7 },
            window: 3,
        };
        let view = delegate.get_view_for_event(&()).expect("a view");
        assert_eq!(view.id, 7);
        view.id = 8;
        assert_eq!(delegate.view, FakeView { id: 8 });
    }

    #[test]
    fn preview_window_is_borrowed_or_the_app_menu_is_used() {
        let mut delegate = FakeDelegate {
            view: FakeView::default(),
            window: 3,
        };
        let mut view = FakeView { id: 1 };
        assert!(delegate.should_show_tooltip_for_view(&view));
        assert_eq!(
            delegate.get_preview_window_or_show_app_menu(&mut view, false),
            Ok(&3)
        );
        assert_eq!(
            delegate.get_preview_window_or_show_app_menu(&mut view, true),
            Err(NoPreviewReason::UseAppMenu)
        );
    }
}
