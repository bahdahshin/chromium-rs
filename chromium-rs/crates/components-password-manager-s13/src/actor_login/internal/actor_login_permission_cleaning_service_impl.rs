// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_permission_cleaning_service_impl.{h,cc}`.
//!
//! The service starts one [`ActorLoginDuplicatePermissionCleaner`] for each
//! request, and keeps it until the cleanup is done.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s2::browser::actor_login::actor_login_permission_service::ActorLoginPermissionService;
use components_password_manager_s2::browser::actor_login::actor_login_types::Credential;
use components_password_manager_s2::browser::actor_login::internal::actor_login_permission_cleaning_service::ActorLoginPermissionCleaningService;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;

use super::actor_login_duplicate_permission_cleaner::ActorLoginDuplicatePermissionCleaner;

/// The cleaners that are running. Each one is removed when its cleanup is done.
type ActiveCleaners = RefCell<Vec<Rc<ActorLoginDuplicatePermissionCleaner>>>;

/// Removes the conflicting permissions of a credential, after it was saved.
pub struct ActorLoginPermissionCleaningServiceImpl {
    permission_service: Option<Rc<RefCell<dyn ActorLoginPermissionService>>>,
    profile_store: Option<Rc<dyn PasswordStoreInterface>>,
    account_store: Option<Rc<dyn PasswordStoreInterface>>,
    /// The cleaners that have not finished. A removal callback holds a `Weak`
    /// to this set, so it does nothing once the set is replaced.
    active_cleaners: Rc<ActiveCleaners>,
}

impl ActorLoginPermissionCleaningServiceImpl {
    /// Creates the service. `permission_service` must be set.
    pub fn new(
        permission_service: Rc<RefCell<dyn ActorLoginPermissionService>>,
        profile_store: Option<Rc<dyn PasswordStoreInterface>>,
        account_store: Option<Rc<dyn PasswordStoreInterface>>,
    ) -> Self {
        Self {
            permission_service: Some(permission_service),
            profile_store,
            account_store,
            active_cleaners: Rc::new(RefCell::new(Vec::new())),
        }
    }
}

impl KeyedService for ActorLoginPermissionCleaningServiceImpl {
    /// `Shutdown()`: clears the active cleaners immediately, which cancels their
    /// jobs, and drops the references to the stores and the permission service.
    fn shutdown(&mut self) {
        // The removal callbacks of the cleaners stop working once the set is
        // replaced, as the C++ code invalidates its weak pointers.
        let cleaners =
            std::mem::replace(&mut self.active_cleaners, Rc::new(RefCell::new(Vec::new())));
        drop(cleaners);
        self.profile_store = None;
        self.account_store = None;
        self.permission_service = None;
    }
}

impl ActorLoginPermissionCleaningService for ActorLoginPermissionCleaningServiceImpl {
    /// `ClearConflictingPermissions()`.
    fn clear_conflicting_permissions(
        &mut self,
        credential: &Credential,
        check_federated_credentials: bool,
        done_callback: Box<dyn FnOnce()>,
    ) {
        if self.permission_service.is_none() {
            return;
        }
        let cleaner = ActorLoginDuplicatePermissionCleaner::new(
            credential.clone(),
            self.profile_store.clone(),
            self.account_store.clone(),
            self.permission_service.clone(),
        );
        let raw_cleaner = Rc::as_ptr(&cleaner) as usize;
        let active_cleaners: Weak<ActiveCleaners> = Rc::downgrade(&self.active_cleaners);
        let removal: Box<dyn FnOnce()> = Box::new(move || {
            // `OnCleanerDone()`: erases the cleaner from the set.
            if let Some(active_cleaners) = active_cleaners.upgrade() {
                active_cleaners
                    .borrow_mut()
                    .retain(|cleaner| Rc::as_ptr(cleaner) as usize != raw_cleaner);
            }
        });
        self.active_cleaners.borrow_mut().push(Rc::clone(&cleaner));
        cleaner.start(
            check_federated_credentials,
            Box::new(move || {
                done_callback();
                removal();
            }),
        );
    }
}
