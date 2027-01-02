// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/renderer/accessibility/read_anything/read_anything_distiller.h`.
//!
//! The enums of `chrome/common/read_anything/read_anything.mojom` and
//! `read_anything_webui_enums.mojom` that this header uses have no generated
//! crate, so they are ported here as they are written in those files. The
//! `ui::AXTree` that a tree-based engine reads is a type parameter, since this
//! header only passes the pointer on.

use std::rc::Rc;

use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use ui_accessibility_s1::ax_tree_id::AXTreeID;
use ui_color_s1::ax_node_id_forward::AXNodeID;

/// `read_anything::mojom::ReadabilityDistillationReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadabilityDistillationReason {
    /// Triggered by an active AXTree ID change.
    TreeChanged = 0,
    /// Triggered by a page event, e.g. load complete.
    Redistill = 1,
}

/// `read_anything::mojom::DistillationMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistillationMethod {
    /// Main content nodes extracted from the AXTree.
    Screen2x = 0,
    /// HTML extracted from the page's DOM.
    Readability = 1,
}

/// `read_anything::mojom::ReadabilityDistillationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadabilityDistillationResult {
    /// Distillation produced content.
    Success = 0,
    /// Distillation ran and produced no usable content.
    Empty = 1,
    /// Not attempted.
    Ineligible = 2,
    /// Superseded by a newer request, or cancelled on navigation.
    Cancelled = 3,
}

/// `DistillationResult::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistillationResultType {
    /// Screen2x.
    AXNodeIds,
    /// Readability.
    Html,
}

/// `DistillationResult`: the output of a distillation engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DistillationResult {
    pub result_type: DistillationResultType,
    pub tree_id: AXTreeID,
    pub title: String,
    pub node_ids: Vec<AXNodeID>,
    pub html_content: String,
}

impl Default for DistillationResult {
    fn default() -> Self {
        Self {
            result_type: DistillationResultType::AXNodeIds,
            tree_id: AXTreeID::default(),
            title: String::new(),
            node_ids: Vec::new(),
            html_content: String::new(),
        }
    }
}

/// `DistillationRequest`: the input of a distillation.
///
/// `tree` is used by tree-based engines (Screen2x). `reason` is used by
/// DOM-based engines (Readability).
#[derive(Clone, Copy, Debug)]
pub struct DistillationRequest<'a, Tree: ?Sized> {
    /// `raw_ptr<ui::AXTree>`: null when there is no tree.
    pub tree: Option<&'a Tree>,
    pub ukm_source_id: SourceId,
    pub reason: Option<ReadabilityDistillationReason>,
}

impl<Tree: ?Sized> Default for DistillationRequest<'_, Tree> {
    fn default() -> Self {
        Self {
            tree: None,
            ukm_source_id: INVALID_SOURCE_ID,
            reason: None,
        }
    }
}

/// `ReadAnythingDistiller::DistillationCompleteCallback`.
pub type DistillationCompleteCallback = Rc<dyn Fn(&DistillationResult)>;

/// `ReadAnythingDistiller`: the interface that decouples the distillation
/// engines from the presentation. `Tree` is the type of `ui::AXTree`.
pub trait ReadAnythingDistiller<Tree: ?Sized> {
    /// Initiates distillation. Tree-based engines (Screen2x) require a
    /// populated `tree`. DOM-based engines (Readability) only read `reason`.
    fn distill(&mut self, request: &DistillationRequest<'_, Tree>);

    /// Resets the internal state.
    fn reset(&mut self);

    /// Whether a distillation is currently in progress.
    fn is_distillation_in_progress(&self) -> bool;

    /// The distillation method handled by this distiller instance.
    fn get_distillation_method(&self) -> DistillationMethod;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_match_the_mojom_files() {
        assert_eq!(ReadabilityDistillationReason::TreeChanged as i32, 0);
        assert_eq!(ReadabilityDistillationReason::Redistill as i32, 1);
        assert_eq!(DistillationMethod::Screen2x as i32, 0);
        assert_eq!(DistillationMethod::Readability as i32, 1);
        assert_eq!(ReadabilityDistillationResult::Success as i32, 0);
        assert_eq!(ReadabilityDistillationResult::Empty as i32, 1);
        assert_eq!(ReadabilityDistillationResult::Ineligible as i32, 2);
        assert_eq!(ReadabilityDistillationResult::Cancelled as i32, 3);
    }

    #[test]
    fn default_request_has_no_tree_or_reason() {
        let request: DistillationRequest<'_, ()> = DistillationRequest::default();
        assert!(request.tree.is_none());
        assert!(request.reason.is_none());
        assert_eq!(request.ukm_source_id, INVALID_SOURCE_ID);
    }
}
