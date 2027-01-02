// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browser_accessibility_state.h`.
//!
//! The C++ class is an interface. Its implementation is in `content/browser`,
//! which is in no slice, so the singleton accessor is not here: the caller
//! passes the instance. `ScopedAccessibilityMode` and `WebContents` are in other
//! slices. They are taken as traits. `FocusedNodeDetails` and the
//! `GlobalDOMNodeId` inside it are ported here, since their headers are in no
//! crate.

use chromium_mojom::third_party::blink::public::mojom::input::focus_type::FocusType;
use content_public_s1::editable_level::EditableLevel;
use content_public_s3::base_stand_ins::CallbackListSubscription;
use ui_accessibility_s1::assistive_tech::AssistiveTech;
use ui_color_s1::ax_mode::AXMode;
use ui_gfx_s2::geometry::rect::Rect;

use crate::weak_document_ptr::WeakDocumentPtr;

/// `content::GlobalDOMNodeId` of `content/public/browser/global_dom_node_id.h`,
/// which is in no slice. The document is held weakly, as in the C++ header.
/// `target_element_dom_id` is `blink::DOMNodeIdType`, a 32-bit id.
pub struct GlobalDomNodeId<H: ?Sized> {
    pub document: WeakDocumentPtr<H>,
    pub target_element_dom_id: u32,
}

/// `content::FocusedNodeDetails`: the node that has focus, as passed to focus
/// callbacks. `H` is the type of the render frame host that holds the node.
pub struct FocusedNodeDetails<H: ?Sized> {
    pub editable_level: EditableLevel,
    pub node_bounds_in_screen: Rect,
    pub focus_type: FocusType,
    pub global_dom_node_id: GlobalDomNodeId<H>,
}

/// `BrowserAccessibilityState::FocusChangedCallback`.
pub type FocusChangedCallback<H> = Box<dyn Fn(&FocusedNodeDetails<H>)>;

/// `content::ScopedAccessibilityMode`: the accessibility mode that a holder
/// keeps on, until it is dropped.
pub trait ScopedAccessibilityMode {}

/// `content::BrowserAccessibilityState`.
pub trait BrowserAccessibilityState {
    /// The render frame host type that `FocusedNodeDetails` refers to.
    type Document: ?Sized;

    /// The mode of the whole process.
    fn get_accessibility_mode(&self) -> AXMode;

    /// The mode of the browser context, which adds to the process mode.
    fn get_accessibility_mode_for_browser_context(
        &self,
        browser_context: &dyn content_public_s7::stand_ins::BrowserContextRef,
    ) -> AXMode;

    fn create_scoped_mode_for_process(&mut self, mode: AXMode) -> Box<dyn ScopedAccessibilityMode>;

    fn create_scoped_mode_for_browser_context(
        &mut self,
        browser_context: &dyn content_public_s7::stand_ins::BrowserContextRef,
        mode: AXMode,
    ) -> Box<dyn ScopedAccessibilityMode>;

    fn create_scoped_mode_for_web_contents(
        &mut self,
        web_contents: &dyn content_public_s7::stand_ins::WebContentsRef,
        mode: AXMode,
    ) -> Box<dyn ScopedAccessibilityMode>;

    fn active_assistive_tech(&self) -> AssistiveTech;

    fn set_performance_filtering_allowed(&mut self, allowed: bool);

    fn is_performance_filtering_allowed(&mut self) -> bool;

    fn set_ax_mode_change_allowed(&mut self, allow: bool);

    fn is_ax_mode_change_allowed(&self) -> bool;

    fn set_activation_from_platform_enabled(&mut self, enabled: bool);

    fn is_activation_from_platform_enabled(&mut self) -> bool;

    fn notify_web_contents_preferences_changed(&self);

    /// `FocusChangedCallback`: runs with the focused node of a page.
    fn register_focus_changed_callback(
        &mut self,
        callback: FocusChangedCallback<Self::Document>,
    ) -> CallbackListSubscription;
}
