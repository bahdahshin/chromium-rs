// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/exo/wayland/zcr_remote_shell_event_mapping.h`.
//!
//! The C++ structs hold function pointers for the `zcr_remote_shell` and
//! `zcr_remote_output` events, and the versions of the protocol that added each
//! event. The wayland objects are not in any crate, so the `wl_resource` is the
//! type parameter `R`. The `wl_array` of the C++ is a `&[u8]`. The C++ does not
//! say whether the resource arguments may be null, so they are references.

/// The sender of `send_workspace_info`, with the arguments of the C++ in order:
/// the resource, display id hi and lo, the bounds, the insets, the stable
/// insets, the systemui visibility, the transform, whether it is internal, and
/// the identification data.
pub type SendWorkspaceInfo<R> = fn(
    &R,
    u32,
    u32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    u32,
    &[u8],
);

/// `WaylandRemoteOutputEventMapping`: the event senders of the output protocol.
pub struct WaylandRemoteOutputEventMapping<R: ?Sized> {
    /// `send_identification_data(resource, identification_data)`.
    pub send_identification_data: fn(&R, &[u8]),
    /// `send_display_id(resource, display_id_hi, display_id_lo)`.
    pub send_display_id: fn(&R, u32, u32),
    /// `send_port(resource, port)`.
    pub send_port: fn(&R, u32),
    /// `send_insets(resource, left, top, right, bottom)`.
    pub send_insets: fn(&R, i32, i32, i32, i32),
    /// `send_stable_insets(resource, left, top, right, bottom)`.
    pub send_stable_insets: fn(&R, i32, i32, i32, i32),
    /// `send_systemui_behavior(resource, systemui_behavior)`.
    pub send_systemui_behavior: fn(&R, i32),
    /// The protocol version that added `send_systemui_behavior`.
    pub system_ui_behavior_since_version: i32,
    /// The protocol version that added `send_stable_insets`.
    pub stable_insets_since_version: i32,
}

/// `WaylandRemoteShellEventMapping`: the event senders of the shell protocol.
pub struct WaylandRemoteShellEventMapping<R: ?Sized> {
    /// `send_window_geometry_changed(resource, x, y, width, height)`.
    pub send_window_geometry_changed: fn(&R, i32, i32, i32, i32),
    /// `send_change_zoom_level(resource, change)`.
    pub send_change_zoom_level: fn(&R, i32),
    /// `send_state_type_changed(resource, state_type)`.
    pub send_state_type_changed: fn(&R, u32),
    /// `send_bounds_changed_in_output(resource, output, x, y, width, height,
    /// bounds_change_reason)`.
    pub send_bounds_changed_in_output: fn(&R, &R, i32, i32, i32, i32, u32),
    /// `send_bounds_changed(resource, display_id_hi, display_id_lo, x, y, width,
    /// height, bounds_change_reason)`.
    pub send_bounds_changed: fn(&R, u32, u32, i32, i32, i32, i32, u32),
    /// `send_activated(resource, gained_active, lost_active)`.
    pub send_activated: fn(&R, &R, &R),
    /// `send_desktop_focus_state_changed(resource, focus_state)`.
    pub send_desktop_focus_state_changed: fn(&R, u32),
    /// `send_workspace_info(resource, display_id_hi, display_id_lo, x, y, width,
    /// height, inset_left, inset_top, inset_right, inset_bottom,
    /// stable_inset_left, stable_inset_top, stable_inset_right,
    /// stable_inset_bottom, systemui_visibility, transform, is_internal,
    /// identification_data)`.
    pub send_workspace_info: SendWorkspaceInfo<R>,
    /// `send_drag_finished(resource, x, y, canceled)`.
    pub send_drag_finished: fn(&R, i32, i32, i32),
    /// `send_drag_started(resource, direction)`.
    pub send_drag_started: fn(&R, u32),
    /// `send_layout_mode(resource, layout_mode)`.
    pub send_layout_mode: fn(&R, u32),
    /// `send_default_device_scale_factor(resource, scale)`.
    pub send_default_device_scale_factor: fn(&R, i32),
    /// `send_configure(resource, layout_mode)`.
    pub send_configure: fn(&R, u32),
    /// The protocol version that added `send_bounds_changed_in_output`.
    pub bounds_changed_in_output_since_version: i32,
    /// The protocol version that added `send_desktop_focus_state_changed`.
    pub desktop_focus_state_changed_since_version: i32,
    /// The protocol version that added `send_layout_mode`.
    pub layout_mode_since_version: i32,
    /// The protocol version that added `send_default_device_scale_factor`.
    pub default_device_scale_factor_since_version: i32,
    /// The protocol version that added `send_change_zoom_level`.
    pub change_zoom_level_since_version: i32,
    /// The protocol version that added `send_workspace_info`.
    pub send_workspace_info_since_version: i32,
    /// The protocol version that added `set_use_default_scale_cancellation`.
    pub set_use_default_scale_cancellation_since_version: i32,
    /// Whether `send_bounds_changed_in_output` and `send_bounds_changed` take a
    /// bounds change reason that is a float.
    pub has_bounds_change_reason_float: bool,
}
