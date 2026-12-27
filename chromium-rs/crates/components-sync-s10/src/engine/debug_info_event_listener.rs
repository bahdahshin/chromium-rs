// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/debug_info_event_listener.h` and `.cc`.
//!
//! The observer methods take `&self` here, as the observer traits of the other
//! crates do, so the state that they change is kept in a `RefCell`. No method
//! calls back into the listener while that borrow is held.

use std::cell::RefCell;
use std::collections::VecDeque;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::client_debug_info::{
    DebugEventInfo, DebugInfo, SyncCycleCompletedEventInfo,
};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_SingletonDebugEventType;
use components_sync_base_2::{
    get_num_data_types, get_specifics_field_number_from_data_type, DataType, DataTypeSet,
};
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::connection_status::ConnectionStatus;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;
use components_sync_s2::engine::sync_manager::SyncManagerObserver;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolError;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s5::debug_info_getter::DebugInfoGetter;
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;

/// `kMaxEvents`: keeps a few more events than there are data types, so that the
/// data-type events of the first sync or startup are not dropped. The C++
/// constant is computed from `GetNumDataTypes()`, which is not a constant
/// expression here, so it is a function.
pub fn max_events() -> usize {
    get_num_data_types().saturating_add(10)
}

/// The state that the observer methods change.
#[derive(Debug, Default)]
struct State {
    /// `events_`: the most recent events, up to [`max_events`].
    events: VecDeque<DebugEventInfo>,
    /// Whether any events had to be dropped because there were more than the
    /// limit.
    events_dropped: bool,
    /// The cryptographer has keys that are not yet decrypted.
    cryptographer_has_pending_keys: bool,
    /// The cryptographer can encrypt data: it is initialized and has no pending
    /// keys.
    cryptographer_can_encrypt: bool,
}

/// `DebugInfoEventListener`: records the events of sync and of encryption, so
/// that they can be reported in the debug info.
#[derive(Debug, Default)]
pub struct DebugInfoEventListener {
    state: RefCell<State>,
}

impl DebugInfoEventListener {
    /// `DebugInfoEventListener()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `InitializationComplete`.
    pub fn initialization_complete(&self) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE);
    }

    /// `OnNudgeFromDatatype`.
    ///
    /// # Panics
    ///
    /// Panics if `datatype` is not a protocol type, as the C++ `CHECK` does.
    pub fn on_nudge_from_datatype(&self, datatype: DataType) {
        let Some(field_number) = get_specifics_field_number_from_data_type(datatype) else {
            panic!("Only protocol types have field values: {datatype:?}");
        };
        let event_info = DebugEventInfo {
            nudging_datatype: Some(field_number),
            ..DebugEventInfo::default()
        };
        self.add_event_to_queue(event_info);
    }

    fn create_and_add_event(&self, event_type: SyncEnums_SingletonDebugEventType) {
        let event_info = DebugEventInfo {
            singleton_event: Some(event_type),
            ..DebugEventInfo::default()
        };
        self.add_event_to_queue(event_info);
    }

    fn add_event_to_queue(&self, event_info: DebugEventInfo) {
        let mut state = self.state.borrow_mut();
        if state.events.len() >= max_events() {
            // The oldest event is dropped, because the queue is full.
            state.events.pop_front();
            state.events_dropped = true;
        }
        state.events.push_back(event_info);
    }
}

impl SyncManagerObserver for DebugInfoEventListener {
    type CycleSnapshot = SyncCycleSnapshot;

    fn on_sync_cycle_completed(&self, snapshot: &SyncCycleSnapshot) {
        let sync_completed_event_info = SyncCycleCompletedEventInfo {
            num_server_conflicts: Some(snapshot.num_server_conflicts()),
            num_updates_downloaded: Some(
                snapshot.model_neutral_state().num_updates_downloaded_total,
            ),
            get_updates_origin: Some(snapshot.get_updates_origin()),
            caller_info: Some(
                chromium_proto::components::sync::protocol::get_updates_caller_info::GetUpdatesCallerInfo {
                    notifications_enabled: Some(snapshot.notifications_enabled()),
                    ..Default::default()
                },
            ),
            ..SyncCycleCompletedEventInfo::default()
        };
        let event_info = DebugEventInfo {
            sync_cycle_completed_event_info: Some(sync_completed_event_info),
            ..DebugEventInfo::default()
        };
        self.add_event_to_queue(event_info);
    }

    fn on_connection_status_change(&self, _status: ConnectionStatus) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::CONNECTION_STATUS_CHANGE);
    }

    fn on_actionable_protocol_error(&self, _sync_error: &SyncProtocolError) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::ACTIONABLE_ERROR);
    }

    fn on_migration_requested(&self, _types: DataTypeSet) {}

    fn on_protocol_event(&self, _event: &dyn ProtocolEvent) {}

    fn on_sync_status_changed(&self, _status: &SyncStatus) {}
}

impl SyncEncryptionHandlerObserver for DebugInfoEventListener {
    /// The verifier is dropped, as the C++ `unique_ptr` is.
    type Verifier = Box<dyn RequiredPassphraseVerifier>;
    type Cryptographer = dyn Cryptographer;

    fn on_passphrase_required(&self, _verifier: Box<Self::Verifier>) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::PASSPHRASE_REQUIRED);
    }

    fn on_passphrase_accepted(&self, _bootstrap_token: &CustomPassphraseBootstrapToken) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::PASSPHRASE_ACCEPTED);
    }

    fn on_trusted_vault_key_required(&self) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::TRUSTED_VAULT_KEY_REQUIRED);
    }

    fn on_trusted_vault_key_accepted(&self) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::TRUSTED_VAULT_KEY_ACCEPTED);
    }

    fn on_keystore_keys_required(&self) {}

    fn on_keystore_keys_accepted(&self) {}

    fn on_encrypted_types_changed(&self, _encrypted_types: DataTypeSet, _encrypt_everything: bool) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::ENCRYPTED_TYPES_CHANGED);
    }

    fn on_cryptographer_state_changed(
        &self,
        cryptographer: &dyn Cryptographer,
        has_pending_keys: bool,
    ) {
        let mut state = self.state.borrow_mut();
        state.cryptographer_has_pending_keys = has_pending_keys;
        state.cryptographer_can_encrypt = cryptographer.can_encrypt();
    }

    fn on_passphrase_type_changed(&self, _type: PassphraseType, _explicit_passphrase_time: Time) {
        self.create_and_add_event(SyncEnums_SingletonDebugEventType::PASSPHRASE_TYPE_CHANGED);
    }
}

impl DebugInfoGetter for DebugInfoEventListener {
    /// `GetDebugInfo`.
    fn get_debug_info(&self) -> DebugInfo {
        let state = self.state.borrow();
        DebugInfo {
            events: state.events.iter().cloned().collect(),
            events_dropped: Some(state.events_dropped),
            cryptographer_ready: Some(state.cryptographer_can_encrypt),
            cryptographer_has_pending_keys: Some(state.cryptographer_has_pending_keys),
            ..DebugInfo::default()
        }
    }

    /// `ClearDebugInfo`.
    fn clear_debug_info(&mut self) {
        let state = self.state.get_mut();
        state.events.clear();
        state.events_dropped = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_events_added() {
        let listener = DebugInfoEventListener::new();
        listener.create_and_add_event(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE);
        let state = listener.state.borrow();
        assert_eq!(state.events.len(), 1);
        let debug_info = state.events.back().expect("one event was added");
        assert_eq!(
            debug_info.singleton_event,
            Some(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE)
        );
    }

    #[test]
    fn verify_queue_size() {
        let listener = DebugInfoEventListener::new();
        for _ in 0..2 * max_events() {
            listener
                .create_and_add_event(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE);
        }
        let debug_info = listener.get_debug_info();
        listener.state.borrow_mut().events.clear();
        assert_eq!(debug_info.events_dropped, Some(true));
        assert_eq!(debug_info.events.len(), max_events());
    }

    #[test]
    fn verify_get_events() {
        let listener = DebugInfoEventListener::new();
        listener.create_and_add_event(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE);
        assert_eq!(listener.state.borrow().events.len(), 1);
        let debug_info = listener.get_debug_info();
        assert_eq!(listener.state.borrow().events.len(), 1);
        assert_eq!(debug_info.events.len(), 1);
        assert_eq!(
            debug_info.events[0].singleton_event,
            Some(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE)
        );
    }

    #[test]
    fn verify_clear_events() {
        let mut listener = DebugInfoEventListener::new();
        listener.create_and_add_event(SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE);
        assert_eq!(listener.state.borrow().events.len(), 1);
        listener.clear_debug_info();
        assert_eq!(listener.state.borrow().events.len(), 0);
    }
}
