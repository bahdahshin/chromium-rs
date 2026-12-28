// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `form_forest.rs`, after `form_forest_unittest.cc`.
//!
//! The C++ tests are parameterized (`TEST_P`, `INSTANTIATE_TEST_SUITE_P`).
//! Each parameter set is a loop over the same values inside one `#[test]`.
//! Every iteration builds a new fixture, as the C++ `TearDown()` does.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use chromium_base::metrics::Histograms;
use components_autofill_s3::unique_ids::{FormGlobalId, FrameToken, LocalFrameToken};
use components_autofill_s8::form_data::{FormData, FrameTokenWithPredecessor};
use components_autofill_s8::form_field_data::FormFieldData;
use components_autofill_s8::form_forest_util_inl::for_each_in_set_difference;
use url_parse_s1::gurl;

use super::{FormForest, FrameData};
use crate::test_support::{
    create_test_credit_card_form_data, fake_form_signature, make_field_renderer_id,
    make_local_frame_token, origin, u16s, AutofillPermissionPolicy, FakeDrivers,
};

const MAIN_URL: &str = "https://main.frame.com/";
const IFRAME_URL: &str = "https://iframe.frame.com/";

/// A form of the test tree. The name is empty for forms that are not looked up.
#[derive(Clone)]
struct FormInfo {
    name: &'static str,
    frames: Vec<FrameInfo>,
}

/// A frame of the test tree, with the forms it contains.
#[derive(Clone)]
struct FrameInfo {
    url: Option<&'static str>,
    forms: Vec<FormInfo>,
    policy: AutofillPermissionPolicy,
    /// The index of the last field of the parent form that precedes this frame.
    /// `i32::MAX` means that the frame follows all fields.
    field_predecessor: i32,
}

fn form(name: &'static str) -> FormInfo {
    FormInfo {
        name,
        frames: Vec::new(),
    }
}

fn form_with_frames(name: &'static str, frames: Vec<FrameInfo>) -> FormInfo {
    FormInfo { name, frames }
}

fn frame(forms: Vec<FormInfo>) -> FrameInfo {
    FrameInfo {
        url: None,
        forms,
        policy: AutofillPermissionPolicy::Default,
        field_predecessor: i32::MAX,
    }
}

impl FrameInfo {
    fn url(mut self, url: &'static str) -> Self {
        self.url = Some(url);
        self
    }

    fn predecessor(mut self, field_predecessor: i32) -> Self {
        self.field_predecessor = field_predecessor;
        self
    }
}

/// A span of fields of a mocked form. `count == usize::MAX` means "to the end".
#[derive(Clone, Copy)]
struct Span {
    form: &'static str,
    begin: usize,
    count: usize,
}

fn all_of(form: &'static str) -> Span {
    Span {
        form,
        begin: 0,
        count: usize::MAX,
    }
}

fn span(form: &'static str, begin: usize, count: usize) -> Span {
    Span { form, begin, count }
}

fn from_index(form: &'static str, begin: usize) -> Span {
    Span {
        form,
        begin,
        count: usize::MAX,
    }
}

/// The C++ `Profile`: a number whose bits select the values of each field group.
#[derive(Clone, Copy)]
struct Profile(usize);

/// `WithValues(form, profile)`: fills the fields `6 * i + 0..6` of `form`
/// according to the bits of `profile + i`.
fn with_values(mut form: FormData, profile: Profile) -> FormData {
    let num_groups = form.fields().len() / 6;
    assert!(
        num_groups > 0,
        "WithValues() needs at least one group of six fields"
    );
    let fields = form.mutable_fields();
    for i in 0..num_groups {
        let bits = profile.0 + i;
        let bit = |b: u32| (bits >> b) & 1 == 1;
        let values: [&str; 6] = [
            if bit(0) { "Jane" } else { "John" },
            if bit(1) { "Doe" } else { "Average" },
            if bit(2) {
                "4444333322221111"
            } else {
                "4444444444444444"
            },
            if bit(3) { "01" } else { "12" },
            if bit(4) { "2083" } else { "2087" },
            if bit(5) { "123" } else { "456" },
        ];
        for (j, value) in values.iter().enumerate() {
            fields[6 * i + j].set_value(u16s(value));
        }
    }
    form
}

/// All permutations of `items`. The order differs from the C++ `Permutations()`,
/// which the parameterized tests do not depend on.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut result = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let picked = rest.remove(i);
        for mut tail in permutations(&rest) {
            tail.insert(0, picked.clone());
            result.push(tail);
        }
    }
    result
}

/// `FlattenedPermutations()`: the permutations of the groups, each concatenated.
fn flattened_permutations(groups: &[Vec<&'static str>]) -> Vec<Vec<&'static str>> {
    permutations(groups)
        .into_iter()
        .map(|order| order.into_iter().flatten().collect())
        .collect()
}

/// The first difference between two fields, for the messages of the tests.
fn field_diff(actual: &FormFieldData, expected: &FormFieldData) -> Option<String> {
    if actual.global_id() != expected.global_id() {
        return Some(format!(
            "global_id {:?} != {:?}",
            actual.global_id(),
            expected.global_id()
        ));
    }
    if actual.name() != expected.name() {
        return Some("name".to_string());
    }
    if actual.host_form_id() != expected.host_form_id() {
        return Some("host_form_id".to_string());
    }
    if actual.origin() != expected.origin() {
        return Some("origin".to_string());
    }
    if actual.form_control_type() != expected.form_control_type() {
        return Some("form_control_type".to_string());
    }
    if actual.value() != expected.value() {
        return Some("value".to_string());
    }
    if actual.label() != expected.label() {
        return Some("label".to_string());
    }
    if actual.host_form_signature() != expected.host_form_signature() {
        return Some("host_form_signature".to_string());
    }
    if actual.host_form_structural_signature() != expected.host_form_structural_signature() {
        return Some("host_form_structural_signature".to_string());
    }
    None
}

/// The first difference between two forms, for the messages of the tests.
fn form_diff(actual: &FormData, expected: &FormData) -> Option<String> {
    if actual.global_id() != expected.global_id() {
        return Some(format!(
            "global_id {:?} != {:?}",
            actual.global_id(),
            expected.global_id()
        ));
    }
    if actual.name() != expected.name() {
        return Some("name".to_string());
    }
    if actual.main_frame_origin() != expected.main_frame_origin() {
        return Some("main_frame_origin".to_string());
    }
    if actual.action() != expected.action() {
        return Some("action".to_string());
    }
    if actual.full_url() != expected.full_url() {
        return Some("full_url".to_string());
    }
    if actual.url() != expected.url() {
        return Some("url".to_string());
    }
    if actual.fields().len() != expected.fields().len() {
        return Some(format!(
            "number of fields {} != {}",
            actual.fields().len(),
            expected.fields().len()
        ));
    }
    for (a, e) in actual.fields().iter().zip(expected.fields()) {
        if let Some(diff) = field_diff(a, e) {
            return Some(format!("field: {diff}"));
        }
    }
    None
}

/// The first difference between two frame nodes, for the messages of the tests.
fn frame_data_diff(actual: &FrameData, expected: &FrameData) -> Option<String> {
    if actual.frame_token != expected.frame_token {
        return Some("frame_token".to_string());
    }
    if actual.parent_form != expected.parent_form {
        return Some("parent_form".to_string());
    }
    if actual.has_driver != expected.has_driver {
        return Some("driver".to_string());
    }
    if actual.child_forms.len() != expected.child_forms.len() {
        return Some("number of child forms".to_string());
    }
    for (a, e) in actual.child_forms.iter().zip(&expected.child_forms) {
        if let Some(diff) = form_diff(a, e) {
            return Some(format!("child form: {diff}"));
        }
    }
    None
}

/// `Equals(FormForest)`: the same frame nodes, in the same order.
fn forest_diff(actual: &FormForest, expected: &FormForest) -> Option<String> {
    let a = actual.frame_datas();
    let e = expected.frame_datas();
    if a.len() != e.len() {
        return Some(format!("number of frames {} != {}", a.len(), e.len()));
    }
    for (a, e) in a.values().zip(e.values()) {
        if let Some(diff) = frame_data_diff(a, e) {
            return Some(format!("frame {:?}: {diff}", e.frame_token));
        }
    }
    None
}

#[track_caller]
fn assert_forest_eq(actual: &FormForest, expected: &FormForest) {
    if let Some(diff) = forest_diff(actual, expected) {
        panic!("forests differ: {diff}");
    }
}

#[track_caller]
fn assert_form_eq(actual: &FormData, expected: &FormData) {
    if let Some(diff) = form_diff(actual, expected) {
        panic!("forms differ: {diff}");
    }
}

/// `UnorderedArrayEquals()`: the same forms in any order.
#[track_caller]
fn assert_unordered_forms_eq(actual: &[FormData], expected: &[FormData]) {
    assert_eq!(actual.len(), expected.len(), "number of forms");
    let mut used = vec![false; actual.len()];
    for e in expected {
        let found = actual
            .iter()
            .enumerate()
            .position(|(i, a)| !used[i] && form_diff(a, e).is_none());
        match found {
            Some(i) => used[i] = true,
            None => panic!(
                "no actual form equals the expected form {:?}",
                e.global_id()
            ),
        }
    }
}

/// The fixture of the tests with a mocked frame and form tree. It owns the
/// drivers, the mocked forest, and the flattened forest that the tests expect.
struct Fixture {
    drivers: FakeDrivers,
    mocked: FormForest,
    flattened: FormForest,
    /// The forms with a name, by name.
    forms: BTreeMap<&'static str, FormGlobalId>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            drivers: FakeDrivers::new(),
            mocked: FormForest::new(Histograms::default()),
            flattened: FormForest::new(Histograms::default()),
            forms: BTreeMap::new(),
        }
    }

    /// `MockFormForest(frame_info, parent_driver, parent_form)`: creates the
    /// drivers and the forms of `frame_info` and of its descendants.
    fn mock_form_forest(
        &mut self,
        frame_info: &FrameInfo,
        parent: Option<(LocalFrameToken, FormGlobalId)>,
    ) -> LocalFrameToken {
        let url = frame_info.url.unwrap_or(if parent.is_none() {
            MAIN_URL
        } else {
            IFRAME_URL
        });
        let frame = self.drivers.create_child_frame(
            origin(url),
            parent.map(|(frame, _)| frame),
            frame_info.policy,
        );

        let mut forms = Vec::new();
        for form_info in &frame_info.forms {
            let mut data = create_test_credit_card_form_data();
            data.set_name(u16s(form_info.name));
            data.set_url(gurl(url));
            let form_name = data.name().to_vec();
            for field in data.mutable_fields() {
                let mut name = form_name.clone();
                name.extend(u16s("."));
                name.extend_from_slice(field.name());
                field.set_name(name);
            }
            data = self.lift(frame, data);

            // Creates the child frames, with the predecessor of each frame as the
            // index of its field among the fields of this form.
            let mut child_frames = Vec::new();
            for sub_info in &form_info.frames {
                let child = self.mock_form_forest(sub_info, Some((frame, data.global_id())));
                child_frames.push(FrameTokenWithPredecessor {
                    token: FrameToken::Local(child),
                    predecessor: i32::try_from(data.fields().len())
                        .unwrap_or(i32::MAX)
                        .min(sub_info.field_predecessor),
                });
            }
            data.set_child_frames(child_frames);

            if !form_info.name.is_empty() {
                assert!(
                    !self.forms.contains_key(form_info.name),
                    "a form is named twice in the test tree"
                );
                self.forms.insert(form_info.name, data.global_id());
            }
            forms.push(data);
        }

        let mut frame_data = FrameData::new(frame);
        frame_data.child_forms = forms;
        frame_data.parent_form = parent.map(|(_, form)| form);
        frame_data.has_driver = true;
        let previous = self.mocked.frame_datas.insert(frame, frame_data);
        assert!(previous.is_none(), "a frame is mocked twice");
        frame
    }

    /// `Lift()`: sets the host frame, origin and signatures of a form and of
    /// its fields, as the renderer of the frame would.
    fn lift(&self, frame: LocalFrameToken, mut form: FormData) -> FormData {
        form.set_host_frame(frame);
        form.set_main_frame_origin(self.drivers.get(frame).main_origin());
        let signature = fake_form_signature(&form, 0);
        let structural_signature = fake_form_signature(&form, 1);
        let host_frame = form.host_frame();
        let renderer_id = form.renderer_id();
        let origin = self.drivers.get(frame).origin().clone();
        for field in form.mutable_fields() {
            field.set_host_frame(host_frame);
            field.set_host_form_id(renderer_id);
            field.set_host_form_signature(signature);
            field.set_host_form_structural_signature(structural_signature);
            field.set_origin(origin.clone());
        }
        form
    }

    /// `MockFormForest()` for a tree whose root frame has the URL of the main
    /// frame. Returns the frame of the root.
    fn mock_tree(&mut self, root: FrameInfo) -> LocalFrameToken {
        self.mock_form_forest(&root, None)
    }

    /// `MockFlattening(form_fields, force_flatten)`: builds the expected flattened
    /// forest. The fields of `spans` are moved into the root of them.
    fn mock_flattening(&mut self, spans: &[Span], force_flatten: bool) {
        // Collects the fields.
        let mut fields: Vec<FormFieldData> = Vec::new();
        for s in spans {
            let source = self.mocked_form(s.form);
            if s.begin >= source.fields().len() {
                continue;
            }
            let count = s.count.min(source.fields().len() - s.begin);
            fields.extend_from_slice(&source.fields()[s.begin..s.begin + count]);
        }

        // Copies the mocked forest into the flattened forest, without fields.
        if self.flattened.frame_datas.is_empty() || force_flatten {
            self.flattened.frame_datas.clear();
            for frame in self.mocked.frame_datas.values() {
                let mut copy = FrameData::new(frame.frame_token);
                copy.parent_form = frame.parent_form;
                copy.child_forms = frame.child_forms.clone();
                for child_form in &mut copy.child_forms {
                    child_form.set_fields(Vec::new());
                }
                copy.has_driver = frame.has_driver;
                self.flattened.frame_datas.insert(frame.frame_token, copy);
            }
        }

        // Copies the fields to the root.
        let is_root = |s: &Span| {
            let driver = self.drivers.get(self.host_frame_of(s.form));
            driver.parent().is_none() || driver.is_sub_root()
        };
        let root_index = spans
            .iter()
            .position(is_root)
            .expect("exactly one form of the spans must be a root");
        let root = spans[root_index].form;
        assert!(
            spans.iter().all(|s| !is_root(s) || s.form == root),
            "only one form of the spans may be a root"
        );
        self.flattened_form_mut(root).set_fields(fields);

        // Validates the flattening.
        assert_eq!(
            self.flattened.frame_datas.len(),
            self.mocked.frame_datas.len()
        );
        for frame in self.flattened.frame_datas.values() {
            assert!(
                frame.parent_form.is_none()
                    || frame
                        .child_forms
                        .iter()
                        .all(|child| child.fields().is_empty()),
                "a non-root frame of the flattened forest has no fields"
            );
        }
    }

    fn mock_flattening_simple(&mut self, names: &[&'static str]) {
        let spans: Vec<Span> = names.iter().map(|name| all_of(name)).collect();
        self.mock_flattening(&spans, false);
    }

    fn host_frame_of(&self, name: &str) -> LocalFrameToken {
        self.mocked_form(name).host_frame()
    }

    fn driver_of_form(&self, name: &str) -> LocalFrameToken {
        self.host_frame_of(name)
    }

    fn mocked_frame_mut(&mut self, name: &str) -> &mut FrameData {
        let frame = self.host_frame_of(name);
        self.mocked
            .frame_datas
            .get_mut(&frame)
            .expect("the frame of a mocked form is mocked")
    }

    fn mocked_form(&self, name: &str) -> &FormData {
        let id = self
            .forms
            .get(name)
            .unwrap_or_else(|| panic!("no mocked form named {name}"));
        self.mocked
            .get_form_data(*id)
            .expect("a mocked form is in the mocked forest")
    }

    fn mocked_form_mut(&mut self, name: &str) -> &mut FormData {
        let id = *self
            .forms
            .get(name)
            .unwrap_or_else(|| panic!("no mocked form named {name}"));
        self.mocked
            .get_form_data_mut(id)
            .expect("a mocked form is in the mocked forest")
    }

    fn flattened_form(&self, name: &str) -> &FormData {
        let id = *self
            .forms
            .get(name)
            .unwrap_or_else(|| panic!("no mocked form named {name}"));
        self.flattened
            .get_form_data(id)
            .expect("a flattened form is in the flattened forest")
    }

    fn flattened_form_mut(&mut self, name: &str) -> &mut FormData {
        let id = *self
            .forms
            .get(name)
            .unwrap_or_else(|| panic!("no mocked form named {name}"));
        self.flattened
            .get_form_data_mut(id)
            .expect("a flattened form is in the flattened forest")
    }

    /// `UpdateTreeOfRendererForm(ff, form_name)`, with the mocked form.
    fn update(&mut self, ff: &mut FormForest, name: &str) {
        let form = self.mocked_form(name).clone();
        ff.update_tree_of_renderer_form(form, &mut self.drivers);
    }

    /// The frames of the form extraction triggers, for the expectations of the
    /// tests. The C++ tests use `EXPECT_CALL(driver, Trigger...)`.
    fn take_triggers(&self) -> Vec<LocalFrameToken> {
        self.drivers.take_triggers()
    }

    fn set_sub_root(&mut self, name: &str, value: bool) {
        let frame = self.driver_of_form(name);
        self.drivers.get_mut(frame).set_sub_root(value);
    }

    fn is_sub_root(&self, name: &str) -> bool {
        self.drivers.get(self.driver_of_form(name)).is_sub_root()
    }

    fn has_parent(&self, name: &str) -> bool {
        self.drivers
            .get(self.driver_of_form(name))
            .parent()
            .is_some()
    }

    fn frame_of(&self, name: &str) -> LocalFrameToken {
        self.driver_of_form(name)
    }

    /// `GetFlattenedForm()`, with the check of the C++ `CHECK`.
    fn checked_flattened_form(&self, name: &str) -> &FormData {
        assert!(
            !self.has_parent(name) || self.is_sub_root(name),
            "only roots have flattened fields"
        );
        self.flattened_form(name)
    }
}

/// `FormForestTestUpdateTree`: tests of `UpdateTreeOfRendererForm()`.
#[test]
fn update_tree_multiple_roots() {
    let mut fx = Fixture::new();
    fx.mock_tree(frame(vec![
        form_with_frames("main1", vec![frame(vec![form("child1")])]),
        form_with_frames("main2", vec![frame(vec![form("child2")])]),
    ]));
    fx.mock_flattening_simple(&["main1", "child1"]);
    fx.mock_flattening_simple(&["main2", "child2"]);
    let mut ff = FormForest::default();
    fx.update(&mut ff, "child1");
    fx.update(&mut ff, "child2");
    fx.update(&mut ff, "main1");
    fx.update(&mut ff, "main2");
    assert_forest_eq(&ff, &fx.flattened);
}

/// Tests that only forms with an unseen parent form lead to a trigger on the
/// parent frame.
#[test]
fn update_tree_trigger_form_extraction_in_driver_frame() {
    let mut fx = Fixture::new();
    fx.mock_tree(frame(vec![
        form_with_frames("main1", vec![frame(vec![form("child1")])]),
        form_with_frames("main2", vec![frame(vec![form("child2")])]),
    ]));
    fx.mock_flattening_simple(&["main1", "child1"]);
    fx.mock_flattening_simple(&["main2", "child2"]);
    let main1 = fx.frame_of("main1");
    let main2 = fx.frame_of("main2");
    let mut ff = FormForest::default();

    fx.update(&mut ff, "child1");
    assert_eq!(fx.take_triggers(), vec![main1]);
    fx.update(&mut ff, "main1");
    assert_eq!(fx.take_triggers(), vec![]);
    fx.update(&mut ff, "child1");
    assert_eq!(fx.take_triggers(), vec![]);
    fx.update(&mut ff, "child2");
    assert_eq!(fx.take_triggers(), vec![main2]);
    fx.update(&mut ff, "main2");
    assert_eq!(fx.take_triggers(), vec![]);
    assert_forest_eq(&ff, &fx.flattened);
}

/// Tests that at most 64 descendants are flattened into their root.
#[test]
fn update_tree_size_limit() {
    let form_name =
        |num: usize| -> &'static str { Box::leak(format!("form{num}").into_boxed_str()) };
    // The number of maximum descendants according to
    // `UpdateTreeOfRendererForm()`.
    const MAX_FLATTENED: usize = 64;
    // The number of descendants that get flattened. The frames either flatten all
    // their forms or none.
    const ACTUAL_FLATTENED: usize = MAX_FLATTENED / 3 * 3;
    // The number of descendants that are generated.
    const DESCENDANTS: usize = 90;

    let mut fx = Fixture::new();
    let mut root = form(form_name(0));
    for i in 0..DESCENDANTS / 3 {
        root.frames.push(frame(vec![
            form(form_name(3 * i + 1)),
            form(form_name(3 * i + 2)),
            form(form_name(3 * i + 3)),
        ]));
    }
    fx.mock_tree(FrameInfo {
        url: None,
        forms: vec![root],
        policy: AutofillPermissionPolicy::Default,
        field_predecessor: i32::MAX,
    });
    for i in ACTUAL_FLATTENED + 1..=DESCENDANTS {
        fx.set_sub_root(form_name(i), true);
        fx.mocked_frame_mut(form_name(i)).parent_form = None;
    }
    let flattened: Vec<Span> = (0..=ACTUAL_FLATTENED)
        .map(|i| all_of(form_name(i)))
        .collect();
    fx.mock_flattening(&flattened, false);
    for i in ACTUAL_FLATTENED + 1..=DESCENDANTS {
        fx.mock_flattening(&[all_of(form_name(i))], false);
    }

    let mut ff = FormForest::default();
    for i in 0..=DESCENDANTS {
        fx.update(&mut ff, form_name(i));
    }
    for i in (ACTUAL_FLATTENED + 1..=DESCENDANTS).step_by(3) {
        // See the C++ comments: the forms are seen again to reinstate their fields.
        fx.update(&mut ff, form_name(i));
        fx.update(&mut ff, form_name(i + 1));
    }
    assert_forest_eq(&ff, &fx.flattened);
}

/// The permutations of the order of `UpdateTreeOfRendererForm()` calls for the
/// vertical tree main -> inner -> leaf.
#[test]
fn update_order_vertical() {
    for order in permutations(&["main", "inner", "leaf"]) {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![form_with_frames(
            "main",
            vec![frame(vec![form_with_frames(
                "inner",
                vec![frame(vec![form("leaf")])],
            )])
            .url(IFRAME_URL)],
        )]));
        fx.mock_flattening_simple(&["main", "inner", "leaf"]);
        let mut ff = FormForest::default();
        for name in order {
            fx.update(&mut ff, name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Siblings from the same frame are merged into their root form, in any order.
#[test]
fn update_order_horizontal_multi_form_single_frame() {
    for order in flattened_permutations(&[vec!["main"], vec!["child1", "child2"]]) {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![form_with_frames(
            "main",
            vec![frame(vec![form("child1"), form("child2")])],
        )]));
        fx.mock_flattening_simple(&["main", "child1", "child2"]);
        let mut ff = FormForest::default();
        for name in order {
            fx.update(&mut ff, name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Siblings from different frames are merged into their root form, in any order.
#[test]
fn update_order_horizontal_multi_frame_single_form() {
    for order in permutations(&["main", "child1", "child2"]) {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![form_with_frames(
            "main",
            vec![frame(vec![form("child1")]), frame(vec![form("child2")])],
        )]));
        fx.mock_flattening_simple(&["main", "child1", "child2"]);
        let mut ff = FormForest::default();
        for name in order {
            fx.update(&mut ff, name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Siblings from multiple and the same frame are merged into their root form.
#[test]
fn update_order_horizontal_multi_form_multi_frame() {
    for order in flattened_permutations(&[
        vec!["main"],
        vec!["child1", "child2"],
        vec!["child3", "child4"],
    ]) {
        let mut fx = Fixture::new();
        fx.mock_tree(
            frame(vec![form_with_frames(
                "main",
                vec![
                    frame(vec![form("child1"), form("child2")])
                        .url("https://main.frame.com/child1+2")
                        .predecessor(-1),
                    frame(vec![form("child3"), form("child4")])
                        .url("https://main.frame.com/child3+4")
                        .predecessor(5),
                ],
            )])
            .url(MAIN_URL),
        );
        fx.mock_flattening_simple(&["child1", "child2", "main", "child3", "child4"]);
        let mut ff = FormForest::default();
        for name in order {
            fx.update(&mut ff, name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Fields of subforms are inserted into the parent form at the index given by
/// the predecessors of the child frames.
#[test]
fn update_split_form() {
    for (field0, field1, field2) in [(-1, -1, -1), (-1, 2, 5), (1, 1, 1), (3, 3, 3), (5, 5, 5)] {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![form_with_frames(
            "main",
            vec![
                frame(vec![form("child1"), form("child2")]).predecessor(field0),
                frame(vec![form("child3"), form("child4")]).predecessor(field1),
                frame(vec![form("child5"), form("child6")]).predecessor(field2),
            ],
        )]));
        let to_index = |v: i32| usize::try_from(v + 1).unwrap_or(0);
        let spans = [
            span("main", 0, to_index(field0)),
            all_of("child1"),
            all_of("child2"),
            span(
                "main",
                to_index(field0),
                usize::try_from(field1 - field0).unwrap_or(0),
            ),
            all_of("child3"),
            all_of("child4"),
            span(
                "main",
                to_index(field1),
                usize::try_from(field2 - field1).unwrap_or(0),
            ),
            all_of("child5"),
            all_of("child6"),
            from_index("main", to_index(field2)),
        ];
        fx.mock_flattening(&spans, false);
        let mut ff = FormForest::default();
        for name in [
            "child1", "child2", "child3", "main", "child4", "child5", "child6",
        ] {
            fx.update(&mut ff, name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Children and grandchildren are merged into the complex tree, in any order.
#[test]
fn update_complex_order() {
    for order in flattened_permutations(&[
        vec!["main"],
        vec!["child1", "child2"],
        vec!["grandchild1", "grandchild2"],
        vec!["grandchild3", "grandchild4"],
    ]) {
        let mut fx = Fixture::new();
        fx.mock_tree(
            frame(vec![form_with_frames(
                "main",
                vec![frame(vec![
                    form_with_frames(
                        "child1",
                        vec![
                            frame(vec![form("grandchild1"), form("grandchild2")])
                                .url("https://main.frame.com/grandchild1+2")
                                .predecessor(-1),
                            frame(vec![form("grandchild3"), form("grandchild4")])
                                .url("https://main.frame.com/grandchild3+4")
                                .predecessor(5),
                        ],
                    ),
                    form("child2"),
                ])
                .url("https://main.frame.com/children")
                .predecessor(2)],
            )])
            .url(MAIN_URL),
        );
        fx.mock_flattening(
            &[
                span("main", 0, 3),
                all_of("grandchild1"),
                all_of("grandchild2"),
                all_of("child1"),
                all_of("grandchild3"),
                all_of("grandchild4"),
                all_of("child2"),
                from_index("main", 3),
            ],
            false,
        );
        let mut ff = FormForest::default();
        for name in order {
            fx.update(&mut ff, name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Erasing a form removes the form and its fields.
#[test]
fn erase_form_field_removal() {
    let mut fx = Fixture::new();
    fx.mock_tree(frame(vec![form_with_frames(
        "main",
        vec![frame(vec![form_with_frames(
            "inner",
            vec![frame(vec![form("leaf")])],
        )])
        .url(IFRAME_URL)],
    )]));
    let mut ff = FormForest::default();
    fx.update(&mut ff, "main");
    fx.update(&mut ff, "inner");
    fx.update(&mut ff, "leaf");
    let removed_form = fx.mocked_form("leaf").global_id();
    let erased = ff.erase_forms(&[removed_form]);
    assert_eq!(erased, BTreeSet::from([fx.mocked_form("main").global_id()]));
    let frame_token = removed_form.frame_token;
    if let Some(frame_data) = fx.mocked.frame_datas.get_mut(&frame_token) {
        frame_data
            .child_forms
            .retain(|form| form.global_id() != removed_form);
    }
    fx.mock_flattening_simple(&["main", "inner"]);
    assert_eq!(fx.checked_flattened_form("main").fields().len(), 12);
    assert_forest_eq(&ff, &fx.flattened);
}

/// Erasing a form unsets the parent of the children of the erased form.
#[test]
fn erase_form_parent_reset() {
    let mut fx = Fixture::new();
    fx.mock_tree(frame(vec![form_with_frames(
        "main",
        vec![frame(vec![form_with_frames(
            "inner",
            vec![frame(vec![form("leaf")])],
        )])
        .url(IFRAME_URL)],
    )]));
    let mut ff = FormForest::default();
    fx.update(&mut ff, "main");
    fx.update(&mut ff, "inner");
    fx.update(&mut ff, "leaf");
    let removed_form = fx.mocked_form("inner").global_id();
    let erased = ff.erase_forms(&[removed_form]);
    assert_eq!(erased, BTreeSet::from([fx.mocked_form("main").global_id()]));
    let frame_token = removed_form.frame_token;
    if let Some(frame_data) = fx.mocked.frame_datas.get_mut(&frame_token) {
        frame_data
            .child_forms
            .retain(|form| form.global_id() != removed_form);
    }
    fx.set_sub_root("leaf", true);
    fx.mocked_frame_mut("leaf").parent_form = None;
    fx.mock_flattening(&[all_of("main")], false);
    fx.mock_flattening(&[all_of("leaf")], false);
    let leaf_fields = fx.checked_flattened_form("leaf").fields().to_vec();
    fx.flattened_form_mut("main")
        .mutable_fields()
        .extend(leaf_fields);
    fx.flattened_form_mut("leaf").set_fields(Vec::new());
    assert_eq!(fx.checked_flattened_form("main").fields().len(), 12);
    assert_eq!(fx.checked_flattened_form("leaf").fields().len(), 0);
    assert_forest_eq(&ff, &fx.flattened);
}

/// Erasing a frame removes its form and fields, with and without keeping the
/// frame.
#[test]
fn erase_frame_field_removal() {
    for keep_frame in [false, true] {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![form_with_frames(
            "main",
            vec![frame(vec![form_with_frames(
                "inner",
                vec![frame(vec![form("leaf")])],
            )])
            .url(IFRAME_URL)],
        )]));
        let mut ff = FormForest::default();
        fx.update(&mut ff, "main");
        fx.update(&mut ff, "inner");
        fx.update(&mut ff, "leaf");
        let leaf_frame = fx.mocked_form("leaf").host_frame();
        ff.erase_forms_of_frame(leaf_frame, keep_frame);
        if keep_frame {
            if let Some(frame_data) = fx.mocked.frame_datas.get_mut(&leaf_frame) {
                frame_data.child_forms.clear();
            }
        } else {
            fx.mocked.frame_datas.remove(&leaf_frame);
        }
        fx.mock_flattening_simple(&["main", "inner"]);
        assert_eq!(fx.checked_flattened_form("main").fields().len(), 12);
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Erasing a frame unsets the parent of the children of the erased frame.
#[test]
fn erase_frame_parent_reset() {
    for keep_frame in [false, true] {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![form_with_frames(
            "main",
            vec![frame(vec![form_with_frames(
                "inner",
                vec![frame(vec![form("leaf")])],
            )])
            .url(IFRAME_URL)],
        )]));
        let mut ff = FormForest::default();
        fx.update(&mut ff, "main");
        fx.update(&mut ff, "inner");
        fx.update(&mut ff, "leaf");
        let inner_frame = fx.mocked_form("inner").host_frame();
        ff.erase_forms_of_frame(inner_frame, keep_frame);
        if keep_frame {
            if let Some(frame_data) = fx.mocked.frame_datas.get_mut(&inner_frame) {
                frame_data.child_forms.clear();
            }
        } else {
            fx.mocked.frame_datas.remove(&inner_frame);
        }
        fx.set_sub_root("leaf", true);
        fx.mocked_frame_mut("leaf").parent_form = None;
        fx.mock_flattening(&[all_of("main")], false);
        fx.mock_flattening(&[all_of("leaf")], false);
        let leaf_fields = fx.checked_flattened_form("leaf").fields().to_vec();
        fx.flattened_form_mut("main")
            .mutable_fields()
            .extend(leaf_fields);
        fx.flattened_form_mut("leaf").set_fields(Vec::new());
        assert_eq!(fx.checked_flattened_form("main").fields().len(), 12);
        assert_eq!(fx.checked_flattened_form("leaf").fields().len(), 0);
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// The fixture of the field changes: a main form with three child frames, each
/// with two child forms.
fn field_change_fixture() -> Fixture {
    let mut fx = Fixture::new();
    fx.mock_tree(
        frame(vec![form_with_frames(
            "main",
            vec![
                frame(vec![form("child1"), form("child2")])
                    .url("https://main.frame.com/child1+2")
                    .predecessor(-1),
                frame(vec![form("child3"), form("child4")])
                    .url("https://main.frame.com/child3+4")
                    .predecessor(2),
                frame(vec![form("child5"), form("child6")])
                    .url("https://main.frame.com/child5+6")
                    .predecessor(5),
            ],
        )])
        .url(MAIN_URL),
    );
    mock_field_change_flattening(&mut fx);
    fx
}

/// `FormForestTestUpdateFieldChange::MockFlattening()`.
fn mock_field_change_flattening(fx: &mut Fixture) {
    fx.mock_flattening(
        &[
            all_of("child1"),
            all_of("child2"),
            span("main", 0, 3),
            all_of("child3"),
            all_of("child4"),
            span("main", 3, 3),
            all_of("child5"),
            all_of("child6"),
            from_index("main", 6),
        ],
        false,
    );
}

fn update_tree_of_all_forms(fx: &mut Fixture, ff: &mut FormForest) {
    for name in [
        "main", "child1", "child2", "child3", "child4", "child5", "child6",
    ] {
        fx.update(ff, name);
    }
}

/// Removing a field from a form is reflected in the form tree.
#[test]
fn field_remove() {
    let cases: [(&'static str, usize); 8] = [
        ("main", 2),
        ("main", 3),
        ("child1", 0),
        ("child2", 1),
        ("child3", 2),
        ("child4", 3),
        ("child5", 4),
        ("child6", 5),
    ];
    for (name, index) in cases {
        let mut fx = field_change_fixture();
        let mut ff = FormForest::default();
        update_tree_of_all_forms(&mut fx, &mut ff);
        assert_forest_eq(&ff, &fx.flattened);

        fx.mocked_form_mut(name).mutable_fields().remove(index);

        mock_field_change_flattening(&mut fx);
        fx.update(&mut ff, name);
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Adding a field to a form is reflected in the form tree.
#[test]
fn field_add() {
    let cases: [(&'static str, usize); 8] = [
        ("main", 2),
        ("main", 3),
        ("child1", 0),
        ("child2", 1),
        ("child3", 2),
        ("child4", 3),
        ("child5", 4),
        ("child6", 5),
    ];
    for (name, index) in cases {
        let mut fx = field_change_fixture();
        let mut ff = FormForest::default();
        update_tree_of_all_forms(&mut fx, &mut ff);
        assert_forest_eq(&ff, &fx.flattened);

        let mut field = fx.mocked_form(name).fields()[0].clone();
        let mut new_name = field.name().to_vec();
        new_name.extend(u16s("_copy"));
        field.set_name(new_name);
        field.set_renderer_id(make_field_renderer_id());
        fx.mocked_form_mut(name)
            .mutable_fields()
            .insert(index, field);

        mock_field_change_flattening(&mut fx);
        fx.update(&mut ff, name);
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Moving a field between forms of the same frame is reflected in the form tree.
#[test]
fn field_move() {
    type Move = ((&'static str, usize), (&'static str, usize));
    let cases: [Move; 8] = [
        (("main", 0), ("main", 5)),
        (("main", 5), ("main", 0)),
        (("child1", 0), ("child1", 5)),
        (("child1", 5), ("child1", 0)),
        (("child1", 1), ("child1", 4)),
        (("child1", 3), ("child2", 3)),
        (("child3", 5), ("child4", 0)),
        (("child6", 5), ("child5", 0)),
    ];
    for ((source_name, source_index), (target_name, target_index)) in cases {
        let mut fx = field_change_fixture();
        let mut ff = FormForest::default();
        update_tree_of_all_forms(&mut fx, &mut ff);
        assert_forest_eq(&ff, &fx.flattened);

        let mut field = fx.mocked_form(source_name).fields()[source_index].clone();
        field.set_host_form_id(fx.mocked_form(target_name).renderer_id());
        if source_index > target_index {
            fx.mocked_form_mut(source_name)
                .mutable_fields()
                .remove(source_index);
            fx.mocked_form_mut(target_name)
                .mutable_fields()
                .insert(target_index, field);
        } else {
            fx.mocked_form_mut(target_name)
                .mutable_fields()
                .insert(target_index, field);
            fx.mocked_form_mut(source_name)
                .mutable_fields()
                .remove(source_index);
        }

        mock_field_change_flattening(&mut fx);
        fx.update(&mut ff, source_name);
        if source_name != target_name {
            fx.update(&mut ff, target_name);
        }
        assert_forest_eq(&ff, &fx.flattened);
    }
}

/// Multiple calls of `UpdateTreeOfRendererForm()` are no-ops.
#[test]
fn converge() {
    let mut fx = Fixture::new();
    fx.mock_tree(
        frame(vec![form_with_frames(
            "main",
            vec![frame(vec![
                form_with_frames(
                    "child1",
                    vec![
                        frame(vec![form("grandchild1")]).url("https://main.frame.com/grandchild1"),
                        frame(vec![form("grandchild2")]).url("https://main.frame.com/grandchild2"),
                    ],
                ),
                form("child2"),
            ])
            .url("https://main.frame.com/children")],
        )])
        .url(MAIN_URL),
    );
    fx.mock_flattening_simple(&["main", "child1", "grandchild1", "grandchild2", "child2"]);
    let mut ff = FormForest::default();
    for name in ["main", "child1", "child2", "grandchild1", "grandchild2"] {
        fx.update(&mut ff, name);
    }
    assert_forest_eq(&ff, &fx.flattened);
    for name in [
        "main",
        "child1",
        "child1",
        "child2",
        "child2",
        "main",
        "grandchild1",
        "grandchild2",
        "grandchild2",
        "grandchild1",
        "child2",
        "child1",
        "main",
    ] {
        fx.update(&mut ff, name);
    }
    assert_forest_eq(&ff, &fx.flattened);
}

/// Removing a frame from `FormData::child_frames` removes the fields of the
/// frame, but not the frame itself.
#[test]
fn remove_frame() {
    let child1 = form_with_frames(
        "child1",
        vec![
            frame(vec![form("grandchild1")]).url("https://main.frame.com/grandchild1"),
            frame(vec![form_with_frames(
                "grandchild2",
                vec![frame(vec![form("greatgrandchild")])
                    .url("https://main.frame.com/greatgrandchild")],
            )])
            .url("https://main.frame.com/grandchild2"),
        ],
    );
    let mut fx = Fixture::new();
    fx.mock_tree(
        frame(vec![form_with_frames(
            "main",
            vec![frame(vec![child1, form("child2")]).url("https://main.frame.com/children")],
        )])
        .url(MAIN_URL),
    );
    fx.mock_flattening_simple(&[
        "main",
        "child1",
        "grandchild1",
        "grandchild2",
        "greatgrandchild",
        "child2",
    ]);
    let mut ff = FormForest::default();
    for name in [
        "main",
        "child1",
        "child2",
        "grandchild1",
        "grandchild2",
        "greatgrandchild",
    ] {
        fx.update(&mut ff, name);
    }
    assert_forest_eq(&ff, &fx.flattened);
    assert_eq!(fx.checked_flattened_form("main").fields().len(), 6 * 6);

    // Remove the last frame of "child1", which contains "grandchild2" and
    // indirectly "greatgrandchild".
    fx.set_sub_root("grandchild2", true);
    let mut child_frames = fx.mocked_form("child1").child_frames().to_vec();
    child_frames.pop();
    fx.mocked_form_mut("child1").set_child_frames(child_frames);
    fx.mocked_frame_mut("grandchild2").parent_form = None;
    fx.mocked_form_mut("grandchild2").set_fields(Vec::new());
    fx.mocked_form_mut("greatgrandchild").set_fields(Vec::new());
    fx.mock_flattening(
        &[
            all_of("main"),
            all_of("child1"),
            all_of("grandchild1"),
            all_of("child2"),
        ],
        true,
    );
    fx.mock_flattening(&[all_of("grandchild2"), all_of("greatgrandchild")], false);
    assert_eq!(fx.checked_flattened_form("main").fields().len(), 4 * 6);
    assert_eq!(fx.checked_flattened_form("grandchild2").fields().len(), 0);
    fx.update(&mut ff, "child1");
    assert_forest_eq(&ff, &fx.flattened);
}

/// `GetBrowserForm()`: a single frame flattens to itself.
#[test]
fn flatten_single_frame() {
    let mut fx = Fixture::new();
    fx.mock_tree(frame(vec![form("main")]).url(MAIN_URL));
    fx.mock_flattening_simple(&["main"]);
    let browser = fx
        .flattened
        .get_browser_form(fx.mocked_form("main").global_id())
        .expect("the browser form exists");
    assert_form_eq(browser, fx.flattened_form("main"));
}

/// `GetBrowserForm()`: a non-trivial tree is flattened into its root, for any
/// form of the tree.
#[test]
fn flatten_hierarchy() {
    for name in ["main", "child1", "child2"] {
        let mut fx = Fixture::new();
        fx.mock_tree(frame(vec![
            form_with_frames("main", vec![frame(vec![form("child1"), form("child2")])]),
            form_with_frames("main2", vec![frame(vec![form("child3"), form("child4")])]),
        ]));
        fx.mock_flattening_simple(&["main", "child1", "child2"]);
        fx.mock_flattening_simple(&["main2", "child3", "child4"]);
        let browser = fx
            .flattened
            .get_browser_form(fx.mocked_form(name).global_id())
            .expect("the browser form exists");
        assert_form_eq(browser, fx.flattened_form("main"));
    }
}

/// Fills `form` with values, and returns the renderer forms of its fields.
fn renderer_forms_of(fx: &Fixture, name: &str, profile: Profile) -> Vec<FormData> {
    let filled = with_values(fx.flattened_form(name).clone(), profile);
    fx.flattened
        .get_renderer_forms_of_browser_fields(filled.fields())
}

/// A solitaire main frame form is filled as usual.
#[test]
fn unflatten_main_frame() {
    let mut fx = Fixture::new();
    fx.mock_tree(frame(vec![form("main"), form("main2")]).url(MAIN_URL));
    fx.mock_flattening_simple(&["main"]);
    fx.mock_flattening_simple(&["main2"]);
    let expectation = vec![with_values(fx.mocked_form("main").clone(), Profile(0))];
    let actual = renderer_forms_of(&fx, "main", Profile(0));
    assert_unordered_forms_eq(&actual, &expectation);
}

/// A child frame form is filled as usual.
#[test]
fn unflatten_child_frame() {
    let mut fx = Fixture::new();
    fx.mock_tree(
        frame(vec![form_with_frames(
            "main",
            vec![frame(vec![form("child")]).url(IFRAME_URL)],
        )])
        .url(MAIN_URL),
    );
    fx.mock_flattening_simple(&["main", "child"]);
    let expectation = vec![
        with_values(fx.mocked_form("main").clone(), Profile(0)),
        with_values(fx.mocked_form("child").clone(), Profile(1)),
    ];
    let actual = renderer_forms_of(&fx, "main", Profile(0));
    assert_unordered_forms_eq(&actual, &expectation);
}

/// A tree of forms is filled, but other neighboring trees are not.
#[test]
fn unflatten_large_tree() {
    let mut fx = Fixture::new();
    fx.mock_tree(
        frame(vec![
            form_with_frames(
                "main",
                vec![frame(vec![
                    form_with_frames(
                        "child1",
                        vec![
                            frame(vec![form("grandchild1"), form("grandchild2")])
                                .url("https://main.frame.com/grandchild1+2"),
                            frame(vec![form("grandchild3"), form("grandchild4")])
                                .url("https://main.frame.com/grandchild3+4"),
                        ],
                    ),
                    form("child2"),
                ])
                .url("https://main.frame.com/children")],
            ),
            form_with_frames(
                "main2",
                vec![frame(vec![form("niece1"), form("niece2")])
                    .url("https://main.frame.com/nieces")],
            ),
        ])
        .url(MAIN_URL),
    );
    fx.mock_flattening_simple(&[
        "main",
        "grandchild1",
        "grandchild2",
        "child1",
        "grandchild3",
        "grandchild4",
        "child2",
    ]);
    fx.mock_flattening_simple(&["main2", "niece1", "niece2"]);
    let expectation = vec![
        with_values(fx.mocked_form("main").clone(), Profile(0)),
        with_values(fx.mocked_form("grandchild1").clone(), Profile(1)),
        with_values(fx.mocked_form("grandchild2").clone(), Profile(2)),
        with_values(fx.mocked_form("child1").clone(), Profile(3)),
        with_values(fx.mocked_form("grandchild3").clone(), Profile(4)),
        with_values(fx.mocked_form("grandchild4").clone(), Profile(5)),
        with_values(fx.mocked_form("child2").clone(), Profile(6)),
    ];
    let actual = renderer_forms_of(&fx, "main", Profile(0));
    assert_unordered_forms_eq(&actual, &expectation);
}

/// The order of frame tokens: irreflexive, asymmetric and transitive. The C++
/// comparator also orders a null pointer first. A Rust map has no null key, so
/// the test checks the order of the tokens that the map uses.
#[test]
fn frame_data_comparator() {
    let mut x = make_local_frame_token();
    let mut y = make_local_frame_token();
    if y < x {
        std::mem::swap(&mut x, &mut y);
    }
    let xx = x;
    assert!(x < y);
    assert!(!(x < x));
    assert!(!(xx < xx));
    assert!(!(x < xx));
    assert!(!(xx < x));
    assert!(!(y < x));
}

/// The cases of `ForEachInSetDifferenceTest`: `(lhs, rhs, diff, comparisons)`.
#[test]
fn for_each_in_set_difference_cases() {
    type Case<'a> = (&'a [usize], &'a [usize], &'a [usize], usize);
    let cases: [Case<'_>; 12] = [
        (&[], &[], &[], 0),
        (&[], &[1, 2, 3], &[], 0),
        (&[1], &[1, 2, 3, 4], &[], 1),
        (&[1, 2, 3], &[1, 2, 3], &[], 3),
        (&[1, 2, 3], &[1, 2, 3, 4, 5], &[], 3),
        (&[3, 4, 1, 2], &[1, 2, 3, 4], &[], 6),
        (&[1, 2, 3, 4], &[1, 2, 3], &[4], 6),
        (&[1, 2, 3, 4], &[1, 3, 4], &[2], 6),
        (&[1, 2, 3, 4], &[4, 3, 2, 1], &[], 13),
        (&[3, 4, 1, 2], &[1, 2, 3], &[4], 8),
        (&[1, 2, 3, 4], &[1], &[2, 3, 4], 4),
        (&[1, 2, 3, 4], &[], &[1, 2, 3, 4], 0),
    ];
    for (lhs, rhs, diff, expected_comparisons) in cases {
        let comparisons = Cell::new(0usize);
        let to_dummies = |values: &[usize]| -> Vec<Dummy<'_>> {
            values
                .iter()
                .map(|&val| Dummy {
                    val,
                    comparisons: &comparisons,
                })
                .collect()
        };
        let lhs = to_dummies(lhs);
        let rhs = to_dummies(rhs);
        let mut actual = Vec::new();
        for_each_in_set_difference(&lhs, &rhs, |d| d, |d| actual.push(d.val));
        assert_eq!(actual, diff);
        assert_eq!(comparisons.get(), expected_comparisons);
    }
}

/// A value that counts its comparisons, as the `Dummy` of the C++ test.
struct Dummy<'a> {
    val: usize,
    comparisons: &'a Cell<usize>,
}

impl PartialEq for Dummy<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.comparisons.set(self.comparisons.get() + 1);
        self.val == other.val
    }
}
