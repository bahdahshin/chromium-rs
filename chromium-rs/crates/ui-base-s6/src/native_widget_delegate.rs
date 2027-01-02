// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `views::internal::NativeWidgetDelegate`: the calls that a native widget
//! makes to the widget that owns it. Port of
//! `ui/views/widget/native_widget_delegate.h`.
//!
//! The C++ class is a pure virtual interface. The classes that it names
//! (`views::Widget`, `ui::Layer`, `ui::PaintContext`, the events, `SkPath` and
//! `gfx::NativeView`) are in other layers, so they are associated types. Each
//! C++ method keeps its constness: a `const` method takes `&self`.

use ui_base_s5::base_window::WindowShowState;
use ui_gfx_s1::geometry::{Point, Size};

/// `views::internal::NativeWidgetDelegate`.
pub trait NativeWidgetDelegate {
    /// `views::Widget`.
    type Widget: ?Sized;
    /// `gfx::NativeView`.
    type NativeView;
    /// `ui::Layer`.
    type Layer: ?Sized;
    /// `ui::PaintContext`.
    type PaintContext: ?Sized;
    /// `ui::KeyEvent`.
    type KeyEvent: ?Sized;
    /// `ui::MouseEvent`.
    type MouseEvent: ?Sized;
    /// `ui::ScrollEvent`.
    type ScrollEvent: ?Sized;
    /// `ui::GestureEvent`.
    type GestureEvent: ?Sized;
    /// `SkPath`, the hit-test mask.
    type Path: ?Sized;

    /// Returns true if the window is modal.
    fn is_modal(&self) -> bool;

    /// Returns true if the window is a dialog box.
    fn is_dialog_box(&self) -> bool;

    /// Returns true if the window can be activated.
    fn can_activate(&self) -> bool;

    /// Returns true if the native widget has been initialized.
    fn is_native_widget_initialized(&self) -> bool;

    /// Called when the activation state of a window has changed. Returns true
    /// if the event was handled.
    fn on_native_widget_activation_changed(&mut self, active: bool) -> bool;

    /// Returns true if the window's activation change event should be handled.
    fn should_handle_native_widget_activation_changed(&mut self, active: bool) -> bool;

    /// Called when native focus moves from one native view to another.
    fn on_native_focus(&mut self);

    /// Called when the native view loses focus.
    fn on_native_blur(&mut self);

    /// Called when the window is shown or hidden. A visible widget might be
    /// physically invisible on screen, for example on a hidden virtual desktop.
    fn on_native_widget_visibility_changed(&mut self, visible: bool);

    /// Called when the visibility of the window on screen changes.
    fn on_native_widget_visibility_on_screen_changed(&mut self, visible: bool);

    /// Called when the native widget is created.
    fn on_native_widget_created(&mut self);

    /// Called just before the native widget is destroyed. This is the
    /// delegate's last chance to do anything with the native widget handle.
    fn on_native_widget_destroying(&mut self);

    /// Called just after the native widget is destroyed.
    fn on_native_widget_destroyed(&mut self);

    /// Called after the native widget's parent has changed.
    fn on_native_widget_parent_changed(&mut self, parent: Self::NativeView);

    /// The smallest size the window can be resized to by the user.
    fn get_minimum_size(&self) -> Size;

    /// The largest size the window can be resized to by the user.
    fn get_maximum_size(&self) -> Size;

    /// Called when the native widget changed position.
    fn on_native_widget_move(&mut self);

    /// Called when the native widget changed size to `new_size`. This may
    /// happen at the same time as [`Self::on_native_widget_window_show_state_changed`],
    /// for example on maximize.
    fn on_native_widget_size_changed(&mut self, new_size: &Size);

    /// Called when the user begins resizing the window.
    fn on_native_widget_user_resize_started(&mut self);

    /// Called when the user ends resizing the window.
    fn on_native_widget_user_resize_ended(&mut self);

    /// Called when the user begins dragging the window.
    fn on_native_widget_user_drag_started(&mut self);

    /// Called when the user ends dragging the window.
    fn on_native_widget_user_drag_ended(&mut self);

    /// Called when the native widget changes its workspace, or when its
    /// visibility on all workspaces changes.
    fn on_native_widget_workspace_changed(&mut self);

    /// Called when the native widget changes its window state. This may happen
    /// at the same time as [`Self::on_native_widget_size_changed`], for example
    /// on maximize.
    fn on_native_widget_window_show_state_changed(&mut self);

    /// Called when the user begins changing the bounds of the window.
    fn on_native_widget_begin_user_bounds_change(&mut self);

    /// Called when the user ends changing the bounds of the window.
    fn on_native_widget_end_user_bounds_change(&mut self);

    /// Called when the native widget is added to a compositor. On some
    /// platforms the compositor never changes, and this is never called.
    fn on_native_widget_added_to_compositor(&mut self);

    /// Called when the native widget is being removed from a compositor.
    fn on_native_widget_removing_from_compositor(&mut self);

    /// Returns true if the delegate has a focus manager.
    fn has_focus_manager(&self) -> bool;

    /// Paints the root view in `context`. This also refreshes the compositor
    /// tree if necessary.
    fn on_native_widget_paint(&mut self, context: &Self::PaintContext);

    /// Returns the non-client component (see `ui/base/hit_test.h`) that
    /// contains `point`, in client coordinates.
    fn get_non_client_component(&self, point: &Point) -> i32;

    /// Handles a key event.
    fn on_key_event(&mut self, event: &mut Self::KeyEvent);

    /// Handles a mouse event.
    fn on_mouse_event(&mut self, event: &mut Self::MouseEvent);

    /// Called when the mouse capture is lost.
    fn on_mouse_capture_lost(&mut self);

    /// Handles a scroll event.
    fn on_scroll_event(&mut self, event: &mut Self::ScrollEvent);

    /// Handles a gesture event.
    fn on_gesture_event(&mut self, event: &mut Self::GestureEvent);

    /// Runs the native command `command_id`. Returns true if it is handled.
    fn execute_command(&mut self, command_id: i32) -> bool;

    /// Returns true if the window has a hit-test mask.
    fn has_hit_test_mask(&self) -> bool;

    /// Fills in the hit-test mask, if [`Self::has_hit_test_mask`] is true.
    fn get_hit_test_mask(&self, mask: &mut Self::Path);

    /// The widget, if the delegate is one. Mutable access.
    fn as_widget_mut(&mut self) -> Option<&mut Self::Widget>;

    /// The widget, if the delegate is one.
    fn as_widget(&self) -> Option<&Self::Widget>;

    /// Sets up the focus manager with the view that should have focus when the
    /// window is first shown. It takes the intended `show_state` of the window,
    /// which decides whether the window should be focused now or later.
    /// Returns true if the initial focus is set, or if the window should not
    /// set it. Returns false if the caller should set the initial focus.
    fn set_initial_focus(&mut self, show_state: WindowShowState) -> bool;

    /// Returns true if event handling should descend into `child`.
    /// `root_layer` is the layer of the root window and `child_layer` the layer
    /// of `child`. `location` is in terms of the window.
    fn should_descend_into_child_for_event_handling(
        &mut self,
        root_layer: Option<&Self::Layer>,
        child: Self::NativeView,
        child_layer: Option<&Self::Layer>,
        location: &Point,
    ) -> bool;

    /// Processes a previous call to `ScheduleLayout()`.
    fn layout_root_view_if_necessary(&mut self);
}
