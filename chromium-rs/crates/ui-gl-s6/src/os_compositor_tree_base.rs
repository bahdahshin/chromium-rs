// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/os_compositor_tree_base.h`: a generic tree of overlay layers that
//! updates an OS compositor tree incrementally.
//!
//! The C++ template takes the parameters of its overlays (`OverlayParams`),
//! its layer type (`Layer`) and its error type (`Error`). Its three virtual
//! methods, `UpdateLayer`, `DestroyLayer` and `CommitTree`, are the trait
//! [`OsCompositorTreeBackend`], which is the derived class of the C++ code.
//! The tree owns its backend, so that a call of `UpdateTree` can pass the
//! layers of the tree to the backend while the backend is called.
//!
//! The C++ concepts `HasParentLayerId` and `OsCompositorVisualsWrapper` are the
//! traits [`HasParentLayerId`] and [`OsCompositorVisualsWrapper`].
//!
//! The C++ keeps its layers in a `base::flat_map` and its siblings in another.
//! Both are [`BTreeMap`]s here, so that they are visited in the same order, by
//! the key.
//!
//! The expensive validation of `UpdateTree` (`EXPENSIVE_DCHECKS_ARE_ON()`) is
//! not ported. Neither is the `z_order` member that only that validation reads.
//! The `DVLOG` and `TRACE_EVENT` calls are not ported either.

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use chromium_base::metrics::Histograms;
use ui_gfx_s6::overlay_layer_id::OverlayLayerId;

/// The name of the UMA histogram of the number of layers that `UpdateTree`
/// modified in one frame.
pub const NUM_LAYERS_MODIFIED_HISTOGRAM: &str = "GPU.OsCompositor.NumLayersModified";

/// The overlay layer parameters outputted by Viz (`HasParentLayerId`).
pub trait HasParentLayerId {
    /// Required to be unique in a frame and stable across frames. If it is not
    /// stable across frames, the incrementality of updates will suffer.
    fn layer_id(&self) -> OverlayLayerId;

    /// Required to refer to a valid overlay layer in the frame, or the default
    /// layer id (which represents the implicit root node).
    fn parent_layer_id(&self) -> OverlayLayerId;
}

/// An object that owns the OS compositor visual(s) and can incrementally
/// update itself when called from `UpdateLayer` (`OsCompositorVisualsWrapper`).
pub trait OsCompositorVisualsWrapper: Default {
    /// Unsafely updates the internal bookkeeping of `self` so that it thinks
    /// it is above the OS compositor node `below_layer`. `None` stands for a
    /// null pointer.
    fn unsafe_set_below_layer(&mut self, below_layer: Option<&Self>);
}

/// The platform-specific part of an [`OsCompositorTreeBase`]: the three
/// virtual methods of the C++ class.
pub trait OsCompositorTreeBackend<OverlayParams, Layer, Error> {
    /// Resolves the parameters into platform-specific types and updates
    /// `layer` incrementally.
    ///
    /// - If `parent_layer` is present, `layer` should be placed as a child of
    ///   `parent_layer`. If `parent_layer` is not present, then `layer`'s parent
    ///   should be the implicit root node.
    /// - If `below_layer` is present, `layer` should be placed immediately in
    ///   front of it (in terms of z-order). If `below_layer` is not present,
    ///   then `layer` should be placed behind all of `parent_layer`'s children.
    ///
    /// Returns true if `layer` needed modification.
    fn update_layer(
        &mut self,
        overlay: &OverlayParams,
        parent_layer: Option<&Layer>,
        below_layer: Option<&Layer>,
        layer: &mut Layer,
    ) -> bool;

    /// Detaches `layer` from its parent and cleans up any associated resources.
    fn destroy_layer(&mut self, layer: Box<Layer>);

    /// Finalizes and commits a frame, showing its contents on the screen.
    fn commit_tree(&mut self) -> Result<(), Error>;
}

/// How `UpdateTree` walks the overlays (`OsCompositorTreeBase::UpdateMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateMode {
    /// Clear the tree at the start of the update and always rebuild it from
    /// scratch. This can potentially catch bugs in the incremental update
    /// optimizations.
    FromScratch,

    /// Incrementally update the tree.
    IncrementalNoPatchSiblingsOptimization,

    /// Incrementally update the tree with the "patch siblings" optimization.
    /// This optimization tracks sibling information, which allows us to be
    /// aware of implicit tree updates, e.g. if a overlay is placed directly
    /// above the overlay below us, then newly moved overlay implicitly becomes
    /// the one directly below us. In this case, we don't need to update the
    /// tree again.
    Incremental,
}

/// Used to speed up the lookup of sibling relationships
/// (`OsCompositorTreeBase::Siblings`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Siblings {
    /// The layer that this node is a child of.
    parent: OverlayLayerId,
    /// The layer that this node is immediately in front of. If `None`, this
    /// layer is below all of its siblings.
    below: Option<OverlayLayerId>,
    /// The layer that this node is immediately behind. If `None`, this layer is
    /// on top of all of its siblings.
    above: Option<OverlayLayerId>,
}

/// A generic tree structure that represents a hierarchy of overlay layers. It
/// takes in a topologically sorted list of overlay layers and incrementally
/// updates an OS compositor tree through the [`OsCompositorTreeBackend`].
///
/// `Error` is the platform-specific error type returned when committing fails.
pub struct OsCompositorTreeBase<OverlayParams, Layer, Error, Backend> {
    update_mode: UpdateMode,
    backend: Backend,
    histograms: Histograms,

    // The set of overlays currently in the compositor tree.
    layers: BTreeMap<OverlayLayerId, Box<Layer>>,

    // Bookkeeping to help speed up lookup of a layer's position in the tree.
    // Only used when `using_patch_siblings_optimization()`.
    siblings: BTreeMap<OverlayLayerId, Siblings>,

    // Count of layers directly modified in the last frame. This does not count
    // layers whose children were removed, but it does count children who are
    // removed from parents.
    num_layers_modified_last_frame: i32,

    _overlay_params: PhantomData<(OverlayParams, Error)>,
}

impl<OverlayParams, Layer, Error, Backend>
    OsCompositorTreeBase<OverlayParams, Layer, Error, Backend>
where
    OverlayParams: HasParentLayerId,
    Layer: OsCompositorVisualsWrapper,
    Backend: OsCompositorTreeBackend<OverlayParams, Layer, Error>,
{
    /// The default constructor: uses [`UpdateMode::Incremental`].
    pub fn new(backend: Backend) -> Self {
        Self::with_update_mode(UpdateMode::Incremental, backend)
    }

    /// `explicit OsCompositorTreeBase(UpdateMode)`.
    pub fn with_update_mode(update_mode: UpdateMode, backend: Backend) -> Self {
        Self {
            update_mode,
            backend,
            histograms: Histograms::default(),
            layers: BTreeMap::new(),
            siblings: BTreeMap::new(),
            num_layers_modified_last_frame: 0,
            _overlay_params: PhantomData,
        }
    }

    /// Sets the histograms that `UpdateTree` records into. Clones of a
    /// [`Histograms`] share their samples, so the caller can read them.
    pub fn with_histograms(mut self, histograms: Histograms) -> Self {
        self.histograms = histograms;
        self
    }

    /// The backend of the tree.
    pub fn backend(&self) -> &Backend {
        &self.backend
    }

    /// The backend of the tree, for changes between two frames.
    pub fn backend_mut(&mut self) -> &mut Backend {
        &mut self.backend
    }

    /// Given overlays, builds or updates this overlay tree. `overlays` must be
    /// topologically sorted by hierarchy based on the `parent_layer_id`
    /// pointers and siblings must be sorted back-to-front in z-order.
    ///
    /// # Panics
    ///
    /// Panics if an overlay has the default layer id, which is reserved for the
    /// implicit root node.
    pub fn update_tree(&mut self, overlays: &[OverlayParams]) -> Result<(), Error> {
        let mut num_layers_modified: i32 = 0;

        if self.update_mode == UpdateMode::FromScratch {
            for (_layer_id, layer) in std::mem::take(&mut self.layers) {
                self.backend.destroy_layer(layer);
            }
        } else {
            // Cleanup overlays that are unused in this frame.
            let seen_in_frame: BTreeSet<OverlayLayerId> =
                overlays.iter().map(|overlay| overlay.layer_id()).collect();
            let unused: Vec<OverlayLayerId> = self
                .layers
                .keys()
                .filter(|layer_id| !seen_in_frame.contains(layer_id))
                .copied()
                .collect();
            for overlay_id in unused {
                if self.using_patch_siblings_optimization() {
                    // Remove this overlay from the siblings list, patching its
                    // neighbors together to avoid a potential update when
                    // updating them.
                    self.remove_sibling(overlay_id);
                }

                // Removing a tree counts as modifying its parent.
                num_layers_modified += 1;

                if let Some(layer) = self.layers.remove(&overlay_id) {
                    self.backend.destroy_layer(layer);
                }
            }
        }

        for (i, overlay) in overlays.iter().enumerate() {
            let overlay_id = overlay.layer_id();

            // All overlay layers must have a non-default ID. If we hit this, it
            // indicates a bug in Viz, e.g. during overlay processing.
            assert_ne!(
                overlay_id,
                OverlayLayerId::default(),
                "Overlay must have non-default layer ID."
            );

            // The layer is taken out of the map while it is updated, so that
            // its parent and its below layer can be borrowed from the map.
            let mut layer = self.layers.remove(&overlay_id).unwrap_or_default();

            // Walk the overlays backwards to find the overlay that's "below"
            // this. We need to walk everything since overlay with the same
            // parent aren't necessarily contiguous.
            let below_id = overlays
                .iter()
                .take(i)
                .rev()
                .find(|other| other.parent_layer_id() == overlay.parent_layer_id())
                .map(|other| other.layer_id());

            let parent_id = overlay.parent_layer_id();
            let parent_layer = if parent_id != OverlayLayerId::default() {
                self.layers.get(&parent_id).map(|parent| &**parent)
            } else {
                None
            };
            let below_layer = below_id
                .and_then(|below| self.layers.get(&below))
                .map(|below| &**below);

            let did_change =
                self.backend
                    .update_layer(overlay, parent_layer, below_layer, &mut layer);
            self.layers.insert(overlay_id, layer);

            if did_change {
                num_layers_modified += 1;

                if self.using_patch_siblings_optimization() {
                    self.move_sibling(overlay_id, parent_id, below_id);
                }
            }
        }

        self.num_layers_modified_last_frame = num_layers_modified;

        self.histograms.record(
            NUM_LAYERS_MODIFIED_HISTOGRAM,
            i64::from(num_layers_modified),
        );

        if num_layers_modified > 0 {
            return self.backend.commit_tree();
        }

        Ok(())
    }

    /// `num_layers_modified_last_frame_for_testing()`.
    pub fn num_layers_modified_last_frame_for_testing(&self) -> i32 {
        self.num_layers_modified_last_frame
    }

    /// `GetLayerForTesting()`. The C++ code calls `at()`, which fails for an
    /// unknown id. Here that is `None`.
    pub fn get_layer_for_testing(&self, layer_id: OverlayLayerId) -> Option<&Layer> {
        self.layers.get(&layer_id).map(|layer| &**layer)
    }

    /// `num_layers_for_testing()`.
    pub fn num_layers_for_testing(&self) -> usize {
        self.layers.len()
    }

    fn using_patch_siblings_optimization(&self) -> bool {
        self.update_mode == UpdateMode::Incremental
    }

    /// Returns the `Layer` for `overlay_id`, or `None` if there is no overlay
    /// with that ID.
    fn get_layer(&self, overlay_id: Option<OverlayLayerId>) -> Option<&Layer> {
        overlay_id
            .and_then(|id| self.layers.get(&id))
            .map(|layer| &**layer)
    }

    /// Calls `unsafe_set_below_layer` of the layer `layer_id` with the layer
    /// `below_id`. Does nothing if there is no layer `layer_id`.
    fn set_below_layer(&mut self, layer_id: OverlayLayerId, below_id: Option<OverlayLayerId>) {
        let Some(mut layer) = self.layers.remove(&layer_id) else {
            return;
        };
        layer.unsafe_set_below_layer(self.get_layer(below_id));
        self.layers.insert(layer_id, layer);
    }

    /// Updates `siblings_` such that `overlay_id` is being tracked as above
    /// `below_id`.
    fn patch_siblings_together(
        &mut self,
        overlay_id: Option<OverlayLayerId>,
        below_id: Option<OverlayLayerId>,
    ) {
        if let (Some(overlay_id), Some(below_id)) = (overlay_id, below_id) {
            // Ensure we're not setting a sibling as below itself.
            assert_ne!(below_id, overlay_id);
        }

        if let Some(overlay_id) = overlay_id {
            self.siblings.entry(overlay_id).or_default().below = below_id;
        }

        if let Some(below_id) = below_id {
            self.siblings.entry(below_id).or_default().above = overlay_id;
        }
    }

    /// Updates `siblings_` to remove an overlay from its siblings, patching its
    /// immediate neighbors together.
    fn remove_sibling(&mut self, overlay_id: OverlayLayerId) {
        // Not in frame, nothing to patch.
        let Some(siblings) = self.siblings.get(&overlay_id).copied() else {
            return;
        };

        if let Some(above_id) = siblings.above {
            self.set_below_layer(above_id, siblings.below);
        }
        self.patch_siblings_together(siblings.above, siblings.below);

        self.siblings.remove(&overlay_id);
    }

    /// Updates `siblings_` so that the layer with `overlay_id` has the parent
    /// `new_parent_id` and is above `new_below_id`.
    fn move_sibling(
        &mut self,
        overlay_id: OverlayLayerId,
        new_parent_id: OverlayLayerId,
        new_below_id: Option<OverlayLayerId>,
    ) {
        if let Some(prev_siblings) = self.siblings.get(&overlay_id) {
            if prev_siblings.parent == new_parent_id && prev_siblings.below == new_below_id {
                // Parent and below stayed the same.
                return;
            }
        }

        // Remove ourselves from the source of our move, patching our above and
        // below siblings together.
        self.remove_sibling(overlay_id);

        // Update our "above" relationship: find the layer that was previously
        // above what we're above now, and update our relationship to it.
        //
        // The parent needs to match, since multiple overlays can have their
        // "below" point to nullopt, meaning they are below all their siblings.
        let new_above_id = self
            .siblings
            .iter()
            .find(|(_, siblings)| {
                siblings.parent == new_parent_id && siblings.below == new_below_id
            })
            .map(|(layer_id, _)| *layer_id);
        if let Some(new_above_id) = new_above_id {
            assert!(
                self.layers.contains_key(&new_above_id),
                "CHECK(above_layer) failed"
            );
            self.set_below_layer(new_above_id, Some(overlay_id));
            self.patch_siblings_together(Some(new_above_id), Some(overlay_id));
        }
        // Otherwise we are already at the bottom of the layer, and no update of
        // our "above" relationship is needed.

        // Update our "below" relationship. Our below layer should already be
        // set.
        self.patch_siblings_together(Some(overlay_id), new_below_id);

        // Note our "parent" relationship even though the overlay IDs should be
        // unique because the nullopt value can be used by multiple layers for
        // their "below" and "above".
        self.siblings.entry(overlay_id).or_default().parent = new_parent_id;
    }

    /// The text of an optional layer id, for logs and messages. `None` is
    /// written as `(null)`.
    pub fn print_overlay_id(overlay_id: Option<OverlayLayerId>) -> String {
        match overlay_id {
            Some(overlay_id) => overlay_id.to_string_form(),
            None => "(null)".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests;
