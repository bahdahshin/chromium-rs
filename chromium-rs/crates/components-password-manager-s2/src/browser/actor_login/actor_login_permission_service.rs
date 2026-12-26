// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/actor_login_permission_service.h`.
//!
//! The class is an interface. Its implementation is elsewhere, so this is a
//! trait that the caller implements.

use super::federated_permission::FederatedPermission;
use components_feature_engagement_s1::keyed_service::KeyedService;
use url_s3::origin::Origin;

/// `actor_login::FederatedOrigins`: an embedder origin and a requester origin,
/// used as a filter when listing permissions.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct FederatedOrigins {
    /// The origin of the main frame of the website.
    pub embedder_origin: Origin,
    /// The origin of the iframe that initiated the FedCM flow.
    pub requester_origin: Origin,
}

/// `ListPermissionsResult`: receives the permissions, once.
pub type ListPermissionsResult = Box<dyn FnOnce(Vec<FederatedPermission>)>;

/// `DeletePermissionResult`: receives whether the permission was deleted, once.
pub type DeletePermissionResult = Box<dyn FnOnce(bool)>;

/// `GrantPermissionResult`: receives whether the permission was stored, once.
pub type GrantPermissionResult = Box<dyn FnOnce(bool)>;

/// `ActorLoginPermissionService`: stores the actor login permissions of the
/// primary profile.
pub trait ActorLoginPermissionService: KeyedService {
    /// `ListPermissions(origins, callback)`: lists the permissions for the
    /// primary profile, filtered by `origins`. Opaque origins are ignored, so
    /// that setting all origins to opaque is the same as
    /// [`Self::list_all_permissions`].
    fn list_permissions(&mut self, origins: &[FederatedOrigins], callback: ListPermissionsResult);

    /// `ListPermissions(embedder_origin, callback)`: lists the permissions for
    /// the primary profile on `embedder_origin`. An opaque origin is ignored,
    /// so that it is the same as [`Self::list_all_permissions`].
    fn list_permissions_for_embedder_origin(
        &mut self,
        embedder_origin: &Origin,
        callback: ListPermissionsResult,
    );

    /// `ListAllPermissions(callback)`: lists all the permissions of the primary
    /// profile.
    fn list_all_permissions(&mut self, callback: ListPermissionsResult);

    /// `DeletePermission(embedder_origin, display_name, callback)`: deletes the
    /// permission for `embedder_origin` and `display_name`, a human-readable name
    /// of a federated account such as "example@gmail.com". If the origin is
    /// opaque, the callback gets false.
    fn delete_permission(
        &mut self,
        embedder_origin: &Origin,
        display_name: &str,
        callback: DeletePermissionResult,
    );

    /// `GrantPermission(permission, callback)`: stores `permission` in the
    /// permission database of the primary profile. All fields are required to
    /// be meaningful, except `affiliated_requester_origins`.
    fn grant_permission(
        &mut self,
        permission: &FederatedPermission,
        callback: GrantPermissionResult,
    );
}
