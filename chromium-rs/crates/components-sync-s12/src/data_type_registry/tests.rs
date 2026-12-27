// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/data_type_registry_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_base_2::DataType;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::data_type_connector::DataTypeConnector;
use components_sync_s3::engine::nudge_handler::NudgeHandler;
use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

use super::DataTypeRegistry;
use crate::data_type_worker::WorkerDataTypeProcessor;
use crate::test_support::{
    fake_processor, make_initial_data_type_state, test_histograms, MockNudgeHandler,
    NoKeysCryptographer, UnusedPrimitives,
};

/// A registry for a test, with the nudge handler that counts the nudges.
fn make_registry() -> (Rc<RefCell<DataTypeRegistry>>, Rc<RefCell<MockNudgeHandler>>) {
    let nudge_handler = Rc::new(RefCell::new(MockNudgeHandler::default()));
    let (histograms, clock) = test_histograms();
    let registry = DataTypeRegistry::new(
        Rc::clone(&nudge_handler) as Rc<RefCell<dyn NudgeHandler>>,
        Arc::new(CancelationSignal::new()),
        Rc::new(NoKeysCryptographer),
        Rc::new(UnusedPrimitives),
        DataTypeSet::default(),
        PassphraseType::ImplicitPassphrase,
        histograms,
        clock,
    );
    (registry, nudge_handler)
}

/// `MakeDataTypeActivationResponse`.
fn make_activation_response(
    state: chromium_proto::components::sync::protocol::data_type_state::DataTypeState,
) -> Box<DataTypeActivationResponse<WorkerDataTypeProcessor>> {
    Box::new(DataTypeActivationResponse {
        data_type_state: state,
        type_processor: Some(fake_processor()),
        skip_engine_connection: false,
    })
}

/// A set with the given types.
fn set_of(types: &[DataType]) -> DataTypeSet {
    let mut set = DataTypeSet::default();
    for data_type in types {
        set.put(*data_type);
    }
    set
}

#[test]
fn connect_data_types() {
    let (registry, _nudges) = make_registry();
    assert!(registry.borrow().get_connected_types() == DataTypeSet::default());

    registry.borrow_mut().connect_data_type(
        DataType::Themes,
        make_activation_response(make_initial_data_type_state(DataType::Themes)),
    );
    assert_eq!(
        registry.borrow().get_connected_types(),
        set_of(&[DataType::Themes])
    );

    registry.borrow_mut().connect_data_type(
        DataType::Sessions,
        make_activation_response(make_initial_data_type_state(DataType::Sessions)),
    );
    assert_eq!(
        registry.borrow().get_connected_types(),
        set_of(&[DataType::Themes, DataType::Sessions])
    );

    registry.borrow_mut().disconnect_data_type(DataType::Themes);
    assert_eq!(
        registry.borrow().get_connected_types(),
        set_of(&[DataType::Sessions])
    );
    // Dropping the registry disconnects the Sessions worker.
}

#[test]
fn get_initial_sync_ended_types() {
    let (registry, _nudges) = make_registry();

    // Themes has finished its initial sync.
    let mut themes_state = make_initial_data_type_state(DataType::Themes);
    themes_state.initial_sync_state = Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE);
    registry
        .borrow_mut()
        .connect_data_type(DataType::Themes, make_activation_response(themes_state));

    // Sessions has not finished its initial sync.
    registry.borrow_mut().connect_data_type(
        DataType::Sessions,
        make_activation_response(make_initial_data_type_state(DataType::Sessions)),
    );

    assert_eq!(
        registry.borrow().get_initial_sync_ended_types(),
        set_of(&[DataType::Themes])
    );
}
