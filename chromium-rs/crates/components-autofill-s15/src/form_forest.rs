// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/foundations/form_forest.{h,cc}`.
//!
//! [`FormForest`] converts renderer forms into a browser form and vice versa.
//!
//! The C++ `FrameData::driver` pointer is not stored here. The port keeps a
//! flag, [`FrameData::has_driver`], and reaches the drivers through a
//! [`DriverSet`] that the caller passes in. The C++ `Resolve()` of a frame's
//! driver becomes a call to [`AutofillDriver::resolve`] on the driver that the
//! set returns for that frame.
//!
//! The C++ `UMA_HISTOGRAM_TIMER` metrics are not recorded: their values are
//! timings, which the port does not measure.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::metrics::Histograms;
use components_autofill_s3::unique_ids::{FormGlobalId, FrameToken, LocalFrameToken};
use components_autofill_s8::form_data::{FormData, FrameTokenWithPredecessor};
use components_autofill_s8::form_field_data::FormFieldData;
use components_autofill_s8::form_forest_util_inl::for_each_in_set_difference;

use components_autofill_s9::autofill_driver::{
    AutofillDriver, AutofillDriverRouterAndFormForestPassKey,
};

/// The drivers that a [`FormForest`] reaches through the frames of its forms.
///
/// The C++ stores a raw `AutofillDriver*` in every `FrameData`. The router owns
/// no drivers, so the caller provides them here, keyed by frame token.
pub trait DriverSet {
    /// The driver type.
    type Driver: AutofillDriver;

    /// The driver of `frame`, if one is registered.
    fn driver(&self, frame: LocalFrameToken) -> Option<&Self::Driver>;

    /// The driver of `frame` for changes, if one is registered.
    fn driver_mut(&mut self, frame: LocalFrameToken) -> Option<&mut Self::Driver>;
}

/// `FormForest::FrameData`: a frame node in the form tree. Its children are
/// the [`FormData`] objects of the frame.
#[derive(Clone, Debug)]
pub struct FrameData {
    /// Unique identifier of the frame. This is never null.
    pub frame_token: LocalFrameToken,
    /// List of forms directly contained in the frame, in the same order as the
    /// corresponding `UpdateTreeOfRendererForm(child_form)` calls.
    pub child_forms: Vec<FormData>,
    /// Unique identifier of the form in the parent frame that contains this
    /// frame. When a parent form can Resolve() a child's FrameToken, it sets
    /// itself as the parent of the child frame, even if no form in this frame
    /// has been seen yet.
    pub parent_form: Option<FormGlobalId>,
    /// Whether the frame has a driver. The C++ `driver` pointer may be null
    /// because an empty FrameData is created when a parent form can Resolve()
    /// a child's LocalFrameToken and no form from that child frame has been
    /// seen yet. The driver itself comes from the [`DriverSet`].
    pub has_driver: bool,
}

impl FrameData {
    /// `FrameData(LocalFrameToken frame_token)`.
    pub fn new(frame_token: LocalFrameToken) -> Self {
        Self {
            frame_token,
            child_forms: Vec::new(),
            parent_form: None,
            has_driver: false,
        }
    }
}

/// The target of [`FormForest::erase_references_to`]: a frame, or a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameOrForm {
    Frame(LocalFrameToken),
    Form(FormGlobalId),
}

/// The `FormForest::FrameAndForm` of `GetRoot`: the root frame and root form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameAndForm {
    frame: LocalFrameToken,
    form: FormGlobalId,
}

/// A node of the traversal in `UpdateTreeOfRendererForm`: a form whose fields
/// and child frames are to be visited.
#[derive(Clone, Copy, Debug)]
struct Node {
    /// The frame that hosts `form`.
    frame: LocalFrameToken,
    /// The form whose fields and child frames are to be visited.
    form: FormGlobalId,
    /// The next child frame to be traversed, in the range
    /// `[0, form.child_frames().len()]`.
    next_frame: usize,
}

/// `NumChildrenOfForm`: the number of child frames of a form, plus one.
fn num_children_of_form(form: &FormData) -> usize {
    form.child_frames().len() + 1
}

/// `NumChildrenOfFrame`: the sum of `NumChildrenOfForm` over the forms of a
/// frame.
fn num_children_of_frame(frame: &FrameData) -> usize {
    frame.child_forms.iter().map(num_children_of_form).sum()
}

/// `MoveFields`: moves the first `max_number_of_fields_to_be_moved` fields that
/// originated from the renderer form `source_form` from `source` to `target`.
/// Each source field is default-initialized after its move, so that a future
/// call skips it.
fn move_fields(
    max_number_of_fields_to_be_moved: usize,
    source_form: FormGlobalId,
    source: &mut [FormFieldData],
    target: &mut Vec<FormFieldData>,
) {
    let mut number_of_fields_moved: usize = 0;
    for f in source.iter_mut() {
        if f.renderer_form_id() == source_form {
            number_of_fields_moved += 1;
            if number_of_fields_moved > max_number_of_fields_to_be_moved {
                break;
            }
            target.push(std::mem::take(f));
        }
    }
}

/// `FormForest`: converts renderer forms into a browser form and vice versa.
///
/// A *frame-transcending* form is a form whose logical fields live in
/// different frames. The *renderer forms* are the FormData objects as received
/// from the renderers of these frames. The *browser form* of a frame-transcending
/// form is its root FormData, with all fields of its descendant FormDatas moved
/// into the root. See `AutofillDriverRouter` for the terminology.
///
/// The three key functions of FormForest are
/// [`FormForest::update_tree_of_renderer_form`],
/// [`FormForest::get_browser_form`] and
/// [`FormForest::get_renderer_forms_of_browser_fields`].
#[derive(Debug)]
pub struct FormForest {
    /// The FrameData nodes of the forest, by frame token. The C++ flat set is
    /// ordered by the frame token too.
    frame_datas: BTreeMap<LocalFrameToken, FrameData>,
    histograms: Histograms,
}

impl Default for FormForest {
    fn default() -> Self {
        Self::new(Histograms::default())
    }
}

impl FormForest {
    /// `FormForest()`. The histograms record the visit counts of the traversal.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            frame_datas: BTreeMap::new(),
            histograms,
        }
    }

    /// `frame_datas()`: the FrameData nodes of the forest, ordered by frame
    /// token.
    pub fn frame_datas(&self) -> &BTreeMap<LocalFrameToken, FrameData> {
        &self.frame_datas
    }

    /// `GetOrCreateFrameData(frame)`: the FrameData known for `frame`, or a new
    /// one.
    fn get_or_create_frame_data(&mut self, frame: LocalFrameToken) -> &mut FrameData {
        self.frame_datas
            .entry(frame)
            .or_insert_with(|| FrameData::new(frame))
    }

    /// `GetFrameData(frame)`: the FrameData known for `frame`, or `None`.
    fn get_frame_data_mut(&mut self, frame: LocalFrameToken) -> Option<&mut FrameData> {
        self.frame_datas.get_mut(&frame)
    }

    /// `GetFormData(form, frame_data)`: the FormData known for `form`, or
    /// `None`. The returned value holds all fields that were moved to the root
    /// form, so see [`Self::get_root`] for the browser form.
    fn get_form_data(&self, form: FormGlobalId) -> Option<&FormData> {
        self.frame_datas
            .get(&form.frame_token)?
            .child_forms
            .iter()
            .find(|f| f.renderer_id() == form.renderer_id)
    }

    /// `GetFormData(form)` for changes.
    fn get_form_data_mut(&mut self, form: FormGlobalId) -> Option<&mut FormData> {
        self.frame_datas
            .get_mut(&form.frame_token)?
            .child_forms
            .iter_mut()
            .find(|f| f.renderer_id() == form.renderer_id)
    }

    /// `GetRoot(form)`: the root frame and form of the tree that contains
    /// `form`. Returns `None` if `form` is not known.
    fn get_root(&self, form: FormGlobalId) -> Option<FrameAndForm> {
        let mut form = form;
        // Each step moves to the parent form of the frame. The forest is a tree,
        // so the loop ends. A cycle in the links would not terminate, as in C++.
        loop {
            let frame = self.frame_datas.get(&form.frame_token)?;
            match frame.parent_form {
                None => {
                    let found = frame
                        .child_forms
                        .iter()
                        .find(|f| f.renderer_id() == form.renderer_id)?;
                    return Some(FrameAndForm {
                        frame: frame.frame_token,
                        form: found.global_id(),
                    });
                }
                Some(parent) => form = parent,
            }
        }
    }

    /// `EraseReferencesTo`: removes all fields that originate from
    /// `frame_or_form`, and unsets the `parent_form` pointers to it. Adds every
    /// known renderer form from which a field is removed to
    /// `forms_with_removed_fields`, if given.
    fn erase_references_to(
        &mut self,
        frame_or_form: FrameOrForm,
        mut forms_with_removed_fields: Option<&mut BTreeSet<FormGlobalId>>,
    ) {
        let matches = |form: FormGlobalId| match frame_or_form {
            FrameOrForm::Frame(frame) => frame == form.frame_token,
            FrameOrForm::Form(target) => target == form,
        };
        for some_frame in self.frame_datas.values_mut() {
            for some_form in &mut some_frame.child_forms {
                let fields = some_form.mutable_fields();
                let before = fields.len();
                fields.retain(|some_field| !matches(some_field.renderer_form_id()));
                let num_removed = before - fields.len();
                if num_removed > 0 {
                    if let Some(forms) = forms_with_removed_fields.as_deref_mut() {
                        // CHECK(!some_frame->parent_form)
                        assert!(some_frame.parent_form.is_none());
                        forms.insert(some_form.global_id());
                    }
                }
            }
            if let Some(parent) = some_frame.parent_form {
                if matches(parent) {
                    some_frame.parent_form = None;
                }
            }
        }
    }

    /// `EraseForms(renderer_forms)`: deletes all forms and fields that
    /// originate from `renderer_forms`, and unsets the `parent_form` pointers of
    /// their child forms. Returns the forms that lost fields due to the removal,
    /// which are known renderer forms.
    pub fn erase_forms(&mut self, renderer_forms: &[FormGlobalId]) -> BTreeSet<FormGlobalId> {
        for renderer_form in renderer_forms {
            if let Some(frame) = self.get_frame_data_mut(renderer_form.frame_token) {
                frame
                    .child_forms
                    .retain(|some_form| some_form.global_id() != *renderer_form);
            }
        }
        let mut forms_with_removed_fields = BTreeSet::new();
        for renderer_form in renderer_forms {
            if self.frame_datas.contains_key(&renderer_form.frame_token) {
                self.erase_references_to(
                    FrameOrForm::Form(*renderer_form),
                    Some(&mut forms_with_removed_fields),
                );
            }
        }
        forms_with_removed_fields
    }

    /// `EraseFormsOfFrame(frame, keep_frame)`: deletes all forms and fields that
    /// originate from `frame`, and unsets the `parent_form` pointers of their
    /// child forms. If `keep_frame` is false, the frame itself is removed too.
    pub fn erase_forms_of_frame(&mut self, frame: LocalFrameToken, keep_frame: bool) {
        if !self.frame_datas.contains_key(&frame) {
            return;
        }
        if keep_frame {
            if let Some(frame_data) = self.get_frame_data_mut(frame) {
                frame_data.child_forms = Vec::new();
            }
        } else {
            self.frame_datas.remove(&frame);
        }
        self.erase_references_to(FrameOrForm::Frame(frame), None);
    }

    /// `GetBrowserForm(renderer_form)`: the browser form of a known
    /// `renderer_form`. Returns `None` if the form is not known, where the C++
    /// `CHECK`s.
    pub fn get_browser_form(&self, renderer_form: FormGlobalId) -> Option<&FormData> {
        if !renderer_form.frame_token.is_set() {
            return None;
        }
        let root = self.get_root(renderer_form)?;
        self.get_form_data(root.form)
    }

    /// `GetRendererFormsOfBrowserFields(browser_fields)`: the renderer forms
    /// that host the `browser_fields`, with the fields reinstated in them. The
    /// fields carry their (possibly autofilled) values.
    pub fn get_renderer_forms_of_browser_fields(
        &self,
        browser_fields: &[FormFieldData],
    ) -> Vec<FormData> {
        // Reinstates the `browser_fields` in copies of their renderer forms.
        let mut renderer_forms: Vec<FormData> = Vec::new();
        for browser_field in browser_fields {
            let form_id = browser_field.renderer_form_id();
            // Finds or creates the renderer form from which `browser_field`
            // originated. The form with `form_id` may have been removed from
            // the tree, for example, between a fill and a refill.
            let index = match renderer_forms
                .iter()
                .rposition(|f| f.global_id() == form_id)
            {
                Some(index) => index,
                None => {
                    // The form with |form_id| may have been removed.
                    let Some(original_form) = self.get_form_data(form_id) else {
                        continue;
                    };
                    let mut renderer_form = original_form.clone();
                    // In case `original_form` is a root form.
                    renderer_form.set_fields(Vec::new());
                    renderer_forms.push(renderer_form);
                    renderer_forms.len() - 1
                }
            };
            if let Some(renderer_form) = renderer_forms.get_mut(index) {
                renderer_form.mutable_fields().push(browser_field.clone());
            }
        }
        renderer_forms
    }

    /// `UpdateTreeOfRendererForm(renderer_form, driver)`: adds or updates
    /// `renderer_form` in the relevant tree. The driver of its host frame must
    /// be in `drivers`. Afterwards, `renderer_form.global_id()` is a known
    /// renderer form.
    ///
    /// # Panics
    ///
    /// Panics if the form has no host frame or its host frame has no driver in
    /// `drivers`, where the C++ `CHECK`s.
    pub fn update_tree_of_renderer_form<S: DriverSet + ?Sized>(
        &mut self,
        mut form: FormData,
        drivers: &mut S,
    ) {
        let host_frame = form.host_frame();
        assert!(host_frame.is_set(), "CHECK(form->host_frame())");
        assert!(
            drivers.driver(host_frame).is_some(),
            "CHECK: the driver of the host frame is known"
        );
        let form_id = form.global_id();
        let renderer_id = form.renderer_id();
        self.get_or_create_frame_data(host_frame).has_driver = true;

        // Moves |form| into its |frame|'s FrameData::child_forms, with a special
        // treatment of the fields: |form|'s fields are replaced with |old_form|'s
        // fields if |form| had previously been known as |old_form|.
        let form_fields = form.extract_fields();
        let old_index = self
            .get_or_create_frame_data(host_frame)
            .child_forms
            .iter()
            .position(|f| f.renderer_id() == renderer_id);
        let child_frames_changed;
        let index;
        if let Some(old_index) = old_index {
            let frame = self.get_or_create_frame_data(host_frame);
            let Some(old_form) = frame.child_forms.get_mut(old_index) else {
                return;
            };
            form.set_fields(old_form.extract_fields());
            let old_child_frames: Vec<FrameTokenWithPredecessor> = old_form.child_frames().to_vec();
            child_frames_changed = old_child_frames.as_slice() != form.child_frames();
            // Unsets the FrameData::parent_form pointer for newly removed children.
            let mut removed: Vec<FrameToken> = Vec::new();
            for_each_in_set_difference(
                &old_child_frames,
                form.child_frames(),
                |child: &FrameTokenWithPredecessor| &child.token,
                |removed_child_token: &FrameToken| removed.push(*removed_child_token),
            );
            for removed_child_token in removed {
                let local_child = drivers
                    .driver(host_frame)
                    .and_then(|driver| driver.resolve(removed_child_token));
                if let Some(local_child) = local_child {
                    if let Some(child_frame) = self.get_frame_data_mut(local_child) {
                        child_frame.parent_form = None;
                    }
                }
            }
            let frame = self.get_or_create_frame_data(host_frame);
            if let Some(slot) = frame.child_forms.get_mut(old_index) {
                *slot = form;
            }
            index = old_index;
        } else {
            debug_assert!(!self
                .get_or_create_frame_data(host_frame)
                .child_forms
                .iter()
                .any(|f| f.renderer_id() == renderer_id));
            form.set_fields(Vec::new());
            child_frames_changed = false;
            let frame = self.get_or_create_frame_data(host_frame);
            frame.child_forms.push(form);
            index = frame.child_forms.len() - 1;
        }
        let Some(form_entry) = self
            .get_or_create_frame_data(host_frame)
            .child_forms
            .get(index)
        else {
            return;
        };
        let form_has_child_frames = !form_entry.child_frames().is_empty();

        // Traverses |form|'s tree starting at its root to set
        // FrameData::parent_form and update the root form's fields, while
        // keeping them in DOM order. See the C++ comments of this function for
        // the details; the steps are the same.
        let frame_has_parent_form = self
            .frame_datas
            .get(&host_frame)
            .is_some_and(|frame| frame.parent_form.is_some());
        if !frame_has_parent_form && !form_has_child_frames && !child_frames_changed {
            if let Some(form_entry) = self.get_form_data_mut(form_id) {
                form_entry.set_fields(form_fields);
            }
        } else {
            self.propagate_fields(drivers, form_id, form_fields);
        }

        // Triggers form re-extraction in the parent frame if `frame->parent_form`
        // is unset. See the C++ comments for the reasons.
        let frame_has_parent_form = self
            .frame_datas
            .get(&host_frame)
            .is_some_and(|frame| frame.parent_form.is_some());
        if !frame_has_parent_form {
            let pass_key = AutofillDriverRouterAndFormForestPassKey;
            if let Some(driver) = drivers.driver_mut(host_frame) {
                if let Some(parent_driver) = driver.get_parent() {
                    parent_driver.trigger_form_extraction_in_driver_frame(&pass_key, false);
                }
            }
        }
    }

    /// The traversal of `UpdateTreeOfRendererForm` that sets the
    /// `parent_form` pointers of the descendant frames and moves the fields of
    /// the tree to its root form, in DOM order. `form_id` is the form that was
    /// updated, and `form_fields` are its new renderer fields.
    fn propagate_fields<S: DriverSet + ?Sized>(
        &mut self,
        drivers: &S,
        form_id: FormGlobalId,
        mut form_fields: Vec<FormFieldData>,
    ) {
        // The root of the tree that contains |form|.
        let Some(root) = self.get_root(form_id) else {
            return;
        };

        // The |frontier| contains the Nodes to be expanded in LIFO order.
        let mut frontier: Vec<Node> = vec![Node {
            frame: root.frame,
            form: root.form,
            next_frame: 0,
        }];
        // The forms from the root down to the current node that hold fields.
        let mut roots_on_path: Vec<FormGlobalId> = Vec::new();
        // New fields of the root form. To be populated in the tree traversal.
        let mut root_fields: Vec<FormFieldData> = Vec::new();

        // We bound the number of visited nodes. We want to visit the field ranges
        // of `root.form` plus up to 64 nodes from its descendant frames.
        let mut num_did_visit: usize = 0;
        let mut num_will_visit: usize = self
            .get_form_data(root.form)
            .map_or(0, num_children_of_form);
        let max_visits = num_will_visit + 64;

        while let Some(n) = frontier.pop() {
            num_did_visit += 1;
            assert!(
                num_did_visit <= num_will_visit,
                "CHECK_LE(num_did_visit, num_will_visit)"
            );
            assert!(
                num_will_visit <= max_visits,
                "CHECK_LE(num_will_visit, kMaxVisits)"
            );

            // Pushes the current form on |roots_on_path| only if this is the first
            // time we encounter the form in the traversal (Node::next_frame == 0).
            let has_fields = self
                .get_form_data(n.form)
                .is_some_and(|f| !f.fields().is_empty());
            if n.next_frame == 0 && (n.form == root.form || has_fields) {
                roots_on_path.push(n.form);
            }
            // The root is pushed on the first visit and popped after its last one.
            let Some(top) = roots_on_path.last().copied() else {
                unreachable!("CHECK(!roots_on_path.empty())");
            };

            let child_frames: Vec<FrameTokenWithPredecessor> = self
                .get_form_data(n.form)
                .map(|f| f.child_frames().to_vec())
                .unwrap_or_default();

            // Moves the next fields from `n.form` to |root_fields|, from the source
            // of the fields: |form_fields| for the updated form, or the fields of
            // the top root form otherwise.
            let from_form_fields = n.form == form_id;
            if n.next_frame < child_frames.len() {
                // [begin, end) is the range of fields from `n.form` before
                // `n.next_frame`.
                // A predecessor below -1 gives an empty range, so renderer data
                // cannot stop the process.
                let to_count = |predecessor: i32| {
                    usize::try_from(predecessor.saturating_add(1).max(0)).unwrap_or(0)
                };
                let begin = match n.next_frame {
                    0 => 0,
                    next => child_frames
                        .get(next - 1)
                        .map_or(0, |c| to_count(c.predecessor)),
                };
                let end = child_frames
                    .get(n.next_frame)
                    .map_or(0, |c| to_count(c.predecessor));
                assert!(begin <= end, "CHECK_LE(begin, end)");
                let max_moved = end - begin;
                if from_form_fields {
                    move_fields(max_moved, n.form, &mut form_fields, &mut root_fields);
                } else if let Some(source) = self.get_form_data_mut(top) {
                    move_fields(max_moved, n.form, source.mutable_fields(), &mut root_fields);
                }

                // Pushes the right-sibling field range of |n| onto the stack.
                frontier.push(Node {
                    frame: n.frame,
                    form: n.form,
                    next_frame: n.next_frame + 1,
                });

                // Pushes the child field ranges of |n| onto the stack, in DOM order.
                // Even if a |child_frame| isn't known yet, we create its FrameData
                // and set its parent_form, to avoid form re-extraction in
                // `n.frame`. If visiting |child_frame|'s field ranges would push us
                // over the kMaxVisits limit, the child is disconnected from `n.form`.
                let child_token = child_frames.get(n.next_frame).map(|c| c.token);
                let local_child = child_token.and_then(|token| {
                    drivers
                        .driver(n.frame)
                        .and_then(|driver| driver.resolve(token))
                });
                if let Some(local_child) = local_child {
                    let child_frame = self.get_or_create_frame_data(local_child);
                    let child_num = num_children_of_frame(child_frame);
                    num_will_visit += child_num;
                    if num_will_visit > max_visits {
                        num_will_visit -= child_num;
                        child_frame.parent_form = None;
                    } else {
                        child_frame.parent_form = Some(n.form);
                        let child_forms: Vec<FormGlobalId> = child_frame
                            .child_forms
                            .iter()
                            .rev()
                            .map(FormData::global_id)
                            .collect();
                        for child_form in child_forms {
                            frontier.push(Node {
                                frame: local_child,
                                form: child_form,
                                next_frame: 0,
                            });
                        }
                    }
                }
            } else {
                // All paths through |n| have been fully traversed.
                if from_form_fields {
                    move_fields(usize::MAX, n.form, &mut form_fields, &mut root_fields);
                } else if let Some(source) = self.get_form_data_mut(top) {
                    move_fields(
                        usize::MAX,
                        n.form,
                        source.mutable_fields(),
                        &mut root_fields,
                    );
                }
                if roots_on_path.last() == Some(&n.form) {
                    if let Some(top_form) = self.get_form_data_mut(n.form) {
                        top_form.set_fields(Vec::new());
                    }
                    roots_on_path.pop();
                }
            }
        }

        assert!(
            num_did_visit == num_will_visit,
            "CHECK_EQ(num_did_visit, num_will_visit)"
        );
        if let Some(root_form) = self.get_form_data_mut(root.form) {
            root_form.set_fields(root_fields);
        }
        self.histograms.record(
            "Autofill.FormForest.UpdateTreeOfRendererForm.Visits",
            i64::try_from(num_did_visit).unwrap_or(i64::MAX),
        );
    }
}

#[cfg(test)]
#[path = "form_forest_tests.rs"]
mod tests;
