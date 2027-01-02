// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface for Chrome features to register as suggestion tools. Port of
//! `chrome/browser/selection/suggestion_tool.{h,cc}`.
//!
//! The C++ types `selection::PageContextWithSelection`, `Suggestion` and
//! `mojom::PromptEndpointId` are associated types here, since no crate of the
//! slice has them.

use chromium_proto::components::optimization_guide::proto::features::smart_selection_suggestions::SmartSelectionToolId;

/// `selection::SuggestionTool`.
pub trait SuggestionTool {
    /// `selection::PageContextWithSelection`.
    type PageContext;
    /// The `Suggestion` that the tool creates.
    type Suggestion;
    /// `mojom::PromptEndpointId`.
    type PromptEndpointId;
    /// `optimization_guide::proto::SmartSelectionSuggestion`, the server's
    /// suggestion.
    type ServerSuggestion;

    /// `ToolId`, the tool's identifier (`optimization_guide::proto::SmartSelectionToolId`).
    fn get_tool_id(&self) -> SmartSelectionToolId;

    /// Returns the capabilities that this tool supports (for example tools that
    /// Glic can invoke). The default has none.
    fn get_capabilities(&self) -> Vec<String> {
        Vec::new()
    }

    /// Returns whether this tool may be advertised and executed when
    /// `endpoint_id` is the active prompt endpoint.
    fn is_allowed_for_endpoint(&self, endpoint_id: Self::PromptEndpointId) -> bool;

    /// Turns `server_suggestion` into a suggestion. That is, it acts as a factory
    /// function for suggestions that used this tool.
    fn create_suggestion(
        &mut self,
        context: &Self::PageContext,
        server_suggestion: &Self::ServerSuggestion,
    ) -> Box<Self::Suggestion>;
}
