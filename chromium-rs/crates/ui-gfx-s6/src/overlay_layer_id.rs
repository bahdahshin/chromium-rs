// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/overlay_layer_id.h` and `overlay_layer_id.cc`: an identifier for an
//! overlay layer that is unique within a frame.

/// `OverlayLayerId::NamespaceId`: `(first, second)`. The value `(0, 0)` is not
/// allowed for a renderer layer.
pub type NamespaceId = (u32, u32);

/// `OverlayLayerId::RenderPassId`, the value of `base::IdTypeU64<AggregatedRenderPass>`.
/// The typed id of `viz` is not ported, so the raw value is used.
pub type RenderPassId = u64;

/// `OverlayLayerId::SharedQuadStateLayerId`: the namespace, the layer id and the
/// `SharedQuadState` z order.
pub type SharedQuadStateLayerId = (NamespaceId, u32, u32);

/// `OverlayLayerId::VizInternalId`: named layers that viz creates, which do not
/// map back to anything in a compositor frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VizInternalId {
    OsCompositorRoot,
    DelegatedInkTrail,
    BackgroundColorLayer,
    DebugLayer,
}

/// `OverlayLayerId::RendererLayer`: a layer id built from a `cc::Layer` and the
/// frame sink it came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct RendererLayer {
    /// See `viz::SharedQuadState::layer_namespace_id`. A value of 0 is reserved for
    /// viz use.
    layer_namespace_id: NamespaceId,
    /// See `viz::SharedQuadState::layer_id`.
    layer_id: u32,
    /// An identifier to disambiguate multiple `SharedQuadState` produced by the
    /// same `cc::Layer`.
    sqs_z_order: u32,
}

/// The variants of `OverlayLayerId::impl_`, in the order of the C++ `std::variant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Impl {
    VizInternal(VizInternalId),
    /// The `RenderPassId` as bytes, in native endian order. This keeps `impl_`
    /// from being aligned to 8 bytes.
    RenderPass([u8; 8]),
    Renderer(RendererLayer),
}

/// `gfx::OverlayLayerId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OverlayLayerId {
    impl_: Impl,
    /// This is non-zero and used for child layers when a cc layer has more than one
    /// quad under it. When this is zero this id refers to the container node that
    /// represents the cc layer itself.
    z_order: u32,
}

impl Default for OverlayLayerId {
    /// The default instance represents the implicit root node of the OS compositor
    /// tree.
    fn default() -> Self {
        Self {
            impl_: Impl::VizInternal(VizInternalId::OsCompositorRoot),
            z_order: 0,
        }
    }
}

impl OverlayLayerId {
    /// The C++ constructor `OverlayLayerId(layer_namespace_id, layer_id, sqs_z_order)`.
    ///
    /// # Panics
    ///
    /// Panics if `layer_namespace_id` is `(0, 0)`, as the C++ `CHECK` does.
    pub fn new(layer_namespace_id: NamespaceId, layer_id: u32, sqs_z_order: u32) -> Self {
        // See `viz::FrameSinkId::is_valid()`.
        assert!(layer_namespace_id.0 != 0 || layer_namespace_id.1 != 0);
        Self {
            impl_: Impl::Renderer(RendererLayer {
                layer_namespace_id,
                layer_id,
                sqs_z_order,
            }),
            z_order: 0,
        }
    }

    /// `MakeVizInternal`: a named layer for internal viz use.
    pub fn make_viz_internal(layer_id: VizInternalId) -> Self {
        Self {
            impl_: Impl::VizInternal(layer_id),
            z_order: 0,
        }
    }

    /// `MakeVizInternalRenderPass`: a layer for internal viz use that identifies a
    /// render pass.
    pub fn make_viz_internal_render_pass(render_pass_id: RenderPassId) -> Self {
        Self {
            impl_: Impl::RenderPass(render_pass_id.to_ne_bytes()),
            z_order: 0,
        }
    }

    /// `MakeForTesting`: a layer with the namespace `(1, 1)`.
    pub fn make_for_testing(layer_id: u32) -> Self {
        Self::new((1, 1), layer_id, 0)
    }

    /// `MakeForChildOfSharedQuadStateLayer`: derives the id of a child of a layer
    /// that has more than one quad.
    ///
    /// # Panics
    ///
    /// Panics if `non_zero_z_order` is 0, or if this id is already a child, as the
    /// C++ `CHECK`s do.
    pub fn make_for_child_of_shared_quad_state_layer(&self, non_zero_z_order: u32) -> Self {
        assert_ne!(0, non_zero_z_order);
        assert_eq!(0, self.z_order);
        let mut child_id = *self;
        child_id.z_order = non_zero_z_order;
        child_id
    }

    /// `shared_quad_state_layer_id`: the namespace, layer id and z order of a renderer
    /// layer. `None` for the other kinds of id.
    pub fn shared_quad_state_layer_id(&self) -> Option<SharedQuadStateLayerId> {
        match self.impl_ {
            Impl::Renderer(renderer_layer) => Some((
                renderer_layer.layer_namespace_id,
                renderer_layer.layer_id,
                renderer_layer.sqs_z_order,
            )),
            Impl::VizInternal(_) | Impl::RenderPass(_) => None,
        }
    }

    /// `ToString`: a text form of the id, for logging.
    pub fn to_string_form(&self) -> String {
        let mut out = match self.impl_ {
            Impl::VizInternal(id) => match id {
                VizInternalId::OsCompositorRoot => "OsCompositorRoot".to_string(),
                VizInternalId::DelegatedInkTrail => "DelegatedInkTrail".to_string(),
                VizInternalId::BackgroundColorLayer => "BackgroundColorLayer".to_string(),
                VizInternalId::DebugLayer => "DebugLayer".to_string(),
            },
            Impl::RenderPass(bytes) => {
                format!("RenderPass({})", u64::from_ne_bytes(bytes))
            }
            Impl::Renderer(renderer_layer) => format!(
                "{}:{}:{}.{}",
                renderer_layer.layer_namespace_id.0,
                renderer_layer.layer_namespace_id.1,
                renderer_layer.layer_id,
                renderer_layer.sqs_z_order
            ),
        };
        if self.z_order != 0 {
            out.push_str(&format!("({})", self.z_order));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_os_compositor_root() {
        let id = OverlayLayerId::default();
        assert_eq!(id.to_string_form(), "OsCompositorRoot");
        assert_eq!(id.shared_quad_state_layer_id(), None);
    }

    #[test]
    fn renderer_layer_to_string_and_identity() {
        let id = OverlayLayerId::new((3, 4), 5, 6);
        assert_eq!(id.to_string_form(), "3:4:5.6");
        assert_eq!(id.shared_quad_state_layer_id(), Some(((3, 4), 5, 6)));
    }

    #[test]
    fn child_of_shared_quad_state_layer_appends_z_order() {
        let parent = OverlayLayerId::new((1, 2), 3, 0);
        let child = parent.make_for_child_of_shared_quad_state_layer(7);
        assert_eq!(child.to_string_form(), "1:2:3.0(7)");
        // The shared quad state layer id ignores the child z order.
        assert_eq!(child.shared_quad_state_layer_id(), Some(((1, 2), 3, 0)));
        assert_ne!(child, parent);
    }

    #[test]
    #[should_panic]
    fn child_with_zero_z_order_panics() {
        let parent = OverlayLayerId::new((1, 2), 3, 0);
        let _ = parent.make_for_child_of_shared_quad_state_layer(0);
    }

    #[test]
    #[should_panic]
    fn child_of_child_panics() {
        let parent = OverlayLayerId::new((1, 2), 3, 0);
        let child = parent.make_for_child_of_shared_quad_state_layer(1);
        let _ = child.make_for_child_of_shared_quad_state_layer(2);
    }

    #[test]
    #[should_panic]
    fn zero_namespace_panics() {
        let _ = OverlayLayerId::new((0, 0), 1, 0);
    }

    #[test]
    fn viz_internal_names() {
        assert_eq!(
            OverlayLayerId::make_viz_internal(VizInternalId::DelegatedInkTrail).to_string_form(),
            "DelegatedInkTrail"
        );
        assert_eq!(
            OverlayLayerId::make_viz_internal(VizInternalId::BackgroundColorLayer).to_string_form(),
            "BackgroundColorLayer"
        );
        assert_eq!(
            OverlayLayerId::make_viz_internal(VizInternalId::DebugLayer).to_string_form(),
            "DebugLayer"
        );
        assert_eq!(
            OverlayLayerId::make_viz_internal(VizInternalId::OsCompositorRoot)
                .shared_quad_state_layer_id(),
            None
        );
    }

    #[test]
    fn render_pass_round_trips_the_value() {
        let id = OverlayLayerId::make_viz_internal_render_pass(0x0102_0304_0506_0708);
        assert_eq!(id.to_string_form(), "RenderPass(72623859790382856)");
        assert_eq!(id.shared_quad_state_layer_id(), None);
    }

    #[test]
    fn make_for_testing_uses_namespace_one_one() {
        let id = OverlayLayerId::make_for_testing(9);
        assert_eq!(id.shared_quad_state_layer_id(), Some(((1, 1), 9, 0)));
        assert_eq!(id.to_string_form(), "1:1:9.0");
    }

    #[test]
    fn ordering_follows_variant_order_then_z_order() {
        let root = OverlayLayerId::default();
        let renderer = OverlayLayerId::new((1, 1), 1, 0);
        assert!(root < renderer);
        let parent = OverlayLayerId::new((1, 1), 1, 0);
        let child = parent.make_for_child_of_shared_quad_state_layer(1);
        assert!(parent < child);
    }
}
