// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/selection_bound_mojom_traits.h` and `.cc`: the mojom conversions
//! of `gfx::SelectionBound` and its type.

use chromium_mojom::ui::gfx::mojom::selection_bound as mojom;

use crate::geometry_mojom::{point_f_to_mojom, read_point_f};
use crate::selection_bound::{SelectionBound, SelectionBoundType};

/// `EnumTraits<gfx::mojom::SelectionBoundType, gfx::SelectionBound::Type>::ToMojom`.
pub fn selection_bound_type_to_mojom(input: SelectionBoundType) -> mojom::SelectionBoundType {
    match input {
        SelectionBoundType::Left => mojom::SelectionBoundType::LEFT,
        SelectionBoundType::Right => mojom::SelectionBoundType::RIGHT,
        SelectionBoundType::Center => mojom::SelectionBoundType::CENTER,
        SelectionBoundType::Hidden => mojom::SelectionBoundType::HIDDEN,
        SelectionBoundType::Empty => mojom::SelectionBoundType::EMPTY,
    }
}

/// `EnumTraits<gfx::mojom::SelectionBoundType, gfx::SelectionBound::Type>::FromMojom`.
pub fn selection_bound_type_from_mojom(input: mojom::SelectionBoundType) -> SelectionBoundType {
    match input {
        mojom::SelectionBoundType::LEFT => SelectionBoundType::Left,
        mojom::SelectionBoundType::RIGHT => SelectionBoundType::Right,
        mojom::SelectionBoundType::CENTER => SelectionBoundType::Center,
        mojom::SelectionBoundType::HIDDEN => SelectionBoundType::Hidden,
        mojom::SelectionBoundType::EMPTY => SelectionBoundType::Empty,
    }
}

/// `StructTraits<SelectionBoundDataView, SelectionBound>::Read`. Returns `None`
/// when one of the points is not finite.
pub fn read_selection_bound(input: &mojom::SelectionBound) -> Option<SelectionBound> {
    let mut out = SelectionBound::new();
    out.set_type(selection_bound_type_from_mojom(input.r#type));
    out.set_edge_start(read_point_f(&input.edge_start)?);
    out.set_edge_end(read_point_f(&input.edge_end)?);
    out.set_visible_edge_start(read_point_f(&input.visible_edge_start)?);
    out.set_visible_edge_end(read_point_f(&input.visible_edge_end)?);
    out.set_visible(input.visible);
    Some(out)
}

/// `type` accessor of the mojom struct.
pub fn r#type(input: &SelectionBound) -> mojom::SelectionBoundType {
    selection_bound_type_to_mojom(input.type_())
}

/// `edge_start` accessor of the mojom struct.
pub fn edge_start(
    input: &SelectionBound,
) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF {
    point_f_to_mojom(input.edge_start())
}

/// `edge_end` accessor of the mojom struct.
pub fn edge_end(
    input: &SelectionBound,
) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF {
    point_f_to_mojom(input.edge_end())
}

/// `visible_edge_start` accessor of the mojom struct.
pub fn visible_edge_start(
    input: &SelectionBound,
) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF {
    point_f_to_mojom(input.visible_edge_start())
}

/// `visible_edge_end` accessor of the mojom struct.
pub fn visible_edge_end(
    input: &SelectionBound,
) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF {
    point_f_to_mojom(input.visible_edge_end())
}

/// `visible` accessor of the mojom struct.
pub fn visible(input: &SelectionBound) -> bool {
    input.visible()
}

/// The mojom struct of a selection bound.
pub fn selection_bound_to_mojom(input: &SelectionBound) -> mojom::SelectionBound {
    mojom::SelectionBound {
        r#type: r#type(input),
        edge_start: edge_start(input),
        edge_end: edge_end(input),
        visible_edge_start: visible_edge_start(input),
        visible_edge_end: visible_edge_end(input),
        visible: visible(input),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_gfx_s1::geometry::point_f::PointF;

    #[test]
    fn round_trips() {
        let mut bound = SelectionBound::new();
        bound.set_type(SelectionBoundType::Right);
        bound.set_edge(PointF::new(1.0, 2.0), PointF::new(3.0, 4.0));
        bound.set_visible_edge(PointF::new(1.0, 2.0), PointF::new(3.0, 4.0));
        bound.set_visible(true);
        let mojom_bound = selection_bound_to_mojom(&bound);
        assert_eq!(Some(bound), read_selection_bound(&mojom_bound));
    }
}
