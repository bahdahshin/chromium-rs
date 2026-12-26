// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_store.h` and `session_store.cc`.
//!
//! `SessionStore` is the interface to the persistent store of device bound
//! session state. The C++ `Session` and `SessionKey` types are not ported
//! here, so the store is generic over them: `K` is the session key and `S` is
//! the session. The C++ `std::map` is a `BTreeMap`.
//!
//! `SessionStoreImpl` is not ported. `SessionStore::Create` takes the function
//! that makes it, and the key service that the C++ code gets from
//! `UnexportableKeyServiceFactory`.

use std::collections::BTreeMap;
use std::path::Path;

use components_prefs_s1::background_task_priority::BackgroundTaskPriority;
use components_prefs_s1::service_error::ServiceErrorOr;
use components_prefs_s1::unexportable_key_id::{
    UnexportableAttestationKeyId, UnexportableSigningKeyId,
};
use components_prefs_s1::unexportable_key_service::UnexportableKeyService;
use net_base_s1::schemeful_site::SchemefulSite;

/// `SessionStore::SessionsMap`: the sessions by key.
pub type SessionsMap<K, S> = BTreeMap<K, Box<S>>;

/// `SessionStore::LoadSessionsCallback`.
pub type LoadSessionsCallback<K, S> = Box<dyn FnOnce(SessionsMap<K, S>)>;

/// `SessionStore::RestoreSessionBindingKeyCallback`.
pub type RestoreSessionBindingKeyCallback =
    Box<dyn FnOnce(ServiceErrorOr<UnexportableSigningKeyId>)>;

/// `SessionStore::RestoreSessionAttestationKeyCallback`.
pub type RestoreSessionAttestationKeyCallback =
    Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>;

/// `SessionStore::SaveSessionMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveSessionMode {
    /// `kNewSession`.
    NewSession,
    /// `kRefresh`.
    Refresh,
}

/// `net::device_bound_sessions::SessionStore`.
pub trait SessionStore<K: Ord, S> {
    /// `LoadSessions`: calls `callback` with the sessions in the store.
    fn load_sessions(&mut self, callback: LoadSessionsCallback<K, S>);

    /// `SaveSession`: stores `session` for `site`, as a new session or a
    /// refresh of one.
    fn save_session(&mut self, site: &SchemefulSite, session: &S, mode: SaveSessionMode);

    /// `DeleteSession`.
    fn delete_session(&mut self, key: &K);

    /// `GetAllSessions`: the sessions made from the store's cached data.
    fn get_all_sessions(&self) -> SessionsMap<K, S>;

    /// `RestoreSessionBindingKey`: unwraps the binding key of the session. The
    /// `priority` is the task priority of the unwrap in the key service.
    fn restore_session_binding_key(
        &mut self,
        session_key: &K,
        priority: BackgroundTaskPriority,
        callback: RestoreSessionBindingKeyCallback,
    );

    /// `RestoreSessionAttestationKey`: unwraps the attestation key of the
    /// session. `callback` always runs, and may run synchronously, for example
    /// when the session or its wrapped key is not in the store.
    fn restore_session_attestation_key(
        &mut self,
        session_key: &K,
        priority: BackgroundTaskPriority,
        callback: RestoreSessionAttestationKeyCallback,
    );
}

/// `SessionStore::Create`. It returns `None` if there is no key service, or if
/// the storage path is empty.
///
/// The key service is `unexportable_key_service` when the caller gives one, or
/// `default_key_service` otherwise. That is the value that the C++ code gets
/// from `UnexportableKeyServiceFactory::GetInstance()->GetShared()`.
/// `make_store` makes the store, as `SessionStoreImpl` does in C++.
pub fn create_session_store<K: Ord, S>(
    db_storage_path: &Path,
    unexportable_key_service: Option<&dyn UnexportableKeyService>,
    default_key_service: Option<&dyn UnexportableKeyService>,
    make_store: impl FnOnce(&Path, &dyn UnexportableKeyService) -> Box<dyn SessionStore<K, S>>,
) -> Option<Box<dyn SessionStore<K, S>>> {
    let key_service = match unexportable_key_service {
        Some(service) => Some(service),
        None => default_key_service,
    };
    let key_service = key_service?;
    if db_storage_path.as_os_str().is_empty() {
        return None;
    }
    Some(make_store(db_storage_path, key_service))
}
