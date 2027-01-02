// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Observes the widgets, `views::WidgetObserver`
//! (`ui/views/widget/widget_observer.h`).
//!
//! The C++ class derives from `base::CheckedObserver`. That check is not
//! ported, so this trait has no base. `Widget` is a class of another slice,
//! so it is an associated type. Every method has an empty default, as in
//! the C++.

use ui_gfx_s2::geometry::Rect;

/// Receives widget events.
pub trait WidgetObserver {
    /// The widget type, `views::Widget` in C++.
    type Widget: ?Sized;

    /// Called in the same call as a close request. Deprecated in the C++.
    fn on_widget_closing(&mut self, _widget: &Self::Widget) {}

    /// Called after the event loop reports that the native widget was created.
    fn on_widget_created(&mut self, _widget: &Self::Widget) {}

    /// Called immediately before the widget is destroyed. Deprecated in the C++.
    fn on_widget_destroying(&mut self, _widget: &Self::Widget) {}

    /// Called after the event loop reports that the native widget was
    /// destroyed. Called exactly once for every widget.
    fn on_widget_destroyed(&mut self, _widget: &Self::Widget) {}

    /// Called just before a drag-and-drop session starts.
    fn on_widget_drag_drop_will_start(&mut self, _widget: &Self::Widget) {}

    /// Called when a drag-and-drop session finishes, completed or cancelled.
    fn on_widget_drag_drop_completed(&mut self, _widget: &Self::Widget) {}

    /// Called when `Widget::IsVisible()` changes.
    fn on_widget_visibility_changed(&mut self, _widget: &Self::Widget, _visible: bool) {}

    /// Called when `Widget::IsVisibleOnScreen()` changes. Only macOS in C++.
    fn on_widget_visibility_on_screen_changed(&mut self, _widget: &Self::Widget, _visible: bool) {}

    /// Called when the activation of the widget changes.
    fn on_widget_activation_changed(&mut self, _widget: &Self::Widget, _active: bool) {}

    /// Called when any widget in the tree rooted at `root_widget` becomes
    /// active. `active_widget` is the widget that just became active.
    fn on_widget_tree_activated(
        &mut self,
        _root_widget: &Self::Widget,
        _active_widget: &Self::Widget,
    ) {
    }

    /// Called when the bounds of the widget change.
    fn on_widget_bounds_changed(&mut self, _widget: &Self::Widget, _new_bounds: &Rect) {}

    /// Called when the user starts resizing the window.
    fn on_widget_user_resize_started(&mut self, _widget: &Self::Widget) {}

    /// Called when the user stops resizing the window.
    fn on_widget_user_resize_ended(&mut self, _widget: &Self::Widget) {}

    /// Called when the user starts dragging the window.
    fn on_widget_user_drag_started(&mut self, _widget: &Self::Widget) {}

    /// Called when the user stops dragging the window.
    fn on_widget_user_drag_ended(&mut self, _widget: &Self::Widget) {}

    /// Called when the theme of the widget changes.
    fn on_widget_theme_changed(&mut self, _widget: &Self::Widget) {}

    /// Called when the size constraints of the widget change.
    fn on_widget_size_constraints_changed(&mut self, _widget: &Self::Widget) {}

    /// Called when the display state of the widget changes.
    fn on_widget_show_state_changed(&mut self, _widget: &Self::Widget) {}

    /// Called when `widget` becomes the parent of `child`.
    fn on_widget_child_added(&mut self, _widget: &Self::Widget, _child: &Self::Widget) {}

    /// Called when `widget` stops being the parent of `child`, including when
    /// `child` is being destroyed.
    fn on_widget_child_removed(&mut self, _widget: &Self::Widget, _child: &Self::Widget) {}

    /// Called when the visibility of a window-modal child widget changes.
    fn on_widget_window_modal_visibility_changed(
        &mut self,
        _widget: &Self::Widget,
        _visible: bool,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Closes {
        destroyed: u32,
    }

    impl WidgetObserver for Closes {
        type Widget = u32;

        fn on_widget_destroyed(&mut self, _widget: &u32) {
            self.destroyed += 1;
        }
    }

    #[test]
    fn destroyed_is_called_and_the_rest_are_no_ops() {
        let mut observer = Closes { destroyed: 0 };
        observer.on_widget_destroyed(&1);
        observer.on_widget_visibility_changed(&1, true);
        observer.on_widget_bounds_changed(&1, &Rect::default());
        assert_eq!(observer.destroyed, 1);
    }
}
