// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/surface_embed_connector.h`.

use components_viz_s2::frame_sink_id::FrameSinkId;
use components_viz_s2::local_surface_id::LocalSurfaceId;
use content_public_s7::stand_ins::RenderFrameHost;
use ui_accessibility_s1::ax_tree_id::AXTreeID;
use ui_color_s1::ax_node_id_forward::AXNodeID;
use ui_gfx_s1::geometry::size::Size;

/// `SurfaceEmbedConnector::PinchGestureMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinchGestureMode {
    /// `kScaleChildWebContents`.
    ScaleChildWebContents,
    /// `kDelegateToParentWebContents`. The default of `Attach`.
    DelegateToParentWebContents,
}

/// `blink::mojom::FrameVisibility`. The mojom enum is generated in
/// `chromium-mojom`.
pub use chromium_mojom::third_party::blink::public::mojom::frame::lifecycle::FrameVisibility;
/// `blink::FrameVisualProperties`.
pub use third_party_blink_s6::frame_visual_properties::FrameVisualProperties;

/// `SurfaceEmbedConnector::Delegate`.
pub trait SurfaceEmbedConnectorDelegate {
    /// `SetFrameSinkId(frame_sink_id, allow_paint_holding)`.
    fn set_frame_sink_id(&self, frame_sink_id: &FrameSinkId, allow_paint_holding: bool);
    /// `UpdateLocalSurfaceIdFromChild(local_surface_id)`.
    fn update_local_surface_id_from_child(&self, local_surface_id: &LocalSurfaceId);
    /// `DetachedByHost()`.
    fn detached_by_host(&self);
    /// `IsAttachedForTesting()`.
    fn is_attached_for_testing(&self) -> bool;
    /// `ChildProcessGone()`.
    fn child_process_gone(&self);
    /// `RequestFocusOnEmbedElement()`.
    fn request_focus_on_embed_element(&self);
    /// `AdvanceFocusFromEmbedElement(reverse)`.
    fn advance_focus_from_embed_element(&self, reverse: bool);
}

/// `content::SurfaceEmbedConnector`. `Attach` and `Detach` are associated
/// functions of the embedder.
pub trait SurfaceEmbedConnector {
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `Attach(child_web_contents, outer_document_rfh, delegate, pinch_gesture_mode)`.
    fn attach(
        child_web_contents: &Self::WebContents,
        outer_document_rfh: &dyn RenderFrameHost,
        delegate: &dyn SurfaceEmbedConnectorDelegate,
        pinch_gesture_mode: PinchGestureMode,
    ) where
        Self: Sized;
    /// `Detach(child_web_contents)`.
    fn detach(child_web_contents: &Self::WebContents)
    where
        Self: Sized;
    /// `GetDelegate()`.
    fn get_delegate(&self) -> Option<&dyn SurfaceEmbedConnectorDelegate>;
    /// `OnVisibilityChanged(visibility)`.
    fn on_visibility_changed(&self, visibility: FrameVisibility);
    /// `OnSynchronizeVisualProperties(visual_properties)`.
    fn on_synchronize_visual_properties(&self, visual_properties: &FrameVisualProperties);
    /// `UpdateRenderThrottlingStatus(is_throttled, subtree_throttled, display_locked)`.
    fn update_render_throttling_status(
        &self,
        is_throttled: bool,
        subtree_throttled: bool,
        display_locked: bool,
    );
    /// `GetFrameSinkId()`.
    fn get_frame_sink_id(&self) -> &FrameSinkId;
    /// `GetCssZoomFactorForTesting()`.
    fn get_css_zoom_factor_for_testing(&self) -> f64;
    /// `GetLocalFrameSizeInPixelsForTesting()`.
    fn get_local_frame_size_in_pixels_for_testing(&self) -> &Size;
    /// `IsThrottledForTesting()`.
    fn is_throttled_for_testing(&self) -> bool;
    /// `IsSubtreeThrottledForTesting()`.
    fn is_subtree_throttled_for_testing(&self) -> bool;
    /// `IsDisplayLockedForTesting()`.
    fn is_display_locked_for_testing(&self) -> bool;
    /// `GetPinchGestureModeForTesting()`.
    fn get_pinch_gesture_mode_for_testing(&self) -> PinchGestureMode;
    /// `SetPinchGestureMode(mode)`.
    fn set_pinch_gesture_mode(&self, mode: PinchGestureMode);
    /// `SetParentAccessibilityInfo(ax_node_id, ax_tree_id)`.
    fn set_parent_accessibility_info(&self, ax_node_id: AXNodeID, ax_tree_id: &AXTreeID);
    /// `GetParentAXTreeID()`.
    fn get_parent_ax_tree_id(&self) -> AXTreeID;
}
