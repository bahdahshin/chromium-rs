// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/stream_model_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::components::feed::core::proto::v2::store::{
    DataOperation, StreamStructure_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use components_feed_s1::feedstore_util::stream_key;
use components_feed_s1::protocol_translator::StreamModelUpdateRequest;
use components_feed_s1::protocol_translator::StreamModelUpdateRequestSource;
use components_signin_s6::types::EphemeralChangeId;

use super::{Context, Observer, StoreObserver, StoreUpdate, StreamModel, UiUpdate};
use crate::logging_parameters::LoggingParameters;
use crate::stream_builder::*;

fn content_frames(model: &StreamModel) -> Vec<String> {
    model
        .get_content_list()
        .iter()
        .map(|&rev| match model.find_content(rev) {
            Some(content) => String::from_utf8_lossy(&content.frame).into_owned(),
            None => "<null>".to_string(),
        })
        .collect()
}

fn strs(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}

/// `TestObserver`: remembers the last UI update.
#[derive(Default)]
struct TestObserver {
    update: RefCell<Option<UiUpdate>>,
}

impl Observer for TestObserver {
    fn on_ui_update(&self, update: &UiUpdate) {
        *self.update.borrow_mut() = Some(update.clone());
    }
}

impl TestObserver {
    /// Adds a new observer to `model`. The returned `Rc` must be kept alive.
    fn attach(model: &StreamModel) -> Rc<TestObserver> {
        let observer = Rc::new(TestObserver::default());
        let as_dyn: Rc<dyn Observer> = observer.clone();
        model.add_observer(&as_dyn);
        observer
    }

    fn content_list_changed(&self) -> bool {
        self.update
            .borrow()
            .as_ref()
            .is_some_and(|update| update.content_list_changed)
    }

    fn update(&self) -> Option<UiUpdate> {
        self.update.borrow().clone()
    }

    fn clear(&self) {
        *self.update.borrow_mut() = None;
    }
}

/// `TestStoreObserver`: remembers the last store update.
#[derive(Default)]
struct TestStoreObserver {
    update: RefCell<Option<StoreUpdate>>,
}

impl StoreObserver for TestStoreObserver {
    fn on_store_change(&self, update: StoreUpdate) {
        *self.update.borrow_mut() = Some(update);
    }
}

impl TestStoreObserver {
    /// Sets a new store observer on `model`. The returned `Rc` must be kept
    /// alive, since the model holds the observer weakly.
    fn attach(model: &mut StreamModel) -> Rc<TestStoreObserver> {
        let observer = Rc::new(TestStoreObserver::default());
        let as_dyn: Rc<dyn StoreObserver> = observer.clone();
        model.set_store_observer(Some(&as_dyn));
        observer
    }

    fn sequence_number(&self) -> Option<i32> {
        self.update
            .borrow()
            .as_ref()
            .map(|update| update.sequence_number)
    }

    fn operations_len(&self) -> Option<usize> {
        self.update
            .borrow()
            .as_ref()
            .map(|update| update.operations.len())
    }

    fn has_update(&self) -> bool {
        self.update.borrow().is_some()
    }

    fn clear(&self) {
        *self.update.borrow_mut() = None;
    }
}

fn new_model(context: &Context) -> StreamModel {
    StreamModel::new(context, LoggingParameters::default())
}

/// The operations of a new cluster `i` with its content.
fn cluster_operations(i: i32, root: ContentId) -> Vec<DataOperation> {
    vec![
        make_structure_operation(make_cluster(i, root)),
        make_structure_operation(make_content_node(i, make_cluster_id(i))),
        make_content_operation(make_content(i)),
    ]
}

#[test]
fn construct_empty_model() {
    let context = Context::default();
    let model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    assert_eq!(0, model.get_content_list().len());
}

#[test]
fn execute_operations_typical_stream() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    let store_observer = TestStoreObserver::attach(&mut model);
    model.execute_operations(make_typical_stream_operations());
    assert!(observer.content_list_changed());
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
    assert!(store_observer.has_update());
    assert_eq!(
        Some(make_typical_stream_operations().len()),
        store_observer.operations_len()
    );
}

#[test]
fn add_content_without_root() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let operations = vec![
        make_structure_operation(make_cluster(0, make_root_id(0))),
        make_structure_operation(make_content_node(0, make_cluster_id(0))),
        make_content_operation(make_content(0)),
    ];
    model.execute_operations(operations);
    // Without a root, no content is visible.
    assert_eq!(Vec::<String>::new(), content_frames(&model));
}

// Verify Stream -> Content works.
#[test]
fn add_stream_content() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let operations = vec![
        make_structure_operation(make_stream(0)),
        make_structure_operation(make_content_node(0, make_root_id(0))),
        make_content_operation(make_content(0)),
    ];
    model.execute_operations(operations);
    assert_eq!(strs(&["f:0"]), content_frames(&model));
}

#[test]
fn add_root_as_child() {
    // When the root is added as a child, it's no longer considered a root.
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut stream_with_parent = make_stream(0);
    stream_with_parent.parent_id = Some(make_content_content_id(0));
    let operations = vec![
        make_structure_operation(make_stream(0)),
        make_structure_operation(make_content_node(0, make_root_id(0))),
        make_content_operation(make_content(0)),
        make_structure_operation(stream_with_parent),
    ];
    model.execute_operations(operations);
    assert_eq!(Vec::<String>::new(), content_frames(&model));
}

#[test]
fn remove_cluster() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut operations = make_typical_stream_operations();
    operations.push(make_structure_operation(make_remove(make_cluster_id(0))));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:1"]), content_frames(&model));
}

#[test]
fn remove_content() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut operations = make_typical_stream_operations();
    operations.push(make_structure_operation(make_remove(
        make_content_content_id(0),
    )));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:1"]), content_frames(&model));
}

#[test]
fn remove_root() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut operations = make_typical_stream_operations();
    operations.push(make_structure_operation(make_remove(make_root_id(0))));
    model.execute_operations(operations);
    assert_eq!(Vec::<String>::new(), content_frames(&model));
}

#[test]
fn remove_and_add_root() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut operations = make_typical_stream_operations();
    operations.push(make_structure_operation(make_remove(make_root_id(0))));
    operations.push(make_structure_operation(make_stream(0)));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
}

#[test]
fn second_root_stream_is_ignored() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    // Add a second stream root, but it is ignored.
    let mut operations = make_typical_stream_operations();
    let mut root2 = make_stream(2);
    root2.is_root = false;
    operations.push(make_structure_operation(root2));
    operations.push(make_structure_operation(make_content_node(
        9,
        make_root_id(2),
    )));
    operations.push(make_content_operation(make_content(9)));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
    // Remove the first stream root, now the second root is used.
    model.execute_operations(vec![make_structure_operation(make_remove(make_root_id(0)))]);
    assert_eq!(strs(&["f:9"]), content_frames(&model));
}

#[test]
fn second_root_with_is_root_is_selected() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    // Set up operations which add two roots. The second root is chosen because
    // it has is_root=true set.
    let mut operations = make_typical_stream_operations();
    if let Some(structure) = operations[0].structure.as_mut() {
        structure.is_root = false;
    }
    operations.push(make_structure_operation(make_stream(2)));
    operations.push(make_structure_operation(make_content_node(
        9,
        make_root_id(2),
    )));
    operations.push(make_content_operation(make_content(9)));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:9"]), content_frames(&model));
}

#[test]
fn remove_and_update_cluster() {
    // Remove a cluster and add it back. Adding it back keeps its original
    // placement.
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut operations = make_typical_stream_operations();
    operations.push(make_structure_operation(make_remove(make_cluster_id(0))));
    operations.push(make_structure_operation(make_cluster(0, make_root_id(0))));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
}

#[test]
fn remove_and_append_to_new_parent() {
    // Attempt to re-parent a node. This is not allowed, the old parent remains.
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let mut operations = make_typical_stream_operations();
    operations.push(make_structure_operation(make_remove(make_cluster_id(0))));
    operations.push(make_structure_operation(make_cluster(
        0,
        make_cluster_id(1),
    )));
    model.execute_operations(operations);
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
}

#[test]
fn ephemeral_new_cluster() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    model.execute_operations(make_typical_stream_operations());
    observer.clear();
    model.create_ephemeral_change(cluster_operations(2, make_root_id(0)));
    assert!(observer.content_list_changed());
    assert_eq!(strs(&["f:0", "f:1", "f:2"]), content_frames(&model));
}

#[test]
fn commit_ephemeral_change() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    model.execute_operations(make_typical_stream_operations());
    let change_id = model.create_ephemeral_change(cluster_operations(2, make_root_id(0)));
    let store_observer = TestStoreObserver::attach(&mut model);
    assert!(model.commit_ephemeral_change(change_id));
    // Check that the store observer's `on_store_change()` was called.
    let update = store_observer.update.borrow();
    let store_update = update.as_ref().expect("store update");
    assert_eq!(3, store_update.operations.len());
    assert_eq!(
        StreamStructure_Type::GROUP,
        store_update.operations[0].structure().r#type
    );
    assert_eq!(
        StreamStructure_Type::CONTENT,
        store_update.operations[1].structure().r#type
    );
    drop(update);
    // Can't reject after commit.
    assert!(!model.reject_ephemeral_change(change_id));
    assert_eq!(strs(&["f:0", "f:1", "f:2"]), content_frames(&model));
}

#[test]
fn reject_ephemeral_change() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    model.execute_operations(make_typical_stream_operations());
    let change_id = model.create_ephemeral_change(cluster_operations(2, make_root_id(0)));
    observer.clear();
    assert!(model.reject_ephemeral_change(change_id));
    assert!(observer.content_list_changed());
    // Can't commit after reject.
    assert!(!model.commit_ephemeral_change(change_id));
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
}

#[test]
fn reject_first_ephemeral_change() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    model.execute_operations(make_typical_stream_operations());
    let change_id1: EphemeralChangeId =
        model.create_ephemeral_change(cluster_operations(2, make_root_id(0)));
    model.create_ephemeral_change(cluster_operations(3, make_root_id(0)));
    observer.clear();
    assert!(model.reject_ephemeral_change(change_id1));
    assert!(observer.content_list_changed());
    // Can't commit after reject.
    assert!(!model.commit_ephemeral_change(change_id1));
    assert_eq!(strs(&["f:0", "f:1", "f:3"]), content_frames(&model));
}

#[test]
fn initial_load() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    let store_observer = TestStoreObserver::attach(&mut model);
    model.update(make_typical_initial_model_state(
        0,
        test_time_epoch(),
        true,
        true,
        false,
        stream_key_for_you(),
    ));
    // Check that content was added and the store doesn't receive its own update.
    assert!(observer.content_list_changed());
    assert_eq!(strs(&["f:0", "f:1"]), content_frames(&model));
    let update = observer.update().expect("ui update");
    assert_eq!(1, update.shared_states.len());
    assert_ne!("", update.shared_states[0].shared_state_id);
    let shared_state_data = model
        .find_shared_state_data(&update.shared_states[0].shared_state_id)
        .expect("shared state data");
    assert_eq!(b"ss:0", shared_state_data);
    assert!(!store_observer.has_update());
}

fn stream_key_for_you() -> String {
    stream_key(&components_signin_s6::stream_type::StreamType::new(
        components_signin_s6::types::StreamKind::ForYou,
    ))
}

#[test]
fn store_observer_receives_increasing_sequence_numbers() {
    let context = Context::default();
    let mut model = new_model(&context);
    let _observer = TestObserver::attach(&model);
    let store_observer = TestStoreObserver::attach(&mut model);
    // Initialize the model starting at sequence number 5.
    let mut initial_state = make_typical_initial_model_state(
        0,
        test_time_epoch(),
        true,
        true,
        false,
        stream_key_for_you(),
    );
    initial_state.max_structure_sequence_number = 5;
    model.update(initial_state);
    model.execute_operations(vec![make_structure_operation(make_remove(
        make_content_content_id(0),
    ))]);
    assert!(store_observer.has_update());
    assert_eq!(Some(6), store_observer.sequence_number());
    store_observer.clear();
    model.execute_operations(vec![make_structure_operation(make_remove(
        make_content_content_id(0),
    ))]);
    assert!(store_observer.has_update());
    assert_eq!(Some(7), store_observer.sequence_number());
}

#[test]
fn shared_state_can_be_added_only_once() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    let _store_observer = TestStoreObserver::attach(&mut model);
    // Update the model twice with this request. The shared state should not be
    // added the second time.
    let update_request = StreamModelUpdateRequest {
        source: StreamModelUpdateRequestSource::InitialLoadFromStore,
        content: vec![make_content(0)],
        stream_structures: vec![
            make_stream(0),
            make_cluster(0, make_root_id(0)),
            make_content_node(0, make_cluster_id(0)),
        ],
        shared_states: vec![make_shared_state(0)],
        ..StreamModelUpdateRequest::default()
    };
    model.update(Box::new(update_request.clone()));
    observer.clear();
    model.update(Box::new(update_request));
    let update = observer.update().expect("ui update");
    assert_eq!(1, update.shared_states.len());
    assert!(!update.shared_states[0].updated);
}

#[test]
fn shared_state_updates_keep_original() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    let store_observer = TestStoreObserver::attach(&mut model);
    model.update(make_typical_initial_model_state(
        0,
        test_time_epoch(),
        true,
        true,
        false,
        stream_key_for_you(),
    ));
    observer.clear();
    store_observer.clear();
    model.update(make_typical_next_page_state(
        2,
        test_time_epoch(),
        true,
        true,
        true,
        StreamModelUpdateRequestSource::NetworkLoadMore,
    ));
    let update = observer.update().expect("ui update");
    assert_eq!(2, update.shared_states.len());
    assert!(!update.shared_states[0].updated);
    assert!(update.shared_states[1].updated);
    assert_eq!(Some(1), store_observer.sequence_number());
    let stored = store_observer.update.borrow();
    let request = stored
        .as_ref()
        .and_then(|update| update.update_request.as_ref())
        .expect("update request");
    assert_eq!(2, request.stream_data.shared_state_ids.len());
}

#[test]
fn clear_all_erases_shared_states() {
    let context = Context::default();
    let mut model = new_model(&context);
    let observer = TestObserver::attach(&model);
    let _store_observer = TestStoreObserver::attach(&mut model);
    // CLEAR_ALL is the first operation in the typical initial model state. The
    // second Update() will therefore need to remove and add the shared state.
    model.update(make_typical_initial_model_state(
        0,
        test_time_epoch(),
        true,
        true,
        false,
        stream_key_for_you(),
    ));
    observer.clear();
    model.update(make_typical_initial_model_state(
        0,
        test_time_epoch(),
        true,
        true,
        false,
        stream_key_for_you(),
    ));
    let update = observer.update().expect("ui update");
    assert_eq!(1, update.shared_states.len());
    assert!(update.shared_states[0].updated);
}
