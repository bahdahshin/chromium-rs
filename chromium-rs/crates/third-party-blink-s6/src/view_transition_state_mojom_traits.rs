// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/frame/view_transition_state_mojom_traits.cc`.
//!
//! The `Read` functions of the view transition state. The domain types of
//! `blink::ViewTransitionState` are in `view_transition_state.h`, which no crate
//! has, so the domain types are the generated structs of `chromium-mojom`, with
//! the same fields. The C++ reads each field in turn and stops at the first field
//! that fails. The checks of the traits of the fields are here, since their
//! traits are in other headers: a token must not be empty, a resource id must be
//! consistent with its token, a rect or a size must be finite and not negative,
//! and a matrix must be finite. Each `Read` gives `None` where the C++ returns
//! `false`.

use chromium_base::token::UnguessableToken as BaseUnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;
use chromium_mojom::services::viz::public::mojom::compositing::view_transition_element_resource_id::ViewTransitionElementResourceId;
use chromium_mojom::third_party::blink::public::mojom::frame::view_transition_state::{
    ViewTransitionElement, ViewTransitionElementLayeredBoxProperties, ViewTransitionState,
};
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::ViewTransitionToken;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::{RectF, Size, Vector2dF};
use chromium_mojom::ui::gfx::mojom::transform::{Transform, TransformData};

/// `viz::ViewTransitionElementResourceId::kInvalidLocalId`.
const INVALID_LOCAL_ID: u32 = 0;

/// `base::UnguessableToken::Deserialize`: the token is not empty. The traits of
/// `UnguessableToken` give nothing for an empty token, so the read fails.
fn token_is_valid(token: &UnguessableToken) -> bool {
    BaseUnguessableToken::deserialize(token.high, token.low).is_some()
}

/// `TokenMojomTraitsHelper::Read` of `ViewTransitionToken`: the token is not
/// empty.
fn view_transition_token_is_valid(token: &ViewTransitionToken) -> bool {
    token_is_valid(&token.value)
}

/// `ViewTransitionElementResourceId` Read: a token that is present needs a local
/// id that is valid. Without a token, the local id is invalid and it is not a
/// scope snapshot.
fn snapshot_id_is_valid(id: &ViewTransitionElementResourceId) -> bool {
    match &id.transition_token {
        Some(token) => view_transition_token_is_valid(token) && id.local_id != INVALID_LOCAL_ID,
        None => id.local_id == INVALID_LOCAL_ID && !id.for_scope_snapshot,
    }
}

/// `gfx::mojom::RectF` Read: the four values are finite, and the size is not
/// negative.
fn rect_f_is_valid(rect: &RectF) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|value| value.is_finite())
        && rect.width >= 0.0
        && rect.height >= 0.0
}

/// `gfx::mojom::Vector2dF` Read: both values are finite.
fn vector2d_f_is_valid(vector: &Vector2dF) -> bool {
    vector.x.is_finite() && vector.y.is_finite()
}

/// `gfx::mojom::Size` Read: neither dimension is negative.
fn size_is_valid(size: &Size) -> bool {
    size.width >= 0 && size.height >= 0
}

/// `gfx::mojom::Transform` Read: a matrix is finite. A null transform is the
/// identity, which is read as it is.
fn transform_is_valid(transform: &Transform) -> bool {
    match &transform.data {
        Some(TransformData::Matrix(matrix)) => matrix.iter().all(|value| value.is_finite()),
        Some(TransformData::Axis2d(axis)) => {
            vector2d_f_is_valid(&axis.scale) && vector2d_f_is_valid(&axis.translation)
        }
        None => true,
    }
}

fn layered_box_properties_is_valid(properties: &ViewTransitionElementLayeredBoxProperties) -> bool {
    rect_f_is_valid(&properties.content_box) && rect_f_is_valid(&properties.padding_box)
}

fn element_is_valid(element: &ViewTransitionElement) -> bool {
    let captured_rect_is_valid = match &element.captured_rect_in_layout_space {
        Some(rect) => rect_f_is_valid(rect),
        None => true,
    };
    let layered_box_is_valid = match &element.layered_box_properties {
        Some(properties) => layered_box_properties_is_valid(properties),
        None => true,
    };
    rect_f_is_valid(&element.border_box_rect_in_enclosing_layer_css_space)
        && transform_is_valid(&element.viewport_matrix)
        && rect_f_is_valid(&element.overflow_rect_in_layout_space)
        && captured_rect_is_valid
        && snapshot_id_is_valid(&element.snapshot_id)
        && vector2d_f_is_valid(&element.border_offset)
        && layered_box_is_valid
}

/// `StructTraits<ViewTransitionElementLayeredBoxPropertiesDataView, LayeredBoxProperties>::Read`.
/// The box sizing is a mojom enum, and the generated decoder has checked it.
pub fn view_transition_element_layered_box_properties_read(
    data: ViewTransitionElementLayeredBoxProperties,
) -> Option<ViewTransitionElementLayeredBoxProperties> {
    layered_box_properties_is_valid(&data).then_some(data)
}

/// `StructTraits<ViewTransitionElementDataView, ViewTransitionElement>::Read`.
pub fn view_transition_element_read(data: ViewTransitionElement) -> Option<ViewTransitionElement> {
    element_is_valid(&data).then_some(data)
}

/// `StructTraits<ViewTransitionStateDataView, ViewTransitionState>::Read`. The
/// transition token is not empty, and every element is read.
pub fn view_transition_state_read(data: ViewTransitionState) -> Option<ViewTransitionState> {
    let valid = view_transition_token_is_valid(&data.transition_token)
        && size_is_valid(&data.snapshot_root_size_at_capture)
        && snapshot_id_is_valid(&data.subframe_snapshot_id)
        && data.elements.iter().all(element_is_valid);
    valid.then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::third_party::blink::public::mojom::frame::view_transition_state::ViewTransitionElementBoxSizing;

    fn token(high: u64, low: u64) -> ViewTransitionToken {
        ViewTransitionToken {
            value: UnguessableToken { high, low },
        }
    }

    /// A state that the readers accept: a token that is not empty, and no
    /// elements.
    fn valid_state() -> ViewTransitionState {
        ViewTransitionState {
            elements: Vec::new(),
            transition_token: token(1, 2),
            device_pixel_ratio: 2.0,
            next_element_resource_id: 7,
            delay_layer_tree_view_deletion: true,
            ..Default::default()
        }
    }

    #[test]
    fn layered_box_properties_are_copied() {
        let properties = ViewTransitionElementLayeredBoxProperties {
            content_box: RectF::default(),
            padding_box: RectF::default(),
            box_sizing: ViewTransitionElementBoxSizing::kContentBox,
        };
        let read = view_transition_element_layered_box_properties_read(properties.clone());
        assert_eq!(read, Some(properties));
    }

    #[test]
    fn state_is_copied_with_its_elements() {
        let state = valid_state();
        let Some(read) = view_transition_state_read(state.clone()) else {
            panic!("a state with a token must be read");
        };
        assert_eq!(read, state);
        assert_eq!(read.device_pixel_ratio, 2.0);
        assert_eq!(read.next_element_resource_id, 7);
        assert!(read.delay_layer_tree_view_deletion);
        assert!(read.elements.is_empty());
    }

    #[test]
    fn state_with_an_empty_transition_token_is_rejected() {
        let state = ViewTransitionState {
            transition_token: token(0, 0),
            ..valid_state()
        };
        assert_eq!(view_transition_state_read(state), None);
    }

    #[test]
    fn state_with_a_negative_snapshot_root_size_is_rejected() {
        let state = ViewTransitionState {
            snapshot_root_size_at_capture: Size {
                width: -1,
                height: 10,
            },
            ..valid_state()
        };
        assert_eq!(view_transition_state_read(state), None);
    }

    #[test]
    fn element_with_a_resource_id_of_an_empty_token_is_rejected() {
        let element = ViewTransitionElement {
            snapshot_id: ViewTransitionElementResourceId {
                transition_token: Some(token(0, 0)),
                local_id: 3,
                for_scope_snapshot: false,
            },
            ..Default::default()
        };
        assert_eq!(view_transition_element_read(element.clone()), None);
        let state = ViewTransitionState {
            elements: vec![element],
            ..valid_state()
        };
        assert_eq!(view_transition_state_read(state), None);
    }

    /// A resource id with a token needs a local id that is valid; one without a
    /// token needs the invalid local id and no scope snapshot flag.
    #[test]
    fn resource_id_consistency_is_checked() {
        let with_token_and_no_local_id = ViewTransitionElementResourceId {
            transition_token: Some(token(1, 2)),
            local_id: INVALID_LOCAL_ID,
            for_scope_snapshot: false,
        };
        let element = ViewTransitionElement {
            snapshot_id: with_token_and_no_local_id,
            ..Default::default()
        };
        assert_eq!(view_transition_element_read(element), None);

        let without_token_but_with_local_id = ViewTransitionElement {
            snapshot_id: ViewTransitionElementResourceId {
                transition_token: None,
                local_id: 5,
                for_scope_snapshot: false,
            },
            ..Default::default()
        };
        assert_eq!(
            view_transition_element_read(without_token_but_with_local_id),
            None
        );

        let without_token_but_scope_snapshot = ViewTransitionElement {
            snapshot_id: ViewTransitionElementResourceId {
                transition_token: None,
                local_id: INVALID_LOCAL_ID,
                for_scope_snapshot: true,
            },
            ..Default::default()
        };
        assert_eq!(
            view_transition_element_read(without_token_but_scope_snapshot),
            None
        );

        // The default resource id, with no token and no local id, is valid.
        let default_element = ViewTransitionElement::default();
        assert_eq!(
            view_transition_element_read(default_element.clone()),
            Some(default_element)
        );
    }

    #[test]
    fn element_with_a_non_finite_matrix_is_rejected() {
        let mut matrix = [0.0; 16];
        matrix[5] = f64::NAN;
        let element = ViewTransitionElement {
            viewport_matrix: Transform {
                data: Some(TransformData::Matrix(matrix)),
            },
            ..Default::default()
        };
        assert_eq!(view_transition_element_read(element), None);
    }

    #[test]
    fn element_with_a_non_finite_or_negative_rect_is_rejected() {
        let nan_rect = ViewTransitionElement {
            overflow_rect_in_layout_space: RectF {
                x: f32::NAN,
                ..RectF::default()
            },
            ..Default::default()
        };
        assert_eq!(view_transition_element_read(nan_rect), None);

        let negative_width = ViewTransitionElement {
            border_box_rect_in_enclosing_layer_css_space: RectF {
                width: -1.0,
                ..RectF::default()
            },
            ..Default::default()
        };
        assert_eq!(view_transition_element_read(negative_width), None);
    }

    #[test]
    fn element_with_a_non_finite_border_offset_is_rejected() {
        let element = ViewTransitionElement {
            border_offset: Vector2dF {
                x: f32::INFINITY,
                y: 0.0,
            },
            ..Default::default()
        };
        assert_eq!(view_transition_element_read(element), None);
    }

    #[test]
    fn a_null_transform_is_the_identity_and_is_read() {
        let element = ViewTransitionElement {
            viewport_matrix: Transform { data: None },
            ..Default::default()
        };
        assert!(view_transition_element_read(element).is_some());
    }
}
