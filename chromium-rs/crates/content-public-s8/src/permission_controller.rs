// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/permission_controller.h`: the interface
//! that answers permission queries and requests.
//!
//! The C++ class is an interface with pure virtual methods, so it is a trait.
//! The C++ class also derives from `base::SupportsUserData::Data`, which is not
//! ported. Its `SubscriptionsMap` alias (an `IDMap` of subscriptions) is not
//! ported either, because no crate has `IDMap`.
//!
//! Overloads that differ only in their arguments get other names:
//! `get_permission_result_for_origin_without_context` takes one origin, and
//! `get_permission_result_for_origin_without_context_with_embedding` takes the
//! requesting and the embedding origin.

use chromium_mojom::third_party::blink::public::mojom::permissions::permission::PermissionDescriptor;
use chromium_mojom::third_party::blink::public::mojom::permissions::permission_status::PermissionStatus;
use content_public_s7::permission_request_description::PermissionRequestDescription;
use content_public_s7::permission_result::PermissionResult;
use content_public_s7::stand_ins::{RenderFrameHost, RenderProcessHostRef, WebContentsRef};
use third_party_blink_s1::permission_utils::PermissionType;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The callback of `RequestPermissionsFromCurrentDocument`.
pub type PermissionsCallback = Box<dyn FnOnce(&[PermissionResult])>;

/// `PermissionController::SubscriptionId`: `base::IdType64<PermissionController>`.
/// A signed 64-bit id whose null value is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubscriptionId(pub i64);

/// `PermissionController::PermissionSubscription`: an active subscription. It
/// lasts while the object exists.
pub trait PermissionSubscription {}

/// `content::PermissionController`.
pub trait PermissionController {
    /// `GetPermissionStatusForWorker`.
    fn get_permission_status_for_worker(
        &self,
        permission_descriptor: &PermissionDescriptor,
        render_process_host: &dyn RenderProcessHostRef,
        worker_origin: &Origin,
    ) -> PermissionStatus;

    /// `GetPermissionResultForWorker`.
    fn get_permission_result_for_worker(
        &self,
        permission_descriptor: &PermissionDescriptor,
        render_process_host: &dyn RenderProcessHostRef,
        worker_origin: &Origin,
    ) -> PermissionResult;

    /// `GetPermissionStatusForCurrentDocument`.
    fn get_permission_status_for_current_document(
        &self,
        permission_descriptor: &PermissionDescriptor,
        render_frame_host: &dyn RenderFrameHost,
    ) -> PermissionStatus;

    /// `GetPermissionResultForCurrentDocument`.
    fn get_permission_result_for_current_document(
        &self,
        permission_descriptor: &PermissionDescriptor,
        render_frame_host: &dyn RenderFrameHost,
    ) -> PermissionResult;

    /// `GetCombinedPermissionAndDeviceStatus`.
    fn get_combined_permission_and_device_status(
        &self,
        permission_descriptor: &PermissionDescriptor,
        render_frame_host: &dyn RenderFrameHost,
    ) -> PermissionStatus;

    /// `GetPermissionResultForOriginWithoutContext` with one origin.
    fn get_permission_result_for_origin_without_context(
        &self,
        permission_descriptor: &PermissionDescriptor,
        origin: &Origin,
    ) -> PermissionResult;

    /// `GetPermissionResultForOriginWithoutContext` with a requesting and an
    /// embedding origin.
    fn get_permission_result_for_origin_without_context_with_embedding(
        &self,
        permission_descriptor: &PermissionDescriptor,
        requesting_origin: &Origin,
        embedding_origin: &Origin,
    ) -> PermissionResult;

    /// `RequestPermissionFromCurrentDocument`.
    fn request_permission_from_current_document(
        &self,
        render_frame_host: &dyn RenderFrameHost,
        request_description: PermissionRequestDescription,
        callback: Box<dyn FnOnce(PermissionResult)>,
    );

    /// `RequestPermissionsFromCurrentDocument`.
    fn request_permissions_from_current_document(
        &self,
        render_frame_host: &dyn RenderFrameHost,
        request_description: PermissionRequestDescription,
        callback: PermissionsCallback,
    );

    /// `ResetPermission`.
    fn reset_permission(&self, permission: PermissionType, origin: &Origin);

    /// `SubscribeToPermissionResultChange`. The callback runs on every change
    /// until the subscription is dropped.
    fn subscribe_to_permission_result_change(
        &self,
        permission_descriptor: PermissionDescriptor,
        render_process_host: &dyn RenderProcessHostRef,
        render_frame_host: &dyn RenderFrameHost,
        requesting_origin: &GURL,
        should_include_device_status: bool,
        callback: Box<dyn Fn(PermissionResult)>,
    ) -> Box<dyn PermissionSubscription>;

    /// `IsSubscribedToPermissionChangeEvent`.
    fn is_subscribed_to_permission_change_event(
        &self,
        permission: PermissionType,
        render_frame_host: &dyn RenderFrameHost,
    ) -> bool;

    /// `NotifyExclusionAreaChanged`.
    fn notify_exclusion_area_changed(&self, web_contents: &dyn WebContentsRef);
}
