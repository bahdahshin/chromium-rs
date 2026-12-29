// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/leak_detection_check_factory.h`.
//!
//! The classes that the factory creates (`LeakDetectionCheck`, `BulkLeakCheck`,
//! `BulkLeakCheckDelegateInterface`) and the types it receives
//! (`signin::IdentityManager`, `network::SharedURLLoaderFactory`,
//! `version_info::Channel`) are not ported in a crate yet. They are associated
//! types, so the caller supplies them.

use std::rc::Rc;

/// `LeakDetectionCheckFactory`: creates the leak checks. Its methods are const
/// in C++, and the implementations hold no state that changes.
pub trait LeakDetectionCheckFactory {
    /// `signin::IdentityManager`.
    type IdentityManager: ?Sized;
    /// `network::SharedURLLoaderFactory`, which does the network request.
    type UrlLoaderFactory: ?Sized;
    /// `version_info::Channel`, used for the API key of signed-out users.
    type Channel: Copy;
    /// `LeakDetectionCheck`.
    type LeakDetectionCheck: ?Sized;
    /// `BulkLeakCheckDelegateInterface`.
    type BulkLeakCheckDelegate: ?Sized;
    /// `BulkLeakCheck`.
    type BulkLeakCheck: ?Sized;

    /// The leak check is available for all signed-in users. If the feature is
    /// enabled, it is also available for signed-out users. Returns `None` when
    /// the check is not available.
    fn try_create_leak_check(
        &self,
        identity_manager: Option<&Self::IdentityManager>,
        url_loader_factory: Rc<Self::UrlLoaderFactory>,
        channel: Self::Channel,
    ) -> Option<Box<Self::LeakDetectionCheck>>;

    /// The leak check is available only for signed-in users and if the feature
    /// is available. Returns `None` when the check is not available.
    fn try_create_bulk_leak_check(
        &self,
        delegate: &Self::BulkLeakCheckDelegate,
        identity_manager: Option<&Self::IdentityManager>,
        url_loader_factory: Rc<Self::UrlLoaderFactory>,
    ) -> Option<Box<Self::BulkLeakCheck>>;
}
