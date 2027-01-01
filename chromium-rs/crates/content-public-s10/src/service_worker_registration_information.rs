// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/service_worker_registration_information.h`
//! and its `.cc`.

use url_s2::gurl::GURL;

/// `content::ServiceWorkerRegistrationInformation`. Not copyable, as in C++.
#[derive(Debug, Default)]
pub struct ServiceWorkerRegistrationInformation {
    /// URLs of scripts imported by the service worker via the importScripts
    /// function and import keyword.
    pub resources: Vec<GURL>,
}
