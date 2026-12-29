// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_suggestion_flow.h`.

use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use components_autofill_s3::unique_ids::FieldGlobalId;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `PasswordSuggestionFlow`: shows password suggestions for a field.
pub trait PasswordSuggestionFlow {
    /// Invokes the flow by collecting the necessary data and displaying password
    /// suggestions to the user.
    fn run_flow(&mut self, field_id: &FieldGlobalId, bounds: &RectF, text_direction: TextDirection);
}
