// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/web_contents/web_contents_view.h`: the interface
//! that the platform views implement. The types of other slices (views, hosts,
//! drop data, the animation manager) are associated types.

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `content::WebContentsView`.
pub trait WebContentsView {
    /// `gfx::NativeView`.
    type NativeView: Clone;
    /// `gfx::NativeWindow`.
    type NativeWindow: Clone;
    /// `RenderWidgetHost`.
    type RenderWidgetHost;
    /// `RenderWidgetHostViewBase`.
    type RenderWidgetHostViewBase;
    /// `RenderViewHost`.
    type RenderViewHost;
    /// `DropData`.
    type DropData;
    /// `BackForwardTransitionAnimationManager`.
    type BackForwardTransitionAnimationManager;

    /// Returns the native widget that contains the contents of the tab.
    fn get_native_view(&self) -> Self::NativeView;

    /// Returns the native widget with the main content of the tab (the main
    /// render view host, though there may be many popups in the tab as children
    /// of the container).
    fn get_content_native_view(&self) -> Self::NativeView;

    /// Returns the outermost native view. It is the parent for dialog boxes.
    fn get_top_level_native_window(&self) -> Self::NativeWindow;

    /// Computes the rectangle for the native widget that contains the contents
    /// of the tab, in the screen coordinate system.
    fn get_container_bounds(&self) -> Rect;

    /// Sets focus to the native widget for this tab.
    fn focus(&mut self);

    /// Sets focus to the appropriate element when the WebContents is shown the
    /// first time.
    fn set_initial_focus(&mut self);

    /// Stores the currently focused view.
    fn store_focus(&mut self);

    /// Restores focus to the last focused view. If `store_focus()` has not yet
    /// been invoked, `set_initial_focus()` is invoked.
    fn restore_focus(&mut self);

    /// Focuses the first element in the page, or the last one if `reverse` is
    /// true. It is invoked when this tab gets the focus through tab traversal
    /// (`reverse` is true for Shift-Tab).
    fn focus_through_tab_traversal(&mut self, reverse: bool);

    /// Returns the current drop data, if any.
    fn get_drop_data(&self) -> Option<&Self::DropData>;

    /// Returns the bounds of the view in the global screen position.
    fn get_view_bounds(&self) -> Rect;

    /// Resizes the view to the new bounds.
    fn resize(&mut self, new_bounds: &Rect);

    /// Returns the size of the view.
    fn get_size(&self) -> Size;

    fn create_view(&mut self, context: Self::NativeView);

    /// Sets up the view that holds the rendered web page, receives messages for
    /// it, and contains the page plugins. Returns `None` if the view is
    /// synchronously destroyed while being created.
    fn create_view_for_widget(
        &mut self,
        render_widget_host: &Self::RenderWidgetHost,
    ) -> Option<Self::RenderWidgetHostViewBase>;

    /// Creates a new view that holds a non-top-level widget and receives
    /// messages for it.
    fn create_view_for_child_widget(
        &mut self,
        render_widget_host: &Self::RenderWidgetHost,
    ) -> Option<Self::RenderWidgetHostViewBase>;

    /// Sets the page title of the native widgets of the view. The title is
    /// UTF-16, as in `std::u16string`.
    fn set_page_title(&mut self, title: &[u16]);

    /// Invoked when the WebContents is notified that the `blink::WebView` is
    /// ready.
    fn render_view_ready(&mut self);

    /// Invoked when the WebContents is notified that the RenderViewHost has
    /// changed.
    fn render_view_host_changed(
        &mut self,
        old_host: Option<&Self::RenderViewHost>,
        new_host: Option<&Self::RenderViewHost>,
    );

    /// Enables or disables overscroll gesture navigation.
    fn set_overscroll_controller_enabled(&mut self, enabled: bool);

    /// Called when the capturer count of the WebContents changes.
    fn on_capturer_count_changed(&mut self);

    fn fullscreen_state_changed(&mut self, is_fullscreen: bool);

    /// Returns an animation manager that displays a preview of the history page
    /// during a session history navigation gesture. Only non-null if supported
    /// for the platform.
    fn get_back_forward_transition_animation_manager(
        &mut self,
    ) -> Option<&mut Self::BackForwardTransitionAnimationManager>;

    /// Resets the animation manager above.
    fn destroy_back_forward_transition_animation_manager(&mut self);

    /// Cancels any ongoing drag.
    fn cancel_drag(&mut self);
}
