// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/render_widget_host_view.h`: the view of a render
//! widget, as the embedder sees it.
//!
//! Only the methods whose types are in this port are here. The rest use the
//! native view and accessibility types, the text input client, the touch
//! selection manager, the pointer lock and keyboard lock enums, the screen
//! capture types, the virtual keyboard mode and the `RenderWidgetHost`, which
//! are in other slices or in the platform code. They are listed in `lib.rs`.

use chromium_mojom::skia::public::mojom::skcolor::SkColor;
use chromium_mojom::ui::display::mojom::screen_info::ScreenInfo;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `content::RenderWidgetHostView`. The setters take `&mut self`, because
/// getters return references where the C++ does.
pub trait RenderWidgetHostView {
    /// `SetSize(const gfx::Size&)`.
    fn set_size(&mut self, size: Size);
    /// `EnableAutoResize(const gfx::Size&, const gfx::Size&)`.
    fn enable_auto_resize(&mut self, min_size: Size, max_size: Size);
    /// `DisableAutoResize(const gfx::Size&)`.
    fn disable_auto_resize(&mut self, new_size: Size);
    /// `SetBounds(const gfx::Rect&)`.
    fn set_bounds(&mut self, rect: Rect);
    /// `TransformPointToRootCoordSpaceF(const gfx::PointF&) const`.
    fn transform_point_to_root_coord_space_f(&self, point: PointF) -> PointF;
    /// `TransformRootPointToViewCoordSpace(const gfx::PointF&)`.
    fn transform_root_point_to_view_coord_space(&mut self, point: PointF) -> PointF;
    /// `TryTransformRootPointToViewCoordSpace(const gfx::PointF&)`.
    fn try_transform_root_point_to_view_coord_space(&mut self, point: PointF) -> Option<PointF>;
    /// `Focus()`.
    fn focus(&mut self);
    /// `HasFocus()`.
    fn has_focus(&self) -> bool;
    /// `IsShowing()`.
    fn is_showing(&self) -> bool;
    /// `GetViewBounds()`.
    fn get_view_bounds(&self) -> Rect;
    /// `GetSelectedText()`. `std::u16string`, as `Vec<u16>`.
    fn get_selected_text(&self) -> Vec<u16>;
    /// `SetBackgroundColor(SkColor)`.
    fn set_background_color(&mut self, color: SkColor);
    /// `GetBackgroundColor()`.
    fn get_background_color(&self) -> Option<SkColor>;
    /// `UnlockPointer()`.
    fn unlock_pointer(&mut self);
    /// `IsPointerLocked()`.
    fn is_pointer_locked(&self) -> bool;
    /// `CanBePointerLocked()`.
    fn can_be_pointer_locked(&self) -> bool;
    /// `AccessibilityHasFocus()`.
    fn accessibility_has_focus(&self) -> bool;
    /// `UnlockKeyboard()`.
    fn unlock_keyboard(&mut self);
    /// `IsKeyboardLocked()`.
    fn is_keyboard_locked(&self) -> bool;
    /// `GetVisibleViewportSize()`.
    fn get_visible_viewport_size(&self) -> Size;
    /// `GetVisibleViewportSizeDevicePx()`.
    fn get_visible_viewport_size_device_px(&self) -> Size;
    /// `IsSurfaceAvailableForCopy()`.
    fn is_surface_available_for_copy(&self) -> bool;
    /// `GetScreenInfo() const`.
    fn get_screen_info(&self) -> ScreenInfo;
    /// `GetDeviceScaleFactor() const`.
    fn get_device_scale_factor(&self) -> f32;
    /// `SetActive(bool)`.
    fn set_active(&mut self, active: bool);
    /// `IsHTMLFormPopup() const`.
    fn is_html_form_popup(&self) -> bool;
    /// `HasSavedCompositorFrame() const`.
    fn has_saved_compositor_frame(&self) -> bool;
    /// `SetShouldUseDefaultDeadlineOnResize(bool)`.
    fn set_should_use_default_deadline_on_resize(&mut self, enable: bool);
    /// `SetEvictOnHide(bool)`.
    fn set_evict_on_hide(&mut self, evict_on_hide: bool);
}
