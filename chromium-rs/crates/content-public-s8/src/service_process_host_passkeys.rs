// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/service_process_host_passkeys.h`: the pass
//! keys of two service process host classes.
//!
//! `GetShapeDetectionService` is defined in another slice, so it is not ported
//! here. The friend classes of the C++ pass keys are in other slices, so the
//! pass keys can be made only inside this crate.

/// `ServiceProcessHostPreloadLibraries::PassKey`.
#[derive(Debug)]
pub struct ServiceProcessHostPreloadLibrariesPassKey {
    _private: (),
}

/// `ServiceProcessHostPreloadLibraries`.
pub struct ServiceProcessHostPreloadLibraries;

impl ServiceProcessHostPreloadLibraries {
    /// `GetPassKey`. The C++ friends are in other slices, which cannot be
    /// named here, so the function is public.
    pub fn get_pass_key() -> ServiceProcessHostPreloadLibrariesPassKey {
        ServiceProcessHostPreloadLibrariesPassKey { _private: () }
    }
}

/// `ServiceProcessHostGpuClient::PassKey`.
#[derive(Debug)]
pub struct ServiceProcessHostGpuClientPassKey {
    _private: (),
}

/// `ServiceProcessHostGpuClient`.
pub struct ServiceProcessHostGpuClient;

impl ServiceProcessHostGpuClient {
    /// `GetPassKey`. The C++ friends are in other slices, which cannot be
    /// named here, so the function is public.
    pub fn get_pass_key() -> ServiceProcessHostGpuClientPassKey {
        ServiceProcessHostGpuClientPassKey { _private: () }
    }
}
