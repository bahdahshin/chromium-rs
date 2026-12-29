// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_permission_cleaning_service.h`.
//!
//! The class is an interface, so this is a trait that the caller implements.

use super::super::actor_login_types::Credential;
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `ActorLoginPermissionCleaningService`: removes permissions that conflict
/// with a newly granted one.
pub trait ActorLoginPermissionCleaningService: KeyedService {
    /// `ClearConflictingPermissions(credential, check_federated_credentials,
    /// done_callback)`: starts the asynchronous process of fetching and
    /// clearing duplicate permissions. `credential` identifies the permission to
    /// keep, so that the newly granted permission is not removed. When
    /// `check_federated_credentials` is true, conflicting federated permissions
    /// are deleted as well.
    fn clear_conflicting_permissions(
        &mut self,
        credential: &Credential,
        check_federated_credentials: bool,
        done_callback: Box<dyn FnOnce()>,
    );
}
