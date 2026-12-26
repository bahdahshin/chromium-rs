// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/leak_detection_check.h`.
//!
//! The header declares an interface and one static function. Neither has its
//! implementation in this slice (`leak_detection_check.cc` is not part of it),
//! so both are traits, which the caller implements. The form type and the
//! initiator type are associated types, since `PasswordForm` and
//! `LeakDetectionInitiator` have no crate yet.

use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};
use components_prefs_s2::pref_service::PrefService;
use url_s2::gurl::GURL;

/// `LeakDetectionCheck::LeakDetectionCallback`: receives the result of the
/// check, once.
pub type LeakDetectionCallback = Box<dyn FnOnce(Result<IsLeaked, LeakDetectionError>)>;

/// `LeakDetectionCheck`: checks one username and password pair against the
/// leak database.
pub trait LeakDetectionCheck {
    /// `LeakDetectionInitiator`: what started the check.
    type Initiator;
    /// `PasswordForm`: the form whose credentials are checked.
    type Form;

    /// `Start(initiator, credentials, callback)`: starts checking the
    /// username and password of `credentials` asynchronously. The URL is only
    /// used later for presentation in the UI, not for the logic. It should be
    /// called once per object.
    fn start(
        &mut self,
        initiator: Self::Initiator,
        credentials: &Self::Form,
        callback: LeakDetectionCallback,
    );

    /// `CanStartLeakCheck(prefs, form_url)`: whether the leak check may start,
    /// depending on `prefs`. The check can be blocked when `form_url` is on
    /// the SafeBrowsingAllowlistDomains setting. `form_url` is one of:
    /// the URL of the frame that holds the submitted form, the top frame URL,
    /// or the credential URL when neither is available.
    fn can_start_leak_check(prefs: &PrefService, form_url: &GURL) -> bool
    where
        Self: Sized;
}
