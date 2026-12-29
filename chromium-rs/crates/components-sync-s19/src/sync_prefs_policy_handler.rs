// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_prefs_policy_handler.h` and `.cc`.
//!
//! The handler observes the sync service. Each time the state changes, it turns
//! off the types that an enterprise policy manages, or all types if the
//! service is disabled by policy.
//!
//! The service is shared as `Rc<RefCell<dyn SyncService>>`, because the
//! settings must be changed, and the observer calls come from the service.
//! The owner of the service must not hold a borrow of it while it notifies its
//! observers.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s2::service::sync_user_settings::UserSelectableTypePrefState;
use components_sync_s6::service::sync_service::{DisableReason, SyncService};

/// `SyncPrefsPolicyHandler`. It is created with [`SyncPrefsPolicyHandler::new`],
/// which returns it in an `Rc`, because the service keeps it as an observer.
pub struct SyncPrefsPolicyHandler {
    /// `sync_service_`: `None` after the service has shut down.
    sync_service: RefCell<Option<Rc<RefCell<dyn SyncService>>>>,
    /// The `Rc` of this handler, which the observer is registered with.
    this: Weak<SyncPrefsPolicyHandler>,
}

impl SyncPrefsPolicyHandler {
    /// `SyncPrefsPolicyHandler(sync_service)`: adds the handler as an observer,
    /// and enforces the policy.
    pub fn new(sync_service: Rc<RefCell<dyn SyncService>>) -> Rc<Self> {
        let handler = Rc::new_cyclic(|this| Self {
            sync_service: RefCell::new(Some(sync_service.clone())),
            this: this.clone(),
        });
        let observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>> = handler.clone();
        sync_service.borrow_mut().add_observer(observer);
        handler.enforce_policy_on_data_types();
        handler
    }

    /// `EnforcePolicyOnDataTypes`: for each registered type that is enabled, if
    /// the type is managed by policy, or the service is disabled by enterprise
    /// policy, the type is turned off.
    fn enforce_policy_on_data_types(&self) {
        let Some(sync_service) = self.sync_service.borrow().clone() else {
            return;
        };
        let registered_types = {
            let service = sync_service.borrow();
            service
                .get_user_settings()
                .get_registered_selectable_types()
        };
        for type_ in registered_types {
            let pref_state = sync_service
                .borrow()
                .get_user_settings()
                .get_type_pref_state_for_account(type_);
            match pref_state {
                UserSelectableTypePrefState::NotApplicable
                | UserSelectableTypePrefState::Disabled => continue,
                UserSelectableTypePrefState::EnabledOrDefault => {
                    let managed = {
                        let service = sync_service.borrow();
                        service.get_user_settings().is_type_managed_by_policy(type_)
                            || service.has_disable_reason(DisableReason::EnterprisePolicy)
                    };
                    if managed {
                        sync_service
                            .borrow_mut()
                            .get_user_settings_mut()
                            .set_selected_type(type_, false);
                    }
                }
            }
        }
    }
}

impl SyncServiceObserver for SyncPrefsPolicyHandler {
    type SyncService = dyn SyncService;

    /// `OnStateChanged`.
    fn on_state_changed(&self, _sync: &dyn SyncService) {
        self.enforce_policy_on_data_types();
    }

    /// `OnSyncShutdown`: stops observing the service.
    fn on_sync_shutdown(&self, _sync: &dyn SyncService) {
        let Some(sync_service) = self.sync_service.borrow_mut().take() else {
            return;
        };
        if let Some(this) = self.this.upgrade() {
            let observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>> = this;
            sync_service.borrow_mut().remove_observer(&observer);
        }
    }
}
